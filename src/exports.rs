//! Экспорт в выбранное пользователем место. Имена и расширения уже
//! согласованы с пользователем до вызова этих функций. Подменять путь
//! после подтверждения нельзя, иначе можно затереть другой документ.

use crate::i18n::{tr, tr_format};
use std::{
    fs::File,
    io::{BufWriter, ErrorKind, Write},
    path::Path,
};

/// Собираем весь результат в том же каталоге, чтобы при переименовании
/// не приходилось переносить данные между томами. Ошибка кодирования,
/// нехватка места или прерванная запись оставляют прежний файл на месте.
/// При обычном раннем выходе NamedTempFile сам удаляет незавершённый файл.
fn write_atomic(
    path: &Path,
    replace: bool,
    encode: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    if path.file_name().is_none() {
        return Err(tr("Выберите имя файла.", "Choose a filename.").into());
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::Builder::new()
        .prefix(".telegaz-")
        .suffix(".part")
        .tempfile_in(dir)
        .map_err(|e| {
            tr_format!(
                "Не удалось создать временный файл. {e}",
                "Could not create a temporary file. {e}"
            )
        })?;
    encode(temp.as_file_mut())?;
    temp.as_file().sync_all().map_err(|e| {
        tr_format!(
            "Не удалось завершить запись. {e}",
            "Could not finish writing the file. {e}"
        )
    })?;

    // Даже если в момент показа диалога файла ещё не было, к моменту
    // сохранения он мог появиться. Без подтверждения не заменяем его.
    let saved = if replace {
        temp.persist(path)
    } else {
        temp.persist_noclobber(path)
    };
    match saved {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => Err(tr(
            "Файл уже существует. Выберите другое имя или подтвердите замену.",
            "A file with this name already exists. Choose another name or confirm replacement.",
        )
        .into()),
        Err(e) => Err(tr_format!(
            "Не удалось сохранить файл. {}",
            "Could not save the file. {}",
            e.error
        )),
    }
}

/// Сохраняет UTF-8 без изменения переводов строк, включая CRLF в SRT.
pub fn write_text(path: &Path, text: &str, replace: bool) -> Result<(), String> {
    write_atomic(path, replace, |file| {
        file.write_all(text.as_bytes())
            .map_err(|e| tr_format!("Ошибка записи текста. {e}", "Could not write the text. {e}"))
    })
}

/// На вход подаётся тот же моносигнал 16 кГц, что и при распознавании.
/// Сэмплы конвертируются по одному, чтобы длинная запись не потребовала
/// второй большой копии в памяти.
pub fn write_wav(path: &Path, pcm: &[f32], replace: bool) -> Result<(), String> {
    if pcm.is_empty() {
        return Err(tr(
            "В записи нет звука для экспорта.",
            "The recording contains no audio to export.",
        )
        .into());
    }
    // Для обычного PCM16 в поле размера RIFF входят 36 байт заголовков
    // и два байта на отсчёт. В заголовке классического WAV всего 32 бита.
    if pcm.len() > (u32::MAX as usize - 36) / 2 {
        return Err(tr(
            "Запись слишком длинная для одного файла WAV.",
            "The recording is too long for a single WAV file.",
        )
        .into());
    }
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let wav_err = |e: hound::Error| {
        tr_format!(
            "Ошибка записи WAV. {e}",
            "Could not write the WAV file. {e}"
        )
    };
    write_atomic(path, replace, |file| {
        let mut writer = hound::WavWriter::new(BufWriter::new(file), spec).map_err(wav_err)?;
        for &x in pcm {
            // Приведение к i16 с насыщением даёт -32768 и 32767 на краях.
            let sample = if x.is_finite() {
                (x.clamp(-1., 1.) * 32768.).round() as i16
            } else {
                0
            };
            writer.write_sample(sample).map_err(wav_err)?;
        }
        // finalize обновляет длину RIFF и сообщает об ошибке сброса буфера.
        writer.finalize().map_err(wav_err)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn exact_text_and_explicit_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Мой документ.srt");
        let text = "1\r\n00:00:00,000 --> 00:00:01,000\r\nПривет!\r\n\r\n";
        write_text(&path, text, false).unwrap();
        assert!(write_text(&path, "замена", false).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        write_text(&path, "замена", true).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "замена");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_encoder_does_not_replace_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("важный.txt");
        fs::write(&path, "исходный файл").unwrap();
        let error = write_atomic(&path, true, |file| {
            file.write_all(b"partial").unwrap();
            Err("Тестовая ошибка".into())
        });
        assert!(error.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "исходный файл");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn file_appearing_during_export_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("поздний.txt");
        let result = write_atomic(&path, false, |file| {
            file.write_all(b"first").unwrap();
            fs::write(&path, "другая версия").unwrap();
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "другая версия");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn wav_is_pcm16_mono_and_protects_existing_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Запись 1.wav");
        write_wav(
            &path,
            &[-2., -0.5, 0., 0.5, 1., 2., f32::NAN, f32::INFINITY],
            false,
        )
        .unwrap();
        assert!(write_wav(&path, &[0.], false).is_err());
        assert!(write_wav(&path, &[], true).is_err());
        let mut r = hound::WavReader::open(&path).unwrap();
        let spec = r.spec();
        assert_eq!(
            (spec.channels, spec.bits_per_sample, spec.sample_rate),
            (1, 16, 16_000)
        );
        assert_eq!(spec.sample_format, hound::SampleFormat::Int);
        let samples = r.samples::<i16>().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(samples, [-32768, -16384, 0, 16384, 32767, 32767, 0, 0]);
        drop(r);
        write_wav(&path, &[0., 1.], true).unwrap();
        assert_eq!(hound::WavReader::open(path).unwrap().duration(), 2);
    }
}
