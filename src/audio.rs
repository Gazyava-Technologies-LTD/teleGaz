//! Аудиовход teleGaz. Файл и запись с микрофона дают одинаковый результат
//! для TinyASR — один канал, 16 000 отсчётов в секунду, амплитуда от −1 до 1.
//! Все преобразования идут в памяти. Временные записи на диск не попадают.

use crate::i18n::{tr, tr_format};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use ogg::reading::PacketReader;
use opus_decoder::OpusDecoder;
use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use symphonia::core::{
    audio::SampleBuffer, errors::Error, formats::FormatOptions, io::MediaSourceStream, probe::Hint,
};

const HZ: u32 = 16_000;

/// Защита от некорректных значений в исходном звуке с плавающей точкой.
fn sample(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Потоковое изменение частоты. В памяти остаются готовый результат и небольшой
/// участок исходного сигнала между блоками. На границах пакетов фильтр не
/// перезапускается, поэтому в записи нет щелчков и не накапливается сдвиг.
struct Resampler {
    rate: u32,
    half: usize,
    filters: Vec<Vec<f32>>,
    pending: Vec<f32>,
    // Положение следующего выходного отсчёта относительно начала pending.
    // Единица измерения — одна 16000-я входного отсчёта.
    pos: u64,
    result: Vec<f32>,
}

impl Resampler {
    fn new(rate: u32) -> Result<Self, String> {
        if !(1_000..=768_000).contains(&rate) {
            return Err(tr_format!(
                "Недопустимая частота аудио ({rate} Гц).",
                "Invalid sample rate ({rate} Hz)."
            ));
        }
        let mut s = Self {
            rate,
            half: 0,
            filters: Vec::new(),
            pending: Vec::new(),
            pos: 0,
            result: Vec::new(),
        };
        if rate == HZ {
            return Ok(s);
        }

        // При снижении частоты отсекаем верхнюю часть спектра, иначе она
        // отразится в речевую полосу. Для каждой дробной задержки используем
        // sinc с окном Блэкмана. У частот 48 и 32 кГц всего одна фаза.
        let ratio = (HZ as f64 / rate as f64).min(1.0);
        let half = (16.0 / ratio).ceil() as usize;
        s.half = half;
        s.pending.resize(half, 0.0);
        let phases = if rate.is_multiple_of(HZ) { 1 } else { 256 };
        let cutoff = 0.92 * ratio;
        for phase in 0..phases {
            let frac = phase as f64 / phases as f64;
            let mut taps = Vec::with_capacity(2 * half + 1);
            for k in 0..=2 * half {
                let t = k as f64 - half as f64 - frac;
                let x = std::f64::consts::PI * t * cutoff;
                let a = std::f64::consts::PI * t / half as f64;
                let sinc = if x.abs() < 1e-12 { 1.0 } else { x.sin() / x };
                let window = if t.abs() > half as f64 {
                    0.0
                } else {
                    0.42 + 0.5 * a.cos() + 0.08 * (2.0 * a).cos()
                };
                taps.push((sinc * window) as f32);
            }
            // Единичное усиление постоянного сигнала во всех фазах.
            let sum: f32 = taps.iter().sum();
            for w in &mut taps {
                *w /= sum;
            }
            s.filters.push(taps);
        }
        Ok(s)
    }

    fn push(&mut self, mono: &[f32]) {
        if self.rate == HZ {
            self.result.extend(mono.iter().copied().map(sample));
            return;
        }
        self.pending.extend(mono.iter().copied().map(sample));
        let base = HZ as u64;
        let width = self.half * 2 + 1;
        loop {
            let i = (self.pos / base) as usize;
            if i + width > self.pending.len() {
                break;
            }
            let phase = ((self.pos % base) * self.filters.len() as u64 / base) as usize;
            let y = self.pending[i..i + width]
                .iter()
                .zip(&self.filters[phase])
                .map(|(x, w)| x * w)
                .sum();
            self.result.push(sample(y));
            self.pos += self.rate as u64;
        }
        // Удаляем только отсчёты, которые не войдут в следующее окно.
        let discard = (self.pos / base) as usize;
        self.pending.drain(..discard);
        self.pos %= base;
    }

    fn finish(mut self) -> Result<Vec<f32>, String> {
        // Закрываем правую половину последнего окна нулями. Это сохраняет
        // длительность записи и не добавляет задержку фильтра в начало.
        if self.half > 0 {
            self.push(&vec![0.0; self.half]);
        }
        if self.result.is_empty() {
            return Err(tr(
                "В записи нет аудиоданных.",
                "The recording contains no audio data.",
            )
            .into());
        }
        Ok(self.result)
    }
}

/// Открывает дорожку с диска. Доверяем заголовку файла, так что голосовое
/// сообщение Telegram можно открыть и с расширением .opus, и без него.
pub fn load(path: &Path, keep: impl Fn() -> bool) -> Result<Vec<f32>, String> {
    if !keep() {
        return Err(tr("Остановлено", "Stopped").into());
    }
    let mut file = File::open(path).map_err(|e| {
        tr_format!(
            "Не удалось открыть «{}». {e}",
            "Could not open “{}”. {e}",
            path.display()
        )
    })?;
    let mut magic = [0; 4];
    file.read_exact(&mut magic).map_err(|_| {
        tr(
            "Пустой или повреждённый файл.",
            "The file is empty or damaged.",
        )
    })?;
    file.rewind().map_err(|e| e.to_string())?;
    if &magic == b"OggS" {
        // Ogg — контейнер. Только поток Opus нуждается в отдельном декодере,
        // оставшиеся варианты, в частности Vorbis, читает Symphonia.
        let mut reader = PacketReader::new(BufReader::new(&mut file));
        let head = reader
            .read_packet_expected()
            .map_err(|e| tr_format!("Ошибка заголовка Ogg. {e}", "Invalid Ogg header. {e}"))?;
        if head.data.starts_with(b"OpusHead") {
            return opus(reader, head, keep);
        }
        drop(reader);
        file.rewind().map_err(|e| e.to_string())?;
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
        hint.with_extension(ext);
    }
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut media = symphonia::default::get_probe()
        .format(&hint, stream, &options, &Default::default())
        .map_err(|e| {
            tr_format!(
                "Не удалось определить формат файла. {e}",
                "Could not identify the file format. {e}"
            )
        })?
        .format;
    // У видео MP4 первой часто идёт дорожка изображения. Перебираем дорожки
    // до первого поддерживаемого аудиокодека и пропускаем все остальные.
    let (id, mut decoder) = media
        .tracks()
        .iter()
        .find_map(|track| {
            symphonia::default::get_codecs()
                .make(&track.codec_params, &Default::default())
                .ok()
                .map(|decoder| (track.id, decoder))
        })
        .ok_or(tr(
            "Нет поддерживаемой звуковой дорожки. Для MP4 и M4A нужен звук AAC-LC.",
            "No supported audio track. MP4 and M4A require AAC-LC audio.",
        ))?;
    let mut resampler: Option<Resampler> = None;
    let mut mono = Vec::new();
    let mut samples: Option<SampleBuffer<f32>> = None;
    loop {
        if !keep() {
            return Err(tr("Остановлено", "Stopped").into());
        }
        let packet = match media.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => {
                return Err(tr_format!(
                    "Ошибка чтения аудио. {e}",
                    "Could not read the audio. {e}"
                ));
            }
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(|e| {
            tr_format!(
                "Ошибка декодирования аудио. {e}",
                "Could not decode the audio. {e}"
            )
        })?;
        let spec = *decoded.spec();
        let channels = spec.channels.count();
        if channels == 0 {
            return Err(tr(
                "Аудиодорожка без каналов.",
                "The audio track has no channels.",
            )
            .into());
        }
        if decoded.frames() == 0 {
            continue;
        }
        if resampler.is_none() {
            resampler = Some(Resampler::new(spec.rate)?);
        }
        let res = resampler.as_mut().unwrap();
        if spec.rate != res.rate {
            return Err(tr(
                "Частота звука меняется внутри дорожки.",
                "The sample rate changes within the track.",
            )
            .into());
        }
        if samples
            .as_ref()
            .is_none_or(|b| b.capacity() < decoded.frames() * channels)
        {
            samples = Some(SampleBuffer::<f32>::new(decoded.frames() as u64, spec));
        }
        let buf = samples.as_mut().unwrap();
        buf.copy_interleaved_ref(decoded);
        if channels == 1 {
            res.push(buf.samples());
        } else {
            mono.clear();
            mono.extend(
                buf.samples()
                    .chunks_exact(channels)
                    .map(|frame| frame.iter().sum::<f32>() / channels as f32),
            );
            res.push(&mono);
        }
    }
    resampler
        .ok_or(tr("В файле нет звука.", "The file contains no audio."))?
        .finish()
}

/// Голосовые Telegram. По RFC 7845 pre-skip и позиции страниц всегда
/// измеряются на частоте 48 кГц, даже если исходный микрофон работал на 16 кГц.
fn opus(
    mut reader: PacketReader<BufReader<&mut File>>,
    head: ogg::Packet,
    keep: impl Fn() -> bool,
) -> Result<Vec<f32>, String> {
    let h = &head.data;
    if h.len() < 19 || h[8] > 15 || !(1..=2).contains(&h[9]) || h[18] != 0 {
        return Err(tr(
            "Ожидается обычный Ogg Opus с одним или двумя каналами.",
            "Expected a standard mono or stereo Ogg Opus file.",
        )
        .into());
    }
    let serial = head.stream_serial();
    let channels = h[9] as usize;
    let skip = u16::from_le_bytes([h[10], h[11]]) as u64;
    let gain_db = i16::from_le_bytes([h[16], h[17]]) as f32 / 256.0;
    let gain = 10.0_f32.powf(gain_db / 20.0);
    let mut decoder = OpusDecoder::new(48_000, channels)
        .map_err(|e| tr_format!("Ошибка запуска Opus. {e}", "Could not initialize Opus. {e}"))?;
    let mut pcm = vec![0.0f32; decoder.max_frame_size_per_channel() * channels];
    let mut mono = Vec::new();
    let mut res = Resampler::new(48_000)?;
    let mut decoded = 0_u64;
    let mut origin = None;
    let mut tags = false;
    while let Some(p) = reader
        .read_packet()
        .map_err(|e| tr_format!("Ошибка чтения Ogg. {e}", "Could not read the Ogg file. {e}"))?
    {
        if !keep() {
            return Err(tr("Остановлено", "Stopped").into());
        }
        if p.stream_serial() != serial {
            continue;
        }
        if !tags {
            if !p.data.starts_with(b"OpusTags") {
                return Err(tr(
                    "Повреждён заголовок OpusTags.",
                    "The OpusTags header is damaged.",
                )
                .into());
            }
            tags = true;
            continue;
        }
        if p.data.is_empty() {
            return Err(tr("Пустой звуковой пакет Opus.", "Empty Opus audio packet.").into());
        }
        let n = decoder
            .decode_float(&p.data, &mut pcm, false)
            .map_err(|e| {
                tr_format!(
                    "Ошибка декодирования голосового сообщения. {e}",
                    "Could not decode the voice message. {e}"
                )
            })?;
        let start = skip.saturating_sub(decoded).min(n as u64) as usize;
        let mut end = n;
        // На первой странице с аудио возможен ненулевой сдвиг времени.
        // Последняя страница сообщает точную длину, исключая дополнение
        // кодека в конце последнего пакета. Сначала обрезаем, затем фильтруем.
        if p.last_in_page() && p.absgp_page() != u64::MAX {
            let gp = p.absgp_page();
            let offset = *origin.get_or_insert_with(|| gp.saturating_sub(decoded + n as u64));
            if p.last_in_stream() {
                end = gp.saturating_sub(offset + decoded).min(n as u64) as usize;
            }
        }
        if start < end {
            mono.clear();
            mono.extend(
                pcm[start * channels..end * channels]
                    .chunks_exact(channels)
                    .map(|frame| frame.iter().sum::<f32>() * gain / channels as f32),
            );
            res.push(&mono);
        }
        decoded += n as u64;
        if p.last_in_stream() {
            break;
        }
    }
    res.finish()
}

/// Сеанс записи с системного входа. Устройство открывается только в start().
/// Пока интерфейс хранит Recorder, системный поток принадлежит этому сеансу.
/// При отмене или закрытии окна достаточно освободить объект.
pub struct Recorder {
    stream: Stream,
    meter: Arc<AtomicU32>,
    failure: Arc<Mutex<Option<String>>>,
    worker: std::thread::JoinHandle<Result<Vec<f32>, String>>,
}

impl Recorder {
    /// Вызывается явным действием пользователя. Сохраняем родной формат
    /// устройства, поскольку многие драйверы не открывают моно 16 кГц.
    pub fn start() -> Result<Self, String> {
        let device = cpal::default_host().default_input_device().ok_or(tr(
            "Микрофон не найден. Проверьте устройство ввода в настройках звука.",
            "No microphone found. Check the input device in your sound settings.",
        ))?;
        let supported = device.default_input_config().map_err(|e| {
            tr_format!(
                "Нет доступа к микрофону. Проверьте разрешения системы. {e}",
                "Microphone access denied. Check your system permissions. {e}"
            )
        })?;
        let config = supported.config();
        if config.channels == 0 {
            return Err(tr(
                "Микрофон не передаёт звуковые каналы.",
                "The microphone provides no audio channels.",
            )
            .into());
        }
        match supported.sample_format() {
            SampleFormat::F32 => Self::open::<f32>(device, config),
            SampleFormat::F64 => Self::open::<f64>(device, config),
            SampleFormat::I8 => Self::open::<i8>(device, config),
            SampleFormat::I16 => Self::open::<i16>(device, config),
            SampleFormat::I32 => Self::open::<i32>(device, config),
            SampleFormat::I64 => Self::open::<i64>(device, config),
            SampleFormat::U8 => Self::open::<u8>(device, config),
            SampleFormat::U16 => Self::open::<u16>(device, config),
            SampleFormat::U32 => Self::open::<u32>(device, config),
            SampleFormat::U64 => Self::open::<u64>(device, config),
            kind => Err(tr_format!(
                "Неподдерживаемый формат микрофона ({kind}).",
                "Unsupported microphone format ({kind})."
            )),
        }
    }

    /// Обработчик устройства только сводит каналы и передаёт блок в очередь.
    /// Фильтрация и накопление записи идут отдельно от интерфейса и драйвера.
    fn open<T>(device: cpal::Device, config: cpal::StreamConfig) -> Result<Self, String>
    where
        T: cpal::SizedSample,
        f32: cpal::FromSample<T>,
    {
        let channels = config.channels as usize;
        let mut resampler = Resampler::new(config.sample_rate.0)?;
        let meter = Arc::new(AtomicU32::new(0));
        let level = meter.clone();
        let failure = Arc::new(Mutex::new(None));
        let overflow = failure.clone();
        let error = failure.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(128);
        let mut smooth = 0.0_f32;
        let stream = device
            .build_input_stream(
                &config,
                move |data: &[T], _| {
                    let mut mono = Vec::with_capacity(data.len() / channels);
                    let mut power = 0.0;
                    for frame in data.chunks_exact(channels) {
                        let x = sample(
                            frame.iter().map(|&v| v.to_sample::<f32>()).sum::<f32>()
                                / channels as f32,
                        );
                        power += x * x;
                        mono.push(x);
                    }
                    if mono.is_empty() {
                        return;
                    }
                    // Шкала индикатора логарифмическая, от −60 до 0 дБ.
                    // Сглаживание и шкала не изменяют сам записываемый сигнал.
                    let db = 10.0 * (power / mono.len() as f32).max(1e-6).log10();
                    smooth = (smooth * 0.9).max((db / 60.0 + 1.0).clamp(0.0, 1.0));
                    level.store(smooth.to_bits(), Ordering::Relaxed);
                    if tx.try_send(mono).is_err()
                        && let Ok(mut msg) = overflow.lock()
                    {
                        msg.get_or_insert_with(|| {
                            tr(
                                "Не удалось записать звук без пропусков. Повторите запись.",
                                "The recording has gaps. Try recording again.",
                            )
                            .to_owned()
                        });
                    }
                },
                move |e| {
                    if let Ok(mut msg) = error.lock() {
                        *msg = Some(tr_format!(
                            "Микрофон отключён или недоступен. {e}",
                            "The microphone is disconnected or unavailable. {e}"
                        ));
                    }
                },
                None,
            )
            .map_err(|e| {
                tr_format!(
                    "Не удалось открыть микрофон. Проверьте разрешение на запись. {e}",
                    "Could not open the microphone. Check your recording permissions. {e}"
                )
            })?;
        let worker = std::thread::Builder::new()
            .name("teleGaz-mic".into())
            .spawn(move || {
                for block in rx {
                    resampler.push(&block);
                }
                resampler.finish()
            })
            .map_err(|e| {
                tr_format!(
                    "Не удалось начать обработку звука. {e}",
                    "Could not start audio processing. {e}"
                )
            })?;
        stream.play().map_err(|e| {
            tr_format!(
                "Не удалось начать запись. {e}",
                "Could not start recording. {e}"
            )
        })?;
        Ok(Self {
            stream,
            meter,
            failure,
            worker,
        })
    }

    /// Уровень от 0 до 1. Чтение индикатора не блокирует запись.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.meter.load(Ordering::Relaxed))
    }

    /// Закрываем микрофон до ожидания результата. Вместе с обработчиком
    /// освобождается отправитель очереди, и рабочий поток дочитывает её хвост.
    pub fn stop(self) -> Result<(Vec<f32>, Option<String>), String> {
        drop(self.stream);
        let audio = self.worker.join().map_err(|_| {
            tr(
                "Сбой при обработке записи.",
                "Could not process the recording.",
            )
        })?;
        // При сбое устройства уже принятый звук остаётся доступен для экспорта.
        let warning = self.failure.lock().ok().and_then(|mut slot| slot.take());
        match audio {
            Ok(data) => Ok((data, warning)),
            Err(e) => Err(warning.unwrap_or(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Тот же сигнал, разбитый на пакеты разной длины, должен давать те же
    /// отсчёты и не расходиться во времени с цельным файлом.
    #[test]
    fn packet_boundaries_do_not_change_audio() {
        for rate in [8_000, 16_000, 22_050, 32_000, 44_100, 48_000, 96_000] {
            let input: Vec<f32> = (0..4097).map(|i| (i as f32 * 0.023).sin()).collect();
            let mut whole = Resampler::new(rate).unwrap();
            let mut parts = Resampler::new(rate).unwrap();
            whole.push(&input);
            for chunk in input.chunks(37) {
                parts.push(chunk);
            }
            let actual = parts.finish().unwrap();
            assert_eq!(
                actual.len(),
                (input.len() * HZ as usize).div_ceil(rate as usize)
            );
            assert_eq!(actual, whole.finish().unwrap());
        }
    }

    /// Проверяем, что тон выше новой частоты Найквиста не превращается
    /// в ложный звук в полезной полосе, а низкая частота проходит.
    #[test]
    fn resampling_filters_out_ultrahigh_frequencies() {
        let amplitude = |freq: f64| {
            let input: Vec<f32> = (0..4800)
                .map(|i| (std::f64::consts::TAU * freq * i as f64 / 48_000.0).sin() as f32)
                .collect();
            let mut res = Resampler::new(48_000).unwrap();
            res.push(&input);
            let audio = res.finish().unwrap();
            audio[30..audio.len() - 30]
                .iter()
                .map(|x| x.abs())
                .fold(0.0, f32::max)
        };
        assert!(amplitude(1_000.0) > 0.99);
        assert!(amplitude(12_000.0) < 0.001);
    }

    /// Драйвер может вернуть пустой блок или отдельный нечисловой отсчёт.
    /// В последнем случае сохраняем длительность блока, заменяя отсчёт тишиной.
    #[test]
    fn invalid_samples_do_not_propagate() {
        assert!(Resampler::new(0).is_err());
        assert!(Resampler::new(48_000).unwrap().finish().is_err());
        let mut res = Resampler::new(HZ).unwrap();
        res.push(&[f32::NAN, f32::INFINITY, -1.5, 0.2, 1.1]);
        assert_eq!(res.finish().unwrap(), [0.0, 0.0, -1.0, 0.2, 1.0]);
    }
}
