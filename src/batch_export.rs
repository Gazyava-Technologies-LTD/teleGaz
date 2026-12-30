//! Пакетный экспорт расшифровок. В архив и выбранную папку попадают
//! только тексты UTF-8. Исходные пути не используются для записи.
use crate::i18n::{tr, tr_format};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[derive(Clone, Debug)]
pub struct TextFile {
    /// Имя исходной записи. Принимаются оба разделителя пути на любой ОС.
    pub name: String,
    /// Готовая расшифровка. Сохраняем пробелы, пустые строки и переводы строк.
    pub text: String,
}

fn reserved(stem: &str) -> bool {
    // Устройства Windows остаются зарезервированными и с расширением:
    // например, у CON.часть.wav нужно проверить именно первую часть.
    let head = stem
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        head.as_str(),
        "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || head
        .strip_prefix("COM")
        .or_else(|| head.strip_prefix("LPT"))
        .is_some_and(|s| {
            matches!(
                s,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

fn stem(name: &str) -> String {
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let leaf = if leaf.as_bytes().get(1) == Some(&b':') && leaf.as_bytes()[0].is_ascii_alphabetic()
    {
        &leaf[2..]
    } else {
        leaf
    };
    let base = leaf.rsplit_once('.').map_or(leaf, |(left, _)| left);
    let mut clean = String::new();
    for c in base.chars() {
        // Запрещённые знаки заменяем по одному. Также убираем управляющие
        // символы направления письма, способные скрыть расширение имени.
        let unsafe_char = c.is_control()
            || matches!(c,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' |
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
        let c = if unsafe_char { '_' } else { c };
        // Оставляем запас для « (номер).txt» в пределах 255 байтов UTF-8.
        // Ограничиваем длину на границе символа даже для кириллицы и эмодзи.
        if clean.len() + c.len_utf8() > 220 {
            break;
        }
        clean.push(c);
    }
    let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if clean.is_empty() {
        tr("Запись", "Recording").into()
    } else if reserved(clean) {
        format!("_{clean}")
    } else {
        clean.into()
    }
}

/// Сравниваем имена без учёта регистра и на Linux, чтобы набор можно
/// было распаковать на Windows. У каждого основания свой следующий номер.
#[derive(Default)]
struct Names {
    taken: HashSet<String>,
    next: HashMap<String, usize>,
}

impl Names {
    fn take(&mut self, base: &str) -> String {
        let number = self.next.entry(base.to_lowercase()).or_insert(1);
        loop {
            let name = if *number == 1 {
                format!("{base}.txt")
            } else {
                format!("{base} ({number}).txt")
            };
            *number += 1;
            // Проверяем и готовое имя. Запись «Встреча (2).mp3» могла
            // заранее занять номер, который нужен второй «Встрече».
            if self.taken.insert(name.to_lowercase()) {
                return name;
            }
        }
    }
}

/// Имена в порядке входных записей. Этот же список используется в ZIP.
pub fn names(files: &[TextFile]) -> Vec<String> {
    let mut pool = Names::default();
    files
        .iter()
        .map(|file| pool.take(&stem(&file.name)))
        .collect()
}

fn temporary(dir: &Path) -> Result<NamedTempFile, String> {
    tempfile::Builder::new()
        .prefix(".telegaz-")
        .suffix(".part")
        .tempfile_in(dir)
        .map_err(|e| {
            tr_format!(
                "Не удалось создать временный файл. {e}",
                "Could not create a temporary file. {e}"
            )
        })
}

fn save_one(dir: &Path, pool: &mut Names, file: &TextFile) -> Result<PathBuf, String> {
    let base = stem(&file.name);
    let mut temp = temporary(dir)?;
    temp.write_all(file.text.as_bytes())
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| {
            tr_format!(
                "Не удалось записать текст. {e}",
                "Could not write the text. {e}"
            )
        })?;
    loop {
        let path = dir.join(pool.take(&base));
        match temp.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            // За время записи другой процесс мог занять выбранное имя.
            // Меняем только имя, сохраняем уже подготовленный текст.
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => temp = error.file,
            Err(error) => {
                return Err(tr_format!(
                    "Не удалось сохранить текст. {}",
                    "Could not save the text. {}",
                    error.error
                ));
            }
        }
    }
}

/// Папка уже выбрана пользователем. Готовые тексты остаются на месте
/// при ошибке следующей записи. Возвращаем фактические пути с суффиксами.
pub fn folder(dir: &Path, files: &[TextFile]) -> Result<Vec<PathBuf>, String> {
    if files.is_empty() {
        return Err(tr("Нет расшифровок для экспорта.", "No transcripts to export.").into());
    }
    let mut pool = Names::default();
    let entries = fs::read_dir(dir).map_err(|e| {
        tr_format!(
            "Не удалось открыть выбранную папку. {e}",
            "Could not open the selected folder. {e}"
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            tr_format!(
                "Не удалось прочитать содержимое папки. {e}",
                "Could not read the contents of the folder. {e}"
            )
        })?;
        pool.taken
            .insert(entry.file_name().to_string_lossy().to_lowercase());
    }
    let mut paths = Vec::with_capacity(files.len());
    for file in files {
        let path = save_one(dir, &mut pool, file).map_err(|e| {
            tr_format!(
                "{e} Сохранено файлов {} из {}.",
                "{e} Saved {} of {} files.",
                paths.len(),
                files.len()
            )
        })?;
        paths.push(path);
    }
    Ok(paths)
}

/// Создаём архив рядом с выбранным файлом. До завершения центрального
/// каталога ZIP и сброса данных на диск старый документ не трогаем.
pub fn archive(path: &Path, files: &[TextFile], replace: bool) -> Result<(), String> {
    if files.is_empty() {
        return Err(tr("Нет расшифровок для экспорта.", "No transcripts to export.").into());
    }
    if path.file_name().is_none() {
        return Err(tr("Выберите имя архива.", "Choose a name for the archive.").into());
    }
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = temporary(dir)?;
    let mut writer = ZipWriter::new(temp.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, file) in names(files).into_iter().zip(files) {
        let large = file.text.len() as u64 >= u32::MAX as u64;
        writer
            .start_file(name, options.large_file(large))
            .map_err(|e| {
                tr_format!(
                    "Не удалось добавить текст в ZIP. {e}",
                    "Could not add the text to the ZIP archive. {e}"
                )
            })?;
        writer.write_all(file.text.as_bytes()).map_err(|e| {
            tr_format!(
                "Не удалось записать текст в ZIP. {e}",
                "Could not write the text to the ZIP archive. {e}"
            )
        })?;
    }
    writer
        .finish()
        .map_err(|e| {
            tr_format!(
                "Не удалось завершить ZIP. {e}",
                "Could not finish the ZIP archive. {e}"
            )
        })?
        .sync_all()
        .map_err(|e| {
            tr_format!(
                "Не удалось записать ZIP на диск. {e}",
                "Could not write the ZIP archive to disk. {e}"
            )
        })?;
    let saved = if replace {
        temp.persist(path)
    } else {
        temp.persist_noclobber(path)
    };
    match saved {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => Err(tr(
            "Архив уже существует. Выберите другое имя или подтвердите замену.",
            "An archive with this name already exists. Choose another name or confirm replacement.",
        )
        .into()),
        Err(e) => Err(tr_format!(
            "Не удалось сохранить архив. {}",
            "Could not save the archive. {}",
            e.error
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Read};

    fn text(name: &str, body: &str) -> TextFile {
        TextFile {
            name: name.into(),
            text: body.into(),
        }
    }

    #[test]
    fn duplicate_stems_and_explicit_numbers() {
        let files = [
            text("Встреча.май.wav", ""),
            text("Встреча.май (2).mp3", ""),
            text("ВСТРЕЧА.МАЙ.ogg", ""),
            text("Встреча.май.m4a", ""),
            text("Диалог", ""),
        ];
        assert_eq!(
            names(&files),
            [
                "Встреча.май.txt",
                "Встреча.май (2).txt",
                "ВСТРЕЧА.МАЙ (3).txt",
                "Встреча.май (4).txt",
                "Диалог.txt",
            ]
        );
    }

    #[test]
    fn paths_controls_and_device_names_are_not_exported() {
        let files = [
            text(r"..\..\папка/запись.mp3", ""),
            text(r"C:\путь\NUL.mp3", ""),
            text("/home/папка/con.часть.ogg", ""),
            text("LPT².wav", ""),
            text("com1 .wav", ""),
            text("a<>:\"|?*\n\u{202e}.wav", ""),
            text("..", ""),
            text("../", ""),
            text(".wav", ""),
            text("COM10.raw", ""),
        ];
        let list = names(&files);
        assert_eq!(
            list,
            [
                "запись.txt",
                "_NUL.txt",
                "_con.часть.txt",
                "_LPT².txt",
                "_com1.txt",
                "a_________.txt",
                "Запись (2).txt",
                "Запись (3).txt",
                "Запись (4).txt",
                "COM10.txt",
            ]
        );
        for name in list {
            assert_eq!(Path::new(&name).components().count(), 1);
            assert!(!name.contains(['\\', '/', ':']));
        }
    }

    #[test]
    fn truncation_preserves_unicode_and_reserves_number_space() {
        let left = "ё🎙".repeat(90);
        let files = [
            text(&format!("{left}1.mp3"), ""),
            text(&format!("{left}2.wav"), ""),
        ];
        let list = names(&files);
        assert!(list.iter().all(|n| n.len() <= 255 && n.starts_with("ё🎙")));
        assert!(list[1].ends_with(" (2).txt"));
        assert_ne!(list[0], list[1]);
    }

    #[test]
    fn folder_avoids_existing_files_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        fs::write(path.join("ГОЛОС.TXT"), "прошлый текст").unwrap();
        fs::create_dir(path.join("голос (2).txt")).unwrap();
        let files = [
            text("../голос.ogg", "первый\n"),
            text("Голос.wav", "второй\r\n"),
        ];
        let saved = folder(path, &files).unwrap();
        assert_eq!(
            saved,
            [path.join("голос (3).txt"), path.join("Голос (4).txt")]
        );
        let again = folder(path, &files).unwrap();
        assert_eq!(
            again,
            [path.join("голос (5).txt"), path.join("Голос (6).txt")]
        );
        for (i, p) in saved.iter().enumerate() {
            assert_eq!(fs::read_to_string(p).unwrap(), files[i].text);
        }
        assert_eq!(
            fs::read_to_string(path.join("ГОЛОС.TXT")).unwrap(),
            "прошлый текст"
        );
        assert!(path.join("голос (2).txt").is_dir());
        assert_eq!(fs::read_dir(path).unwrap().count(), 6);
    }

    #[test]
    fn late_collision_is_retried_without_rewriting() {
        let dir = tempfile::tempdir().unwrap();
        let mut pool = Names::default();
        // Файл появился уже после получения списка занятых имён.
        fs::write(dir.path().join("тест.txt"), "соседний экспорт").unwrap();
        let result = save_one(dir.path(), &mut pool, &text("тест.wav", "текущее окно")).unwrap();
        assert_eq!(result, dir.path().join("тест (2).txt"));
        assert_eq!(fs::read_to_string(result).unwrap(), "текущее окно");
        assert_eq!(
            fs::read_to_string(dir.path().join("тест.txt")).unwrap(),
            "соседний экспорт"
        );
    }

    #[test]
    fn archive_contains_only_flat_utf8_texts_in_selected_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("выбор.zip");
        let files = [
            text(r"C:\папка\Ёжик.wav", "Ночь.\r\nСверчки. 🎙\n"),
            text("../../ёжик.mp3", "  Привет!  "),
            text("CON.aac", ""),
        ];
        archive(&path, &files, false).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        assert_eq!(zip.len(), files.len());
        let list = names(&files);
        for (index, original) in files.iter().enumerate() {
            let mut item = zip.by_index(index).unwrap();
            assert_eq!(item.name().unwrap(), list[index]);
            assert_eq!(item.compression(), CompressionMethod::Stored);
            let mut bytes = Vec::new();
            item.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, original.text.as_bytes());
        }
    }

    #[test]
    fn archive_replacement_requires_consent_and_no_partial_files_remain() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("старый.zip");
        fs::write(&path, "сохранить").unwrap();
        let files = [text("голос.ogg", "новая версия")];
        assert!(archive(&path, &files, false).is_err());
        assert!(archive(&path, &[], true).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "сохранить");
        archive(&path, &files, true).unwrap();
        assert!(zip::ZipArchive::new(File::open(&path).unwrap()).is_ok());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(folder(dir.path(), &[]).is_err());
        assert!(folder(&path, &files).is_err());
        assert!(names(&[]).is_empty());
    }
}
