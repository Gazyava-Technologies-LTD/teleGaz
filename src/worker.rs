//! Задания для рабочего потока. Никаких объектов окна и устройств внутри.
//! Одно декодирование файла кормит обе модели в режиме сравнения.
use crate::{
    audio, download,
    engine::{Precision, Recognizer, Segment, Transcript},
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
                .or_else(|| catalog_item(id).map(|m| m.title))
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
    pub samples: Arc<Vec<f32>>,
    pub peaks: Vec<f32>,
}
impl Clip {
    /// Считаем огибающую один раз. В окне рисуем реальные максимумы модулей
    /// отсчётов вместо декоративной анимации, которая не связана с записью.
    pub fn new(name: String, pcm: Vec<f32>) -> Self {
        let peaks = pcm
            .chunks(pcm.len().div_ceil(148).max(1))
            .map(|block| block.iter().map(|x| x.abs()).fold(0., f32::max))
            .collect();
        Self {
            name,
            samples: Arc::new(pcm),
            peaks,
        }
    }
    pub fn duration(&self) -> f32 {
        self.samples.len() as f32 / 16000.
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
    /// Ручные изменения не участвуют ни в подсветке расхождений, ни в SRT.
    pub fn display(&self) -> &str {
        self.edited.as_deref().unwrap_or(&self.text.text)
    }
    pub fn dirty(&self) -> bool {
        self.edited
            .as_ref()
            .is_some_and(|s| Some(s) != self.saved.as_ref())
    }
}
#[derive(Clone)]
pub struct Entry {
    pub clip: Clip,
    pub results: Vec<Recognition>,
    pub language: &'static str,
    pub beam: usize,
    pub chosen: usize,
}
pub struct Job {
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
    pub fn run(self) -> Result<Entry, String> {
        let clip = match self.input {
            Input::File(path) => {
                let data = audio::load(&path)?;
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
            return Err("Пустая звуковая дорожка".into());
        }
        let dir = crate::root().join("models");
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
                return Err("Выберите язык из пакета".into());
            }
            let beginning = Instant::now();
            let (text, load) = if native(self.mode) {
                let asr = Recognizer::open_file(&dir, &format!("{id}.tzf"), self.threads)?;
                let load = beginning.elapsed().as_secs_f64();
                (
                    asr.run(&clip.samples, self.lang, self.beam, notify)?,
                    Some(load),
                )
            } else {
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
                clip,
                results: vec![blank(self.mode.label(), text, load)],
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
        let mut results = Vec::new();
        for (i, &p) in variants.iter().enumerate() {
            if self.status.load(Ordering::Relaxed) == CANCEL {
                return Err("Остановлено".into());
            }
            let start = Instant::now();
            let asr = Recognizer::open(&crate::root().join("models"), p, self.threads)?;
            let load = start.elapsed().as_secs_f64();
            let text = asr.run(&clip.samples, self.lang, self.beam, |fraction| {
                let all = (i * 100 + (100. * fraction) as usize) / variants.len();
                // fetch_max не перетрёт отмену даже между двумя квантами работы.
                self.status.fetch_max(all, Ordering::Relaxed) != CANCEL
            })?;
            results.push(blank(p.label(), text, Some(load)));
        }
        // Вычисляем отличия один раз в фоне, а не заново при каждой прокрутке.
        if results.len() == 2 {
            let [a, b] = crate::diff::ranges(&results[0].text.text, &results[1].text.text);
            results[0].highlight = a;
            results[1].highlight = b;
        }
        Ok(Entry {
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
