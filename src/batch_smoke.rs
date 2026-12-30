//! Сквозная проверка пакетного распознавания без окна и сети.
//! TELEGAZ_WAV указывает на любой WAV из каталога с 0001.wav…0020.wav.
//! В TELEGAZ_MODELS должны лежать обе модели, Silero VAD и TinyPar.

use crate::{
    batch_export::{self, TextFile},
    cache::Cache,
    worker::{Input, Job, Mode},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::Read,
    path::PathBuf,
    sync::{Arc, atomic::AtomicUsize},
};

#[test]
#[ignore = "set TELEGAZ_MODELS and TELEGAZ_WAV to a clip beside 0001.wav through 0020.wav"]
fn twenty_ab_clips_to_folder_and_zip() {
    let models = PathBuf::from(env::var_os("TELEGAZ_MODELS").expect("TELEGAZ_MODELS"));
    let wav = PathBuf::from(env::var_os("TELEGAZ_WAV").expect("TELEGAZ_WAV"));
    let temp = tempfile::tempdir().unwrap();
    let damaged = temp.path().join("broken.wav");
    fs::write(&damaged, b"RIF").unwrap();

    // Повреждённая запись добавляется между десятой и одиннадцатой.
    // После ошибки номер задания и номер WAV уже не совпадают.
    let mut queue: Vec<_> = (1..=20)
        .map(|n| wav.with_file_name(format!("{n:04}.wav")))
        .collect();
    queue.insert(10, damaged.clone());

    let mut cache = Cache::default();
    let mut files = Vec::with_capacity(20);
    let mut expected = BTreeMap::new();
    let mut failed = Vec::new();
    for (index, path) in queue.iter().enumerate() {
        let job = Job {
            id: index + 1,
            input: Input::File(path.clone()),
            mode: Mode::Both,
            lang: "ru",
            threads: 4,
            beam: 4,
            status: Arc::new(AtomicUsize::new(0)),
        };
        let entry = match job.run_at(&mut cache, models.clone()) {
            Ok(entry) => entry,
            Err(error) => {
                assert_eq!(path, &damaged, "Ошибка распознавания: {error}");
                failed.push(index);
                continue;
            }
        };
        assert_ne!(path, &damaged);
        assert_eq!(entry.id, index + 1);
        assert_eq!(entry.clip.name, path.file_name().unwrap().to_str().unwrap());
        assert_eq!(entry.results.len(), 2);
        assert_eq!(entry.results[0].label, "INT4");
        assert_eq!(entry.results[1].label, "FP32");
        for result in &entry.results {
            assert!(
                !result.display().trim().is_empty(),
                "{path:?} / {}",
                result.label
            );
        }

        // Имя эталона берём из исходного пути независимо от логики экспортёра.
        // К следующей итерации сохраняем только строки, освобождая PCM.
        let name = format!("{}.txt", path.file_stem().unwrap().to_str().unwrap());
        let chosen = &entry.results[entry.chosen];
        assert!(expected.insert(name, chosen.text.text.clone()).is_none());
        files.push(TextFile {
            name: entry.clip.name,
            text: chosen.display().to_owned(),
        });
    }
    assert_eq!(failed, [10]);
    assert_eq!(files.len(), 20);
    assert_eq!(files.last().unwrap().name, "0020.wav");

    let folder = temp.path().join("texts");
    fs::create_dir(&folder).unwrap();
    let saved = batch_export::folder(&folder, &files).unwrap();
    let wanted: BTreeSet<_> = expected.keys().map(|name| folder.join(name)).collect();
    assert_eq!(saved.len(), expected.len());
    assert_eq!(saved.into_iter().collect::<BTreeSet<_>>(), wanted);
    let actual: BTreeSet<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|item| item.unwrap().path())
        .collect();
    assert_eq!(actual, wanted);
    for (name, text) in &expected {
        assert_eq!(
            fs::read(folder.join(name)).unwrap(),
            text.as_bytes(),
            "{name}"
        );
    }

    // Читаем записи по индексам, чтобы заметить дубликаты внутри архива.
    // Порядок записи не важен, сравниваются точные имена и байты UTF-8.
    let archive = temp.path().join("texts.zip");
    batch_export::archive(&archive, &files, false).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(archive).unwrap()).unwrap();
    assert_eq!(zip.len(), expected.len());
    for i in 0..zip.len() {
        let mut item = zip.by_index(i).unwrap();
        let name = item.name().unwrap().into_owned();
        let text = expected
            .remove(&name)
            .unwrap_or_else(|| panic!("Лишняя или повторная запись ZIP: {name}"));
        let mut bytes = Vec::new();
        item.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, text.as_bytes(), "{name}");
    }
    assert!(expected.is_empty());
}
