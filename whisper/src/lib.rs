//! Автономное распознавание OpenAI Whisper Tiny и Base (многоязычные варианты).
//! На входе моно 16 кГц, на выходе временные границы блоков и текст.
//! Модуль читает только локальные файлы и не устанавливает сетевых соединений.
//!
//! Описание архитектуры и параметров входного сигнала
//! <https://github.com/openai/whisper/blob/main/whisper/audio.py>.
//! Реализация модели и спектрального анализа предоставляется библиотекой Candle
//! <https://github.com/huggingface/candle/tree/main/candle-transformers/src/models/whisper>.

use candle_core::{Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as w, Config, model::Whisper};
use std::{fs, path::Path};
use tokenizers::Tokenizer;

const BANDS: usize = 80;
const BINS: usize = w::N_FFT / 2 + 1;
type Segments = Vec<(f32, f32, String)>;

/// Строим треугольные фильтры на шкале Slaney прямо в Rust. До 1 кГц
/// шкала линейная, выше логарифмическая. Формулы соответствуют банку
/// librosa.filters.mel с htk=false, norm="slaney", sr=16000 и n_fft=400.
/// <https://librosa.org/doc/latest/generated/librosa.filters.mel.html>
fn mel_filters() -> Vec<f32> {
    let step = 6.4_f64.ln() / 27.0;
    let top = 15.0 + 8.0_f64.ln() / step;
    let edge = |i: usize| {
        let mel = top * i as f64 / (BANDS + 1) as f64;
        if mel < 15.0 {
            mel * 1000.0 / 15.0
        } else {
            1000.0 * ((mel - 15.0) * step).exp()
        }
    };
    let mut weights = Vec::with_capacity(BANDS * BINS);
    for band in 0..BANDS {
        let (a, b, c) = (edge(band), edge(band + 1), edge(band + 2));
        for bin in 0..BINS {
            let f = (bin * w::SAMPLE_RATE) as f64 / w::N_FFT as f64;
            let triangle = ((f - a) / (b - a)).min((c - f) / (c - b)).max(0.0);
            // Candle 0.11.1 при вычислении спектра суммирует мощности двух
            // симметричных частот. У Whisper используется односторонний
            // спектр. Крайние корзины в любом случае имеют нулевой вес.
            weights.push((triangle / (c - a)) as f32);
        }
    }
    weights
}

/// Whisper ожидает ровно 3000 кадров. Слева отражаем первые 200 отсчётов,
/// чтобы центр первого окна приходился на начало исходной записи. Справа
/// Candle добавляет нули. Дополнительные кадры отбрасываем по временной оси.
fn features(cfg: &Config, pcm: &[f32], filters: &[f32]) -> candle_core::Result<Tensor> {
    let half = w::N_FFT / 2;
    let mut centered = Vec::with_capacity(pcm.len() + half);
    centered.extend((1..=half).rev().map(|i| pcm.get(i).copied().unwrap_or(0.0)));
    centered.extend_from_slice(pcm);
    let mut mel = w::audio::pcm_to_mel(cfg, &centered, filters);
    let width = mel.len() / BANDS;
    if width < w::N_FRAMES {
        candle_core::bail!("Недостаточно кадров в спектрограмме Whisper")
    }
    if width > w::N_FRAMES {
        for row in 1..BANDS {
            let offset = row * width;
            mel.copy_within(offset..offset + w::N_FRAMES, row * w::N_FRAMES);
        }
        mel.truncate(BANDS * w::N_FRAMES);
    }
    Tensor::from_vec(mel, (1, BANDS, w::N_FRAMES), &Device::Cpu)
}

/// Специальные коды читаются из словаря модели. Для русского и украинского
/// важно декодировать байтовые фрагменты разных токенов совместно.
struct Prompt {
    initial: [u32; 4],
    end: u32,
    silence: u32,
    space: Option<u32>,
}

impl Prompt {
    fn new(tokenizer: &Tokenizer, language: &str, vocab: usize) -> Result<Self, String> {
        let id = |token: &str| {
            tokenizer
                .token_to_id(token)
                .filter(|&i| (i as usize) < vocab)
                .ok_or_else(|| format!("В словаре Whisper отсутствует {token}."))
        };
        let silence = w::NO_SPEECH_TOKENS
            .iter()
            .find_map(|s| id(s).ok())
            .ok_or("В словаре Whisper отсутствует маркер отсутствия речи.")?;
        Ok(Self {
            initial: [
                id(w::SOT_TOKEN)?,
                id(&format!("<|{language}|>"))?,
                id(w::TRANSCRIBE_TOKEN)?,
                id(w::NO_TIMESTAMPS_TOKEN)?,
            ],
            end: id(w::EOT_TOKEN)?,
            silence,
            space: tokenizer.token_to_id("Ġ"),
        })
    }
}

/// Детерминированный жадный поиск. Модель получает весь текстовый префикс,
/// а вычисленный контекст аудио переиспользуется до следующего блока.
/// Метки времени задаются границами блока, поэтому токены времени отключены.
fn decode(
    model: &mut Whisper,
    input: &Tensor,
    prompt: &Prompt,
    mut progress: impl FnMut(f32) -> bool,
) -> candle_core::Result<Vec<u32>> {
    model.reset_kv_cache();
    let encoded = model.encoder.forward(input, true)?;
    let limit = model.config.max_target_positions / 2;
    let mut tokens = prompt.initial.to_vec();
    let mut p_silence = 0.0;
    let mut total_logprob = 0.0;
    for step in 0..limit {
        if !progress(0.3 + 0.7 * step as f32 / limit as f32) {
            candle_core::bail!("Остановлено")
        }
        let prefix = Tensor::from_slice(&tokens, (1, tokens.len()), &Device::Cpu)?;
        let hidden = model.decoder.forward(&prefix, &encoded, step == 0)?;
        if step == 0 {
            // Вероятность отсутствия речи относится к начальной позиции
            // декодера, до указания языка и задачи.
            let first = model.decoder.final_linear(&hidden.narrow(1, 0, 1)?)?;
            let probabilities = candle_nn::ops::softmax_last_dim(&first)?.flatten_all()?;
            p_silence = probabilities
                .get(prompt.silence as usize)?
                .to_scalar::<f32>()? as f64;
        }
        // Для выбора следующего токена проецируем только последнюю позицию
        // на большой словарь, не создавая матрицу для всего префикса.
        let last = hidden.narrow(1, tokens.len() - 1, 1)?;
        let mut logits = model
            .decoder
            .final_linear(&last)?
            .flatten_all()?
            .to_vec1::<f32>()?;
        // В мультиязычных Tiny/Base после конца текста идут только служебные
        // коды, языки и временные метки. Они не должны попадать в расшифровку.
        logits.truncate(prompt.end as usize + 1);
        for &id in &model.config.suppress_tokens {
            if let Some(value) = logits.get_mut(id as usize) {
                *value = f32::NEG_INFINITY;
            }
        }
        if step == 0 {
            logits[prompt.end as usize] = f32::NEG_INFINITY;
            if let Some(id) = prompt.space
                && let Some(v) = logits.get_mut(id as usize)
            {
                *v = f32::NEG_INFINITY;
            }
        }
        let (best, &score) = logits
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_finite())
            .max_by(|a, b| a.1.total_cmp(b.1))
            .ok_or_else(|| candle_core::Error::Msg("Whisper не выдал допустимый токен.".into()))?;
        let denominator = logits.iter().map(|&x| (x - score).exp()).sum::<f32>();
        total_logprob -= f64::from(denominator.ln());
        if best as u32 == prompt.end {
            break;
        }
        tokens.push(best as u32);
    }
    let generated = tokens.split_off(prompt.initial.len());
    // Отбрасываем неуверенный ответ на тишине, сохраняя уверенную тихую речь.
    let mean = total_logprob / (generated.len() + 1) as f64;
    if p_silence > w::NO_SPEECH_THRESHOLD && mean < w::LOGPROB_THRESHOLD {
        Ok(Vec::new())
    } else {
        Ok(generated)
    }
}

/// Распознаёт монофонический PCM с частотой 16 кГц в диапазоне от −1 до 1.
/// Каталог dir должен содержать config.json, tokenizer.json и model.safetensors
/// из одной мультиязычной модели openai/whisper-tiny либо openai/whisper-base.
/// Возвращает начало и конец каждого блока в секундах, затем его текст.
/// Функция progress получает долю работы от 0 до 1 и может отменить задание,
/// вернув false. Вызов синхронный, его следует делать из рабочего потока.
pub fn run(
    dir: &Path,
    pcm: &[f32],
    language: &str,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<Vec<(f32, f32, String)>, String> {
    if !matches!(
        language,
        "ru" | "en"
            | "uk"
            | "fr"
            | "de"
            | "es"
            | "it"
            | "pt"
            | "pl"
            | "cs"
            | "sk"
            | "kk"
            | "be"
            | "zh"
    ) {
        return Err("Выберите язык из каталога Whisper.".into());
    }
    if pcm.is_empty() {
        return Err("Пустая аудиодорожка.".into());
    }
    if !progress(0.0) {
        return Err("Остановлено".into());
    }
    let read = |file: &str| {
        let path = dir.join(file);
        fs::read(&path).map_err(|e| format!("Не удалось открыть «{}». {e}", path.display()))
    };
    let cfg: Config = serde_json::from_slice(&read("config.json")?)
        .map_err(|e| format!("Ошибка конфигурации Whisper. {e}"))?;
    if cfg.num_mel_bins != BANDS
        || cfg.max_source_positions != 1500
        || cfg.max_target_positions != 448
        || cfg.vocab_size != 51_865
        || !matches!(
            (cfg.d_model, cfg.encoder_layers, cfg.encoder_attention_heads),
            (384, 4, 6) | (512, 6, 8)
        )
        || cfg.decoder_layers != cfg.encoder_layers
        || cfg.decoder_attention_heads != cfg.encoder_attention_heads
    {
        return Err("Ожидается мультиязычная модель Whisper Tiny или Base.".into());
    }
    let tokenizer = Tokenizer::from_bytes(read("tokenizer.json")?)
        .map_err(|e| format!("Ошибка словаря Whisper. {e}"))?;
    let prompt = Prompt::new(&tokenizer, language, cfg.vocab_size)?;
    let mut model = {
        // Безопасная загрузка без mmap. Буфер файла освобождается сразу
        // после извлечения тензоров и не удерживается до конца длинной записи.
        let vb = VarBuilder::from_buffered_safetensors(
            read("model.safetensors")?,
            w::DTYPE,
            &Device::Cpu,
        )
        .map_err(|e| format!("Ошибка чтения весов Whisper. {e}"))?;
        Whisper::load(&vb, cfg).map_err(|e| format!("Ошибка загрузки Whisper. {e}"))?
    };
    let filters = mel_filters();
    let mut result = Segments::new();
    for (i, chunk) in pcm.chunks(w::N_SAMPLES).enumerate() {
        let start = i * w::N_SAMPLES;
        let end = start + chunk.len();
        let mut report =
            |f: f32| progress((start as f32 + chunk.len() as f32 * f) / pcm.len() as f32);
        if !report(0.0) {
            return Err("Остановлено".into());
        }
        if chunk.iter().all(|&x| x.abs() < 1e-6) {
            continue;
        }
        if chunk.iter().any(|x| !x.is_finite()) {
            return Err("Повреждённые отсчёты аудио.".into());
        }
        let mel = features(&model.config, chunk, &filters)
            .map_err(|e| format!("Ошибка подготовки аудио Whisper. {e}"))?;
        if !report(0.05) {
            return Err("Остановлено".into());
        }
        let ids = decode(&mut model, &mel, &prompt, report).map_err(|e| e.to_string())?;
        let text = tokenizer
            .decode(&ids, true)
            .map_err(|e| format!("Ошибка декодирования текста. {e}"))?;
        let text = text.trim();
        if !text.is_empty() {
            result.push((
                start as f32 / w::SAMPLE_RATE as f32,
                end as f32 / w::SAMPLE_RATE as f32,
                text.to_owned(),
            ));
        }
    }
    if !progress(1.0) {
        return Err("Остановлено".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Локальный тест не создаёт и не загружает файлы весов.
    /// На входе либо указанный тестовый WAV, либо короткий синусоидальный
    /// сигнал. Проходим спектрограмму, энкодер, декодер и выбор токенов на
    /// уменьшенной сети с нулевыми параметрами. Это техническая проверка
    /// тензоров и численных операций. Качество речи здесь не измеряется.
    #[test]
    fn offline_pipeline() {
        let pcm: Vec<f32> = if let Some(path) = std::env::var_os("TELEGAZ_TEST_WAV") {
            let mut wav = hound::WavReader::open(path).unwrap();
            assert_eq!(wav.spec().sample_rate, 16_000);
            assert_eq!(wav.spec().channels, 1);
            wav.samples::<i16>()
                .map(|s| f32::from(s.unwrap()) / 32768.0)
                .collect()
        } else {
            (0..4096).map(|i| (i as f32 * 0.075).sin() * 0.2).collect()
        };
        println!(
            "Проверка без обученных весов. Входных отсчётов {}",
            pcm.len()
        );
        let cfg = Config {
            num_mel_bins: BANDS,
            max_source_positions: 1500,
            d_model: 8,
            encoder_attention_heads: 1,
            encoder_layers: 1,
            vocab_size: 12,
            max_target_positions: 12,
            decoder_attention_heads: 1,
            decoder_layers: 1,
            suppress_tokens: vec![0],
        };
        let filters = mel_filters();
        assert_eq!(filters.len(), 80 * 201);
        assert!(
            filters
                .as_chunks::<BINS>()
                .0
                .iter()
                .all(|row| row.iter().sum::<f32>() > 0.0)
        );
        let input = features(&cfg, &pcm[..pcm.len().min(w::N_SAMPLES)], &filters).unwrap();
        assert_eq!(input.dims(), &[1, 80, 3000]);
        let flat = input.flatten_all().unwrap().to_vec1::<f32>().unwrap();
        assert!(flat.iter().all(|v| v.is_finite()));
        assert!(flat.iter().any(|v| *v > 0.0));
        let vb = VarBuilder::zeros(w::DTYPE, &Device::Cpu);
        let mut model = Whisper::load(&vb, cfg).unwrap();
        let prompt = Prompt {
            initial: [5, 6, 7, 8],
            end: 4,
            silence: 9,
            space: Some(3),
        };
        // Равные логиты. Из-за масок на первом шаге остаются коды 1 и 2,
        // затем разрешается маркер конца текста. На равных побеждает последний.
        let result = decode(&mut model, &input, &prompt, |_| true).unwrap();
        assert_eq!(result, vec![2]);
        assert!(decode(&mut model, &input, &prompt, |_| false).is_err());
    }

    /// Контроль самого длинного блока и правой границы. Один импульс в
    /// середине окна имеет единичную мощность на каждой частоте. Здесь
    /// сверяем затухание в первой мел-полосе с односторонним спектром.
    #[test]
    fn impulse_has_one_sided_power() {
        let mut pcm = vec![0.0; w::N_SAMPLES];
        pcm[1600] = 1.0;
        let mut cfg = Config {
            num_mel_bins: BANDS,
            max_source_positions: 1500,
            d_model: 384,
            encoder_attention_heads: 6,
            encoder_layers: 4,
            vocab_size: 51_865,
            max_target_positions: 448,
            decoder_attention_heads: 6,
            decoder_layers: 4,
            suppress_tokens: vec![],
        };
        let filters = mel_filters();
        let tensor = features(&cfg, &pcm, &filters).unwrap();
        assert_eq!(tensor.dims(), &[1, BANDS, w::N_FRAMES]);
        let mel = tensor.flatten_all().unwrap().to_vec1::<f32>().unwrap();
        let energy: f32 = filters[..BINS].iter().sum::<f32>() * 2.0;
        assert!((mel[10] - (1.0 + energy.log10() / 4.0)).abs() < 1e-4);
        cfg.d_model = 512;
        let one = features(&cfg, &[0.0], &filters).unwrap();
        assert_eq!(one.dims(), &[1, BANDS, w::N_FRAMES]);
    }

    #[test]
    fn abort_before_opening_files() {
        let no_files = Path::new("не существующая папка");
        assert_eq!(
            run(no_files, &[0.0], "ru", |_| false).unwrap_err(),
            "Остановлено"
        );
        assert!(run(no_files, &[], "en", |_| true).is_err());
        assert!(run(no_files, &[0.0], "fr", |_| true).is_err());
        assert!(
            run(no_files, &[0.0], "uk", |_| true)
                .unwrap_err()
                .contains("config.json")
        );
    }
}
