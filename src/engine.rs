//! Один и тот же распознаватель для окна и воспроизводимого теста.
//! Все длительности аудио измеряем в секундах. Секундомер не включает чтение WAV.
use crate::i18n::{tr, tr_format};
use serde::Serialize;
use std::{path::Path, time::Instant};
use tinyasr::{Models, Transcription};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    Int4,
    Fp32,
}

impl Precision {
    pub fn file(self) -> &'static str {
        match self {
            Self::Int4 => "en-ru-uk.tzf",
            Self::Fp32 => "en-ru-uk.fp32.tzf",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Int4 => "INT4",
            Self::Fp32 => "FP32",
        }
    }
}

/// Время одного фрагмента — относительно начала исходной дорожки.
#[derive(Clone, Default, Debug, Serialize)]
pub struct Segment {
    pub start: f32,
    pub end: f32,
    pub text: String,
}

#[derive(Clone, Default, Debug, Serialize)]
pub struct Transcript {
    pub text: String,
    pub segments: Vec<Segment>,
    pub seconds: f64,
    pub words: usize,
}

/// Объект живёт на рабочем потоке. Модель переиспользуется между файлами.
pub struct Recognizer {
    models: Models,
}
impl Recognizer {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn open(dir: &Path, precision: Precision, threads: usize) -> Result<Self, String> {
        Self::open_file(dir, precision.file(), threads)
    }
    /// Общий загрузчик для дополнительных языковых пакетов с тем же VAD.
    pub fn open_file(dir: &Path, file: &str, threads: usize) -> Result<Self, String> {
        let path = dir.join(file);
        let mut models = Models::load_file(&path, dir.join("silero_vad.onnx")).map_err(|why| {
            tr_format!(
                "Ошибка загрузки {} / {}",
                "Could not load {} / {}",
                path.display(),
                why
            )
        })?;
        models.set_para_file(Some(&dir.join("tinypar.tpar")))?;
        models.set_threads(threads);
        Ok(Self { models })
    }

    /// Обеим моделям передаём ровно те же отсчёты, без разного дополнения тишиной.
    /// Возврат false из обработчика прогресса отменяет длинную задачу.
    pub fn run(
        &self,
        pcm: &[f32],
        language: &str,
        beam: usize,
        mut keep_going: impl FnMut(f32) -> bool,
    ) -> Result<Transcript, String> {
        let start = Instant::now();
        let mut recog = Transcription::new(&self.models, language, beam)?;
        let mut output = Transcript::default();
        for (i, samples) in pcm.chunks(32_000).enumerate() {
            if !keep_going((i * 32_000) as f32 / pcm.len() as f32) {
                return Err(tr("Остановлено", "Stopped").into());
            }
            recog.push(samples);
            for words in recog.by_ref() {
                output.append(words);
            }
        }
        // Даже если последняя порция короче двух секунд, её нужно декодировать до конца.
        recog.finish();
        for words in recog {
            output.append(words);
        }
        output.seconds = start.elapsed().as_secs_f64();
        Ok(output)
    }
}
impl Transcript {
    fn append(&mut self, words: Vec<tinyasr::Word>) {
        let Some(first) = words.first() else { return };
        let mut seg = Segment {
            start: first.start,
            ..Default::default()
        };
        for word in words {
            if seg.text.trim().is_empty() {
                seg.start = word.start;
            }
            // join управляет пробелом перед токеном. Сохраняем авторские абзацы tinypar.
            if !word.text.trim().is_empty() {
                self.words += 1;
            }
            for text in [&mut self.text, &mut seg.text] {
                if !text.is_empty() && !word.join && !text.ends_with('\n') {
                    text.push(' ');
                }
                text.push_str(&word.text);
            }
            seg.end = word.end;
            if seg.text.chars().count() >= 65
                || seg.end - seg.start > 5.0
                || seg.text.ends_with(['.', '!', '?', '\n'])
            {
                if !seg.text.trim().is_empty() {
                    self.segments.push(seg);
                }
                seg = Segment {
                    start: word.end,
                    ..Default::default()
                };
            }
        }
        if !seg.text.trim().is_empty() {
            self.segments.push(seg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Дополнительный сквозной тест по собственным файлам. Модели и запись
    /// передаются путями, чтобы тест никогда не загружал данные из интернета.
    #[test]
    #[ignore = "set TELEGAZ_MODELS and TELEGAZ_WAV (16 kHz, mono, PCM16 speech in Russian)"]
    fn paired_inference() {
        let models = std::env::var_os("TELEGAZ_MODELS").expect("TELEGAZ_MODELS");
        let wav = std::env::var_os("TELEGAZ_WAV").expect("TELEGAZ_WAV");
        let mut reader = hound::WavReader::open(wav).unwrap();
        let spec = reader.spec();
        assert_eq!(
            (spec.channels, spec.sample_rate, spec.bits_per_sample),
            (1, 16000, 16)
        );
        let pcm: Vec<_> = reader
            .samples::<i16>()
            .map(|n| n.unwrap() as f32 / 32768.)
            .collect();
        for p in [Precision::Int4, Precision::Fp32] {
            let asr = Recognizer::open(Path::new(&models), p, 4).unwrap();
            let text = asr.run(&pcm, "ru", 4, |_| true).unwrap();
            assert!(text.words > 0 && !text.text.trim().is_empty());
            assert!(text.segments.iter().all(|s| s.start <= s.end));
            assert!(!text.segments.is_empty());
            assert!(asr.run(&pcm, "ru", 4, |_| false).is_err());
        }
    }
}
