//! Кэширует только загруженные параметры TinyASR. Для каждой записи
//! Recognizer::run заново создаёт Transcription, включая состояние VAD.
//! Ни исходный звук, ни распознанный текст не попадают в кэш.
use crate::engine::Recognizer;
use std::sync::Arc;
use std::{
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

#[derive(PartialEq, Eq)]
struct Key {
    file: PathBuf,
    threads: usize,
    version: [(u64, SystemTime); 3],
}
impl Key {
    fn read(dir: &Path, file: &str, threads: usize) -> Result<Self, String> {
        let stamp = |name: &str| -> Result<_, String> {
            let info = dir
                .join(name)
                .metadata()
                .map_err(|e| format!("{name} / {e}"))?;
            Ok((info.len(), info.modified().map_err(|e| e.to_string())?))
        };
        Ok(Self {
            file: dir.join(file),
            threads,
            version: [
                stamp(file)?,
                stamp("silero_vad.onnx")?,
                stamp("tinypar.tpar")?,
            ],
        })
    }
}
/// Только последний режим. В A/B нужны обе модели, в обычном режиме одна.
/// Экземпляр передаётся по владению из фоновой задачи обратно в окно.
#[derive(Default)]
pub struct Cache {
    items: Vec<(Key, Arc<Recognizer>)>,
}
impl Cache {
    pub fn retain(&mut self, files: &[&str], threads: usize) {
        self.items
            .retain(|(k, _)| k.threads == threads && files.iter().any(|f| k.file.ends_with(f)));
    }
    pub fn load(
        &mut self,
        dir: &Path,
        file: &str,
        threads: usize,
    ) -> Result<(Arc<Recognizer>, f64), String> {
        let start = Instant::now();
        let k = Key::read(dir, file, threads)?;
        if let Some(idx) = self.items.iter().position(|(existing, _)| existing == &k) {
            return Ok((self.items[idx].1.clone(), 0.0));
        }
        self.items.retain(|(old, _)| old.file != k.file);
        if self.items.len() >= 2 {
            self.items.remove(0);
        }
        let loaded = Arc::new(Recognizer::open_file(dir, file, threads)?);
        self.items.push((k, loaded));
        Ok((
            self.items.last().unwrap().1.clone(),
            start.elapsed().as_secs_f64(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_input_and_thread_count_affect_the_cache_key() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        for f in ["demo.tzf", "silero_vad.onnx", "tinypar.tpar"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let key = || Key::read(dir, "demo.tzf", 4).unwrap();
        assert!(key() != Key::read(dir, "demo.tzf", 2).unwrap());
        for f in ["demo.tzf", "silero_vad.onnx", "tinypar.tpar"] {
            let before = key();
            std::fs::write(dir.join(f), b"new").unwrap();
            assert!(before != key());
        }
    }

    /// Проверка на собственных файлах. Обычная CI не требует весов.
    #[test]
    #[ignore = "set TELEGAZ_MODELS and TELEGAZ_WAV"]
    fn warm_and_cold_match() {
        let dir = PathBuf::from(std::env::var_os("TELEGAZ_MODELS").unwrap());
        let wav = PathBuf::from(std::env::var_os("TELEGAZ_WAV").unwrap());
        let pcm = crate::audio::load(&wav, || true).unwrap();
        let mut cache = Cache::default();
        for file in ["en-ru-uk.tzf", "en-ru-uk.fp32.tzf"] {
            let mut reference = None;
            let mut timings = [0.; 2];
            for (pass, elapsed) in timings.iter_mut().enumerate() {
                let now = Instant::now();
                let (model, load) = cache.load(&dir, file, 4).unwrap();
                assert_eq!(load == 0., pass == 1);
                let r = model.run(&pcm, "ru", 4, |_| true).unwrap();
                *elapsed = now.elapsed().as_secs_f64();
                let pair = (r.text.clone(), crate::worker::srt(&r));
                if let Some(expected) = &reference {
                    assert_eq!(expected, &pair)
                }
                reference = Some(pair);
            }
            println!("{file} cold/warm {timings:?}");
        }
        assert_eq!(cache.items.len(), 2);
        cache.retain(&["en-ru-uk.tzf"], 4);
        assert_eq!(cache.items.len(), 1);
        cache.retain(&[], 4);
        assert!(cache.items.is_empty());
    }
}
