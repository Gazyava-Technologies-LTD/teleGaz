//! Воспроизведение уже подготовленной монофонической записи TinyASR.
//! Держим Arc исходных отсчётов, поэтому переход к слову в длинной записи
//! не требует копирования звука или повторного открытия исходного файла.

use crate::i18n::{tr, tr_format};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const SOURCE_HZ: u64 = 16_000;

/// Позиция задаётся дробью с частотой устройства в знаменателе. При каждом
/// выходном кадре прибавляем ровно 16 000 к числителю. При таком счёте даже
/// на длинных записях и частоте 44,1 кГц не накапливается ошибка округления.
struct Cursor {
    pcm: Arc<Vec<f32>>,
    rate: u64,
    pos: u64,
    limit: u64,
}

impl Cursor {
    fn new(pcm: Arc<Vec<f32>>, start: usize, rate: u32) -> Self {
        let rate = u64::from(rate);
        Self {
            rate,
            pos: start as u64 * rate,
            limit: pcm.len() as u64 * rate,
            pcm,
        }
    }

    /// Обработчик устройства заполняет только предоставленный ему буфер.
    /// На правой границе записи повторяем последний отсчёт до конца его
    /// интервала. Остаток буфера заполняем тишиной, в том числе для u16.
    fn fill<T: cpal::SizedSample + cpal::FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
    ) {
        let mut frames = data.chunks_exact_mut(channels);
        while self.pos < self.limit {
            let Some(frame) = frames.next() else {
                break;
            };
            let i = (self.pos / self.rate) as usize;
            let fraction = (self.pos % self.rate) as f32 / self.rate as f32;
            let left = self.pcm[i];
            let right = self.pcm.get(i + 1).copied().unwrap_or(left);
            let value = left + fraction * (right - left);
            let safe = if value.is_finite() {
                value.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            // Один и тот же отсчёт отправляем во все каналы устройства.
            frame.fill(T::from_sample(safe));
            self.pos += SOURCE_HZ;
        }
        for frame in frames.by_ref() {
            frame.fill(T::EQUILIBRIUM);
        }
        frames.into_remainder().fill(T::EQUILIBRIUM);
    }
}

/// Состояние, доступное интерфейсу без блокировок. Момент завершения
/// хранится в наносекундах от запуска сеанса. Ноль означает, что драйвер
/// ещё не запросил первый блок и двигать указатель воспроизведения рано.
struct Clock {
    epoch: Instant,
    end_ns: AtomicU64,
    submitted: AtomicBool,
    failed: AtomicBool,
}

impl Clock {
    fn now(&self) -> u64 {
        self.epoch.elapsed().as_nanos() as u64
    }
}

/// Сеанс владеет потоком вывода. При остановке, перемотке или закрытии
/// окна достаточно освободить Player. Драйвер прекратит запрашивать звук.
pub struct Player {
    _stream: Stream,
    clock: Arc<Clock>,
    start: f64,
    duration: f64,
}

impl Player {
    /// Начинает проигрывание с позиции from в секундах от начала файла.
    pub fn play(pcm: Arc<Vec<f32>>, from: f32) -> Result<Self, String> {
        if pcm.is_empty() {
            return Err(tr(
                "Для воспроизведения нужна непустая запись.",
                "The recording is empty and cannot be played.",
            )
            .into());
        }
        if !from.is_finite() {
            return Err(tr(
                "Не удалось определить позицию воспроизведения.",
                "Could not determine the playback position.",
            )
            .into());
        }
        let start = (f64::from(from.max(0.0)) * SOURCE_HZ as f64).round() as usize;
        if start >= pcm.len() {
            return Err(tr(
                "Выбрана позиция за концом записи.",
                "The selected position is past the end of the recording.",
            )
            .into());
        }

        let device = cpal::default_host().default_output_device().ok_or(tr(
            "Устройство вывода звука не найдено. Проверьте динамики или наушники.",
            "No audio output device found. Check your speakers or headphones.",
        ))?;
        let supported = device.default_output_config().map_err(|e| {
            tr_format!(
                "Не удалось получить параметры устройства вывода. {e}",
                "Could not get the audio output settings. {e}"
            )
        })?;
        let config = supported.config();
        if config.channels == 0 || config.sample_rate.0 == 0 {
            return Err(tr(
                "Устройство вывода вернуло неверные параметры звука.",
                "The output device returned invalid audio settings.",
            )
            .into());
        }
        match supported.sample_format() {
            SampleFormat::F32 => Self::open::<f32>(device, config, pcm, start),
            SampleFormat::I16 => Self::open::<i16>(device, config, pcm, start),
            SampleFormat::U16 => Self::open::<u16>(device, config, pcm, start),
            SampleFormat::I32 => Self::open::<i32>(device, config, pcm, start),
            SampleFormat::F64 => Self::open::<f64>(device, config, pcm, start),
            other => Err(tr_format!(
                "Устройство вывода использует неподдерживаемый формат {other}.",
                "The output device uses an unsupported format ({other})."
            )),
        }
    }

    fn open<T: cpal::SizedSample + cpal::FromSample<f32>>(
        device: cpal::Device,
        config: cpal::StreamConfig,
        pcm: Arc<Vec<f32>>,
        start: usize,
    ) -> Result<Self, String> {
        let duration = pcm.len() as f64 / SOURCE_HZ as f64;
        let channels = config.channels as usize;
        let mut cursor = Cursor::new(pcm, start, config.sample_rate.0);
        let clock = Arc::new(Clock {
            epoch: Instant::now(),
            end_ns: AtomicU64::new(0),
            submitted: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        });
        let progress = clock.clone();
        let errors = clock.clone();
        let stream = device
            .build_output_stream(
                &config,
                move |data: &mut [T], info| {
                    if cursor.pos >= cursor.limit {
                        data.fill(T::EQUILIBRIUM);
                        return;
                    }
                    // Пока блок лежит в очереди драйвера, звук ещё не слышен.
                    // Учитываем эту задержку, чтобы подсветка слов шла в такт,
                    // а интерфейс не оборвал последний звук при удалении Player.
                    let stamp = info.timestamp();
                    let latency = stamp
                        .playback
                        .duration_since(&stamp.callback)
                        .unwrap_or_default();
                    let remaining =
                        (cursor.limit - cursor.pos) as f64 / (SOURCE_HZ * cursor.rate) as f64;
                    let end = progress.now()
                        + latency.as_nanos() as u64
                        + Duration::from_secs_f64(remaining).as_nanos() as u64;
                    progress.end_ns.store(end, Ordering::Relaxed);
                    cursor.fill(data, channels);
                    if cursor.pos >= cursor.limit {
                        progress.submitted.store(true, Ordering::Release);
                    }
                },
                move |e| {
                    errors.failed.store(true, Ordering::Release);
                    eprintln!(
                        "{}",
                        tr_format!(
                            "Не удалось продолжить воспроизведение. {e}",
                            "Could not resume playback. {e}"
                        )
                    );
                },
                None,
            )
            .map_err(|e| {
                tr_format!(
                    "Не удалось открыть устройство вывода звука. {e}",
                    "Could not open the audio output device. {e}"
                )
            })?;
        stream.play().map_err(|e| {
            tr_format!(
                "Не удалось начать воспроизведение. {e}",
                "Could not start playback. {e}"
            )
        })?;
        Ok(Self {
            _stream: stream,
            clock,
            start: start as f64 / SOURCE_HZ as f64,
            duration,
        })
    }

    /// Текущее время от начала всей записи, включая пропущенную при переходе часть.
    pub fn position(&self) -> f32 {
        let end = self.clock.end_ns.load(Ordering::Relaxed);
        if end == 0 {
            return self.start as f32;
        }
        let remaining = end.saturating_sub(self.clock.now()) as f64 * 1e-9;
        (self.duration - remaining).clamp(self.start, self.duration) as f32
    }

    /// Дожидаемся окончания последнего блока или прекращаем ожидание
    /// при отключении устройства, чтобы кнопка вернулась в исходное состояние.
    pub fn finished(&self) -> bool {
        self.clock.failed.load(Ordering::Acquire)
            || (self.clock.submitted.load(Ordering::Acquire)
                && self.clock.now() >= self.clock.end_ns.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Проверки заполняют обычные массивы в памяти и не открывают устройство.
    #[test]
    fn stereo_seek_and_interpolation() {
        let mut cursor = Cursor::new(Arc::new(vec![-1.0, 0.0, 0.5]), 1, 32_000);
        let mut dst = [1.0_f32; 10];
        cursor.fill(&mut dst, 2);
        assert_eq!(dst, [0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0]);
    }

    #[test]
    fn silence_uses_the_device_format() {
        let pcm = Arc::new(vec![0.5, -0.5]);
        let mut unsigned = [0u16; 3];
        let mut signed = [0i16; 3];
        Cursor::new(pcm.clone(), 0, 16_000).fill(&mut unsigned, 1);
        Cursor::new(pcm, 0, 16_000).fill(&mut signed, 1);
        assert_eq!(unsigned, [49_152, 16_384, 32_768]);
        assert_eq!(signed, [16_384, -16_384, 0]);
    }

    #[test]
    fn one_second_at_fractional_rate() {
        let mut cursor = Cursor::new(Arc::new(vec![0.5; 16_000]), 0, 44_100);
        let mut dst = vec![0.0_f32; 44_101];
        for chunk in dst.chunks_mut(123) {
            cursor.fill(chunk, 1);
        }
        assert!(dst[..44_100].iter().all(|&x| x == 0.5));
        assert_eq!(dst[44_100], 0.0);
        assert_eq!(cursor.pos, cursor.limit);
    }
}
