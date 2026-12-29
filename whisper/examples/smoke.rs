//! Проверка на локальных весах. Из каталога whisper запустите
//! cargo run --release --example smoke -- "папка модели" "путь к записи.wav" ru
//! Нужен одноканальный WAV PCM 16 бит, 16 кГц. Загрузка моделей из сети не предусмотрена.

use std::{env, path::PathBuf, process::ExitCode};

fn recognize() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let usage = "Укажите папку модели, путь к WAV и язык ru, en или uk.";
    let dir = PathBuf::from(args.next().ok_or(usage)?);
    let file = PathBuf::from(args.next().ok_or(usage)?);
    let language = args.next().unwrap_or_else(|| "ru".into());
    let mut wav =
        hound::WavReader::open(&file).map_err(|e| format!("Не удалось открыть WAV. {e}"))?;
    let spec = wav.spec();
    if spec.channels != 1
        || spec.sample_rate != 16_000
        || spec.bits_per_sample != 16
        || spec.sample_format != hound::SampleFormat::Int
    {
        return Err("Для этой проверки нужен WAV PCM 16 бит, 16 кГц, моно.".into());
    }
    let pcm = wav
        .samples::<i16>()
        .map(|v| {
            v.map(|s| f32::from(s) / 32768.0)
                .map_err(|e| format!("Ошибка чтения WAV. {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let start = std::time::Instant::now();
    let result = telegaz_whisper::run(&dir, &pcm, language.to_str().ok_or(usage)?, |_| true)?;
    for (begin, end, text) in &result {
        println!("[{begin:.2}–{end:.2}] {text}");
    }
    if result.is_empty() {
        println!("Речь не найдена.");
    }
    eprintln!("Готово за {:.2} с.", start.elapsed().as_secs_f32());
    Ok(())
}

fn main() -> ExitCode {
    match recognize() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
