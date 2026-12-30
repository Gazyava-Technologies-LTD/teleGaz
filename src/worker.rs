//! Задания для рабочего потока. Никаких объектов окна и устройств внутри.
//! Одно декодирование файла кормит обе модели в режиме сравнения.
use crate::i18n::tr;
use crate::{
    audio, download,
    engine::{Precision, Segment, Transcript},
    gigaam,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Quick,
    Full,
    Both,
    Extra(&'static str),
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Quick => "INT4",
            Self::Full => "FP32",
            Self::Both => "A/B",
            Self::Extra(id) => gigaam::name(id)
                .or_else(|| catalog_item(id).map(|m| m.title()))
                .unwrap_or(id),
        }
    }
}
pub fn catalog_item(id: &str) -> Option<&'static download::Model> {
    download::CATALOG.iter().find(|m| m.id == id)
}
pub fn languages(mode: Mode) -> &'static [&'static str] {
    match mode {
        Mode::Extra(id) => catalog_item(id).map(|m| m.languages).unwrap_or(&["ru"]),
        _ => &["ru", "en", "uk"],
    }
}
pub fn native(mode: Mode) -> bool {
    match mode {
        Mode::Extra(id) => catalog_item(id).is_some_and(|m| !m.whisper),
        _ => true,
    }
}
#[derive(Clone)]
pub struct Clip {
    pub name: String,
    /// Для диктовки все повторные запуски разделяют одну отметку экспорта WAV.
    pub recording: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Длительность и пики сохраняются даже после освобождения PCM у фоновой вкладки.
    pub sample_count: usize,
    pub samples: Arc<Vec<f32>>,
    pub peaks: Vec<f32>,
}
impl Clip {
    /// Имя файла всегда показываем как есть, даже если оно совпало с переводом.
    pub fn display_name(&self) -> &str {
        if self.recording.is_some() {
            tr("Запись с микрофона", "Microphone recording")
        } else {
            &self.name
        }
    }
    pub fn unsaved_audio(&self) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|saved| !saved.load(Ordering::Relaxed))
    }
    /// Считаем огибающую один раз. В окне рисуем реальные максимумы модулей
    /// отсчётов вместо декоративной анимации, которая не связана с записью.
    pub fn new(name: String, pcm: Vec<f32>) -> Self {
        let peaks = pcm
            .chunks(pcm.len().div_ceil(148).max(1))
            .map(|block| block.iter().map(|x| x.abs()).fold(0., f32::max))
            .collect();
        Self {
            name,
            recording: None,
            sample_count: pcm.len(),
            samples: Arc::new(pcm),
            peaks,
        }
    }
    pub fn duration(&self) -> f32 {
        self.sample_count as f32 / 16000.
    }
}
pub enum Input {
    File(PathBuf),
    Ready(Clip),
}
#[derive(Clone)]
pub struct Recognition {
    pub label: &'static str,
    pub text: Transcript,
    pub load: Option<f64>,
    pub edited: Option<String>,
    pub saved: Option<String>,
    pub highlight: Vec<std::ops::Range<usize>>,
}
impl Recognition {
    /// В журнале храним стабильный ключ, чтобы смена языка не меняла результат.
    pub fn is_recording(&self) -> bool {
        self.label == "Microphone"
    }
    pub fn display_label(&self) -> &'static str {
        if self.is_recording() {
            tr("Микрофон", "Microphone")
        } else {
            Mode::Extra(self.label).label()
        }
    }
    /// Ручные изменения не участвуют ни в подсветке расхождений, ни в SRT.
    pub fn display(&self) -> &str {
        self.edited.as_deref().unwrap_or(&self.text.text)
    }
    pub fn dirty(&self) -> bool {
        self.display() != self.saved.as_deref().unwrap_or(&self.text.text)
    }
}
#[derive(Clone)]
pub struct Entry {
    pub id: usize,
    pub clip: Clip,
    pub results: Vec<Recognition>,
    pub language: &'static str,
    pub beam: usize,
    pub chosen: usize,
}
impl Entry {
    pub fn unsaved(&self) -> bool {
        self.clip.unsaved_audio() || self.results.iter().any(Recognition::dirty)
    }
    /// Сразу помещаем звук в журнал. Ошибка модели и отмена распознавания
    /// оставляют доступными прослушивание и сохранение WAV.
    pub fn recording(id: usize, clip: Clip, language: &'static str) -> Self {
        Self {
            id,
            clip,
            language,
            beam: 0,
            chosen: 0,
            results: vec![Recognition {
                label: "Microphone",
                text: Transcript::default(),
                load: None,
                edited: None,
                saved: None,
                highlight: vec![],
            }],
        }
    }
}
pub struct Job {
    pub id: usize,
    pub input: Input,
    pub mode: Mode,
    pub lang: &'static str,
    pub beam: usize,
    pub threads: usize,
    pub status: Arc<AtomicUsize>,
}
/// Значение вне шкалы процентов не может столкнуться с обычным прогрессом.
pub const CANCEL: usize = usize::MAX;
impl Job {
    pub fn run(self, cache: &mut crate::cache::Cache) -> Result<Entry, String> {
        self.run_at(cache, crate::root().join("models"))
    }
    pub(crate) fn run_at(
        self,
        cache: &mut crate::cache::Cache,
        dir: PathBuf,
    ) -> Result<Entry, String> {
        let clip = match self.input {
            Input::File(path) => {
                let data = audio::load(&path, || self.status.load(Ordering::Relaxed) != CANCEL)?;
                Clip::new(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                    data,
                )
            }
            Input::Ready(c) => c,
        };
        if clip.samples.is_empty() {
            return Err(tr("Пустая звуковая дорожка", "Empty audio track").into());
        }

        let blank = |label, text, load| Recognition {
            label,
            text,
            load,
            edited: None,
            saved: None,
            highlight: vec![],
        };
        let notify = |p: f32| {
            self.status
                .fetch_max((p.clamp(0., 1.) * 100.) as usize, Ordering::Relaxed)
                != CANCEL
        };
        // Не устанавливаем ничего по факту открытия аудио. Веса уже должны
        // находиться в каталоге, который заполняется только по кнопке.
        if let Mode::Extra(id) = self.mode {
            if !languages(self.mode).contains(&self.lang) {
                return Err(tr(
                    "Выберите язык из пакета",
                    "Choose a language included in the model",
                )
                .into());
            }
            let beginning = Instant::now();
            let (text, load) = if native(self.mode) {
                let file = format!("{id}.tzf");
                cache.retain(&[&file], self.threads);
                let (asr, load) = cache.load(&dir, &file, self.threads)?;
                (
                    asr.run(&clip.samples, self.lang, self.beam, notify)?,
                    Some(load),
                )
            } else {
                cache.retain(&[], self.threads);
                let spans = if gigaam::name(id).is_some() {
                    gigaam::run(&dir, id, &clip.samples, self.threads, notify)?
                } else {
                    telegaz_whisper::run(&dir.join(id), &clip.samples, self.lang, notify)?
                };
                let mut output = Transcript::default();
                for (start, end, text) in spans {
                    if text.trim().is_empty() {
                        continue;
                    }
                    if !output.text.is_empty() {
                        output.text.push(' ');
                    }
                    output.text.push_str(text.trim());
                    output.segments.push(Segment { start, end, text });
                }
                output.words = output.text.split_whitespace().count();
                output.seconds = beginning.elapsed().as_secs_f64();
                (output, None)
            };
            return Ok(Entry {
                id: self.id,
                clip,
                results: vec![blank(id, text, load)],
                language: self.lang,
                beam: if native(self.mode) { self.beam } else { 0 },
                chosen: 0,
            });
        }
        let variants: &[_] = match self.mode {
            Mode::Quick => &[Precision::Int4],
            Mode::Full => &[Precision::Fp32],
            Mode::Both => &[Precision::Int4, Precision::Fp32],
            Mode::Extra(_) => unreachable!(),
        };
        // В A/B делим выбранный бюджет CPU, а не удваиваем его. На одном
        // потоке оставляем последовательный вариант для слабых устройств.
        let parallel = variants.len() == 2 && self.threads >= 2;
        let threads = if parallel {
            self.threads / 2
        } else {
            self.threads
        };
        cache.retain(
            &variants.iter().map(|p| p.file()).collect::<Vec<_>>(),
            threads,
        );
        let mut loaded = Vec::new();
        for p in variants {
            if self.status.load(Ordering::Relaxed) == CANCEL {
                return Err(tr("Остановлено", "Stopped").into());
            }
            loaded.push(cache.load(&dir, p.file(), threads)?);
        }
        let fractions = [AtomicUsize::new(0), AtomicUsize::new(0)];
        let run = |i: usize| -> Result<Recognition, String> {
            let (asr, load) = &loaded[i];
            let update = |fraction: f32| {
                fractions[i].store((fraction * 100.) as usize, Ordering::Relaxed);
                let sum = fractions
                    .iter()
                    .map(|p| p.load(Ordering::Relaxed))
                    .sum::<usize>();
                self.status
                    .fetch_max(sum / variants.len(), Ordering::Relaxed)
                    != CANCEL
            };
            let text = asr.run(&clip.samples, self.lang, self.beam, update)?;
            if !update(1.) {
                return Err(tr("Остановлено", "Stopped").into());
            }
            Ok(blank(variants[i].label(), text, Some(*load)))
        };
        let mut results = if parallel {
            std::thread::scope(|scope| -> Result<Vec<Recognition>, String> {
                let other = std::thread::Builder::new()
                    .name("teleGaz-fp32".into())
                    .spawn_scoped(scope, || run(1));
                let a = run(0);
                let b = match other {
                    Ok(handle) => handle
                        .join()
                        .map_err(|_| tr("Ошибка потока FP32", "FP32 worker thread failed"))?,
                    Err(_) => run(1),
                };
                Ok(vec![a?, b?])
            })?
        } else {
            (0..variants.len())
                .map(run)
                .collect::<Result<Vec<_>, _>>()?
        };
        // Вычисляем отличия один раз в фоне, а не заново при каждой прокрутке.
        if results.len() == 2 {
            let [a, b] = crate::diff::ranges(&results[0].text.text, &results[1].text.text);
            results[0].highlight = a;
            results[1].highlight = b;
        }
        Ok(Entry {
            id: self.id,
            clip,
            chosen: results.len() - 1,
            results,
            language: self.lang,
            beam: self.beam,
        })
    }
}
/// Формат SRT требует запятых перед миллисекундами и пустых строк между блоками.
pub fn srt(r: &Transcript) -> String {
    fn stamp(t: f32) -> String {
        let ms = (t * 1000.).round() as u64;
        format!(
            "{:02}:{:02}:{:02},{:03}",
            ms / 3600000,
            ms / 60000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    }
    r.segments
        .iter()
        .enumerate()
        .map(|(i, s)| {
            format!(
                "{}\r\n{} --> {}\r\n{}\r\n\r\n",
                i + 1,
                stamp(s.start),
                stamp(s.end.max(s.start + 0.001)),
                s.text.split_whitespace().collect::<Vec<_>>().join(" ")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recording_survives_without_model() {
        let mut clip = Clip::new("Запись".into(), vec![0.1; 16000]);
        let saved = Arc::new(std::sync::atomic::AtomicBool::new(false));
        clip.recording = Some(saved.clone());
        let entry = Entry::recording(3, clip.clone(), "ru");
        assert!(entry.unsaved());
        saved.store(true, Ordering::Relaxed);
        assert!(!entry.unsaved());
        let status = Arc::new(AtomicUsize::new(CANCEL));
        let j = Job {
            id: 4,
            input: Input::File("cancelled".into()),
            mode: Mode::Both,
            beam: 4,
            threads: 4,
            lang: "ru",
            status,
        };
        assert_eq!(
            j.run_at(&mut Default::default(), PathBuf::new())
                .err()
                .as_deref(),
            Some("Остановлено")
        );
        assert_eq!(entry.clip.samples.len(), 16000);
    }

    /// Проверяем, что два параллельных распознавателя действительно используют
    /// ровно те же семплы и возвращают те же строки и SRT, что одиночные.
    #[test]
    #[ignore = "set TELEGAZ_MODELS and TELEGAZ_WAV"]
    fn real_pair_in_background() {
        let dir = PathBuf::from(std::env::var_os("TELEGAZ_MODELS").unwrap());
        let wav = PathBuf::from(std::env::var_os("TELEGAZ_WAV").unwrap());
        let make = |mode| Job {
            id: 1,
            input: Input::File(wav.clone()),
            mode,
            lang: "ru",
            threads: 4,
            beam: 4,
            status: Arc::new(AtomicUsize::new(0)),
        };
        let mut cache = crate::cache::Cache::default();
        let results = [Mode::Quick, Mode::Full, Mode::Both, Mode::Both].map(|mode| {
            let begin = Instant::now();
            let e = make(mode).run_at(&mut cache, dir.clone()).unwrap();
            println!(
                "Job {:?}  {:.1} ms",
                mode,
                begin.elapsed().as_secs_f64() * 1000.
            );
            e
        });
        for i in 0..2 {
            let original = &results[i].results[0];
            for j in [2, 3] {
                let paired = &results[j].results[i];
                assert_eq!(paired.text.text, original.text.text);
                assert_eq!(srt(&paired.text), srt(&original.text));
                assert_eq!(paired.load == Some(0.), j == 3);
            }
        }
    }
}
