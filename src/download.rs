//! Установка языковых пакетов и их зависимостей по явной команде пользователя.
//! Каталог статический. Чтение списка и проверка наличия моделей не требуют сети.
//! Загрузку следует запускать в рабочем потоке, не в обработчике отрисовки.

use crate::i18n::{tr, tr_format};
#[path = "fp32.rs"]
mod fp32;

use flate2::read::GzDecoder;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    HuggingFace,
    GitHub,
}

#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub id: &'static str,
    title: (&'static str, &'static str),
    pub languages: &'static [&'static str],
    /// Размер самой модели с Hugging Face. Для расчёта всех недостающих
    /// зависимостей используйте download_bytes.
    pub bytes: u64,
    pub whisper: bool,
    revision: &'static str,
    files: &'static [Artifact],
    github: Option<Artifact>,
}

// Hugging Face публикует SHA-256 для LFS-файлов. Для обычных файлов в Git
// опубликован идентификатор blob, который вычисляется вместе с заголовком
// объекта. Это разные форматы. Идентификатор Git нельзя сравнивать с SHA-256.
#[derive(Clone, Copy, Debug)]
enum Checksum {
    Sha256(&'static str),
    GitBlob(&'static str),
}

#[derive(Clone, Copy, Debug)]
struct Artifact {
    filename: &'static str,
    size: u64,
    checksum: Checksum,
}

const HF_REV: &str = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";
const GH_REV: &str = "c2e03f26442ab2e4b9e14c3919a85eede2f86d84";

/// Базовые режимы вынесены из списка дополнительных языков в отдельные
/// строки окна. Идентификаторы совпадают с именами файлов без суффикса TZF.
pub const INT4: &str = "en-ru-uk";
pub const FP32: &str = "en-ru-uk.fp32";

/// Эти файлы нужны всем версиям TinyASR. Две модели могут пользоваться
/// одним экземпляром VAD и разметчика абзацев. Для Whisper они не нужны.
struct Support {
    name: &'static str,
    size: u64,
    hash: &'static str,
    hf: Artifact,
    github: Artifact,
}

const SUPPORT: &[Support] = &[
    Support {
        name: "silero_vad.onnx",
        size: 2_204_103,
        hash: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
        hf: Artifact {
            filename: "silero_vad.onnx.gz",
            size: 1_936_861,
            checksum: Checksum::Sha256(
                "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
            ),
        },
        github: Artifact {
            filename: "silero_vad.onnx.gz",
            size: 1_936_861,
            checksum: Checksum::GitBlob("a7c248644718ed29544de783889463a292995045"),
        },
    },
    Support {
        name: "tinypar.tpar",
        size: 809_036,
        hash: "0a1d94dd4580a67ba3a38946ff66681e2640bf02e411604410a12b6103896ac9",
        hf: Artifact {
            filename: "tinypar.tpar.gz",
            size: 714_826,
            checksum: Checksum::Sha256(
                "cc84c450dd4e4fd84932e09f1e4154cced22ce2026a2e949d26ceeca072a4d50",
            ),
        },
        github: Artifact {
            filename: "tinypar.tpar.gz",
            size: 714_848,
            checksum: Checksum::GitBlob("32979b5bb15f2d83da7d5de3a78cd2c402d41011"),
        },
    },
];

const TOKENIZER: Artifact = Artifact {
    filename: "tokenizer.json",
    size: 2_480_466,
    checksum: Checksum::GitBlob("1e95340ff836fad1b5932e800fb7b8c5e6d78a74"),
};

// Метаданные получены с /api/models/openai/whisper-{tiny,base}?blobs=true.
// Используем именно многоязычные варианты, без суффикса .en. В languages
// перечислены языки для выбора в интерфейсе, а не все языки Whisper.
macro_rules! whisper {
    ($id:literal,$title:literal,$rev:literal,$config:literal,$n:literal,$hash:literal) => {
        Model {
            id: $id,
            title: ($title, $title),
            languages: &[
                "ru", "en", "uk", "fr", "de", "es", "it", "pt", "pl", "cs", "sk", "kk", "be", "zh",
            ],
            whisper: true,
            bytes: $n + 1_983 + TOKENIZER.size,
            revision: $rev,
            files: &[
                Artifact {
                    filename: "config.json",
                    size: 1_983,
                    checksum: Checksum::GitBlob($config),
                },
                TOKENIZER,
                Artifact {
                    filename: "model.safetensors",
                    size: $n,
                    checksum: Checksum::Sha256($hash),
                },
            ],
            github: None,
        }
    };
}

// Размеры и идентификаторы зафиксированы отдельно по деревьям двух
// репозиториев. Некоторые .gz различаются даже по размеру. GitHub хранит
// сами архивы в Git, а не текстовые указатели Git LFS.
macro_rules! pack {
    ($id:literal,$title:expr,$langs:expr,$n:literal,$hash:literal,$gh_n:literal,$blob:literal) => {
        Model {
            id: $id,
            title: $title,
            languages: $langs,
            whisper: false,
            bytes: $n,
            revision: HF_REV,
            files: &[Artifact {
                filename: concat!($id, ".tzf.gz"),
                size: $n,
                checksum: Checksum::Sha256($hash),
            }],
            github: Some(Artifact {
                filename: concat!($id, ".tzf.gz"),
                size: $gh_n,
                checksum: Checksum::GitBlob($blob),
            }),
        }
    };
}

const QUICK: Model = pack!(
    "en-ru-uk",
    ("TinyASR INT4", "TinyASR INT4"),
    &["en", "ru", "uk"],
    33_400_935,
    "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
    33_400_935,
    "b3c9fc7d8f0270eaeae847dfb85d43e81450308f"
);
const FULL: Model = Model {
    id: FP32,
    title: ("TinyASR FP32", "TinyASR FP32"),
    languages: QUICK.languages,
    bytes: 1_949 + 38_868 + 1_001_368 + 264_887_600,
    whisper: false,
    revision: HF_REV,
    files: &[
        Artifact {
            filename: "config.json",
            size: 1_949,
            checksum: Checksum::Sha256(fp32::CONFIG_SHA),
        },
        Artifact {
            filename: "tokens.json",
            size: 38_868,
            checksum: Checksum::Sha256(fp32::TOKENS_SHA),
        },
        Artifact {
            filename: "eou_head.dequantized.safetensors",
            size: 1_001_368,
            checksum: Checksum::Sha256(fp32::EOU_SHA),
        },
        Artifact {
            filename: "model.safetensors",
            size: 264_887_600,
            checksum: Checksum::Sha256(fp32::ASR_SHA),
        },
    ],
    github: None,
};

fn model(id: &str) -> Option<&'static Model> {
    match id {
        INT4 => Some(&QUICK),
        FP32 => Some(&FULL),
        _ => CATALOG.iter().find(|m| m.id == id),
    }
}

#[rustfmt::skip]
pub static CATALOG: &[Model] = &[
    whisper!("whisper-tiny", "Whisper Tiny",
        "169d4a4341b33bc18d8881c4b69c2e104e1cc0af", "417aa9de49a132dd3eb6a56d3be2718b15f08917",
        151_061_672, "7ebd0e69e78190ffe1438491fa05cc1f5c1aa3a4c4db3bc1723adbb551ea2395"),
    whisper!("whisper-base", "Whisper Base",
        "e37978b90ca9030d5170a5c07aadb050351a65bb", "708cca09e7e8a9364e444efe8b4f9c2691fc5f51",
        290_403_936, "07cadb9f25677c8d50df603e66a98fbd842cce45047139baeb16e6219a1e807b"),
    pack!("fr-de", ("Французский и немецкий", "French and German"), &["fr","de"],
        32_274_593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
        32_274_593, "12ade73014b8d33d2b7b12fa23b8e8fd5e9180e0"),
    pack!("en-es-it-pt", ("Английский, испанский, итальянский и португальский", "English, Spanish, Italian and Portuguese"), &["en","es","it","pt"],
        32_201_841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
        32_201_841, "fa7fd4dd5521159511303a93b307cef17dfbd7b7"),
    pack!("kk-ky", ("Казахский и кыргызский", "Kazakh and Kyrgyz"), &["kk","ky"],
        37_766_858, "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12",
        37_766_871, "2c7ee4f5d434a94861f4b47bc2fa406a59605ee1"),
    pack!("be", ("Белорусский", "Belarusian"), &["be"],
        36_771_925, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744",
        36_771_925, "4511fad2161cfce94c09f848f9a7ce9930f0c2af"),
    pack!("zh", ("Китайский", "Chinese"), &["zh"],
        37_248_428, "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59",
        37_248_441, "ba43ae0609a817720c61a403bf7f7dd3039740b4"),
    pack!("pl-cs-sk", ("Польский, чешский и словацкий", "Polish, Czech and Slovak"), &["pl","cs","sk"],
        31_813_763, "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd",
        31_813_790, "793fdfaa21522e330f0e2d62b8bd8154be4d40df"),
];

impl Model {
    pub fn title(&self) -> &'static str {
        tr(self.title.0, self.title.1)
    }
    fn destination(&self, models: &Path) -> PathBuf {
        if self.whisper {
            models.join(self.id)
        } else {
            models.join(format!("{}.tzf", self.id))
        }
    }

    fn artifacts(&self, source: Source) -> Result<&[Artifact], String> {
        match source {
            Source::HuggingFace => Ok(self.files),
            Source::GitHub => self
                .github
                .as_ref()
                .map(std::slice::from_ref)
                .ok_or_else(|| {
                    tr_format!(
                        "Для {} выберите Hugging Face.",
                        "Select Hugging Face for {}.",
                        self.title()
                    )
                }),
        }
    }

    fn url(&self, source: Source, name: &str) -> String {
        let rev = self.revision;
        match source {
            Source::GitHub => {
                format!("https://raw.githubusercontent.com/dkaraush/tinyasr/{GH_REV}/models/{name}")
            }
            Source::HuggingFace if self.whisper => format!(
                "https://huggingface.co/openai/{}/resolve/{rev}/{name}",
                self.id
            ),
            Source::HuggingFace if self.id == FP32 && !name.ends_with(".gz") => format!(
                "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{rev}/checkpoints/float32/en-ru-uk/{name}"
            ),
            Source::HuggingFace => format!(
                "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{rev}/models/{name}"
            ),
        }
    }
}

fn has_header(path: &Path) -> bool {
    let mut magic = [0; 4];
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && matches!(magic, [b'T', b'Z', b'F', b'1'..=b'7'])
}

fn size_matches(path: &Path, bytes: u64) -> bool {
    fs::metadata(path).is_ok_and(|d| d.is_file() && d.len() == bytes)
}

fn primary_ready(models: &Path, m: &Model) -> bool {
    let path = m.destination(models);
    if m.whisper {
        m.files
            .iter()
            .all(|f| size_matches(&path.join(f.filename), f.size))
    } else {
        let valid_size = match m.id {
            INT4 => size_matches(&path, 38_257_705),
            FP32 => size_matches(&path, 253_129_917),
            _ => fs::metadata(&path).is_ok_and(|d| d.is_file() && d.len() > 1_000_000),
        };
        valid_size && has_header(&path)
    }
}

/// Быстрая проверка для отрисовки. Полные контрольные суммы сравниваем
/// при установке, а не при каждом кадре. Не принимаем произвольные пути.
pub fn installed(models: &Path, id: &str) -> bool {
    model(id).is_some_and(|m| {
        primary_ready(models, m)
            && (m.whisper
                || SUPPORT
                    .iter()
                    .all(|f| size_matches(&models.join(f.name), f.size)))
    })
}

/// При чистой установке FP32 сначала получаем INT4 как шаблон конвертации.
/// Если FP32 уже есть, то для распознавания сам шаблон больше не требуется.
/// Возвращаем именно те файлы, которые будут запрошены после подтверждения.
fn plan(models: &Path, m: &Model, source: Source) -> Result<Vec<Artifact>, String> {
    let main = m.artifacts(source)?;
    let mut files = Vec::new();
    if !m.whisper {
        for f in SUPPORT {
            if !size_matches(&models.join(f.name), f.size) {
                files.push(match source {
                    Source::HuggingFace => f.hf,
                    Source::GitHub => f.github,
                });
            }
        }
    }
    if !primary_ready(models, m) {
        if m.id == FP32 && !primary_ready(models, &QUICK) {
            files.extend_from_slice(QUICK.artifacts(source)?);
        }
        files.extend_from_slice(main);
    }
    Ok(files)
}

/// Размер по сети отличается от размера распакованного контейнера.
pub fn download_bytes(models: &Path, id: &str, source: Source) -> u64 {
    model(id)
        .and_then(|m| plan(models, m, source).ok())
        .map_or(0, |files| files.iter().map(|f| f.size).sum())
}

/// Временная папка на том же диске. Даже при отмене или ошибке удаляем
/// исключительно каталог, который этот вызов сам создал через create_dir.
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn io_error(e: std::io::Error) -> String {
    tr_format!(
        "Не удалось записать или прочитать модель. {e}",
        "Could not read or write the model. {e}"
    )
}

fn proceed(cb: &mut impl FnMut(u64, u64) -> bool, done: u64, total: u64) -> Result<(), String> {
    if cb(done, total) {
        Ok(())
    } else {
        Err(tr("Загрузка отменена.", "Download cancelled.").into())
    }
}

/// Проверяем длину до каждой записи, чтобы ответ сервера не мог бесконечно
/// заполнять диск. Для файлов Git считаем и Git blob, и SHA-256. Контрольное
/// чтение с диска ниже использует именно SHA-256 для всех типов источников.
fn verified_copy(
    mut input: impl Read,
    path: &Path,
    file: &Artifact,
    already: u64,
    total: u64,
    progress: &mut impl FnMut(u64, u64) -> bool,
) -> Result<(), String> {
    let mut sha = Sha256::new();
    let mut git = Sha1::new();
    git.update(format!("blob {}\0", file.size));
    let mut out = File::create_new(path).map_err(io_error)?;
    let mut buf = vec![0; 128 * 1024];
    let mut wrote = 0u64;
    loop {
        let n = input.read(&mut buf).map_err(|e| {
            tr_format!(
                "Не удалось получить {}. {e}",
                "Could not download {}. {e}",
                file.filename
            )
        })?;
        if n == 0 {
            break;
        }
        wrote += n as u64;
        if wrote > file.size {
            return Err(tr_format!(
                "Размер {} превышает ожидаемый.",
                "{} is larger than expected.",
                file.filename
            ));
        }
        let bytes = &buf[..n];
        sha.update(bytes);
        if matches!(file.checksum, Checksum::GitBlob(_)) {
            git.update(bytes);
        }
        out.write_all(bytes).map_err(io_error)?;
        proceed(progress, already + wrote, total)?;
    }
    if wrote != file.size {
        return Err(tr_format!(
            "Получен неполный файл {}. Повторите загрузку.",
            "Incomplete download of {}. Try again.",
            file.filename
        ));
    }
    let digest = sha.finalize();
    let matched = match file.checksum {
        Checksum::Sha256(hash) => hex::encode(digest) == hash,
        Checksum::GitBlob(id) => hex::encode(git.finalize()) == id,
    };
    if !matched {
        return Err(tr_format!(
            "Контрольная сумма {} не совпала. Установка прервана.",
            "Checksum mismatch for {}. Installation stopped.",
            file.filename
        ));
    }
    out.sync_all().map_err(io_error)?;
    drop(out);
    let mut saved = File::open(path).map_err(io_error)?;
    let mut on_disk = Sha256::new();
    loop {
        let n = saved.read(&mut buf).map_err(io_error)?;
        if n == 0 {
            break;
        }
        on_disk.update(&buf[..n]);
        proceed(progress, already + wrote, total)?;
    }
    if on_disk.finalize() != digest {
        return Err(tr_format!(
            "Ошибка проверки SHA-256 после записи {}.",
            "SHA-256 verification failed after writing {}.",
            file.filename
        ));
    }
    Ok(())
}

/// В архиве ожидается ровно один поток gzip. Имя из
/// заголовка архива никогда не используется в качестве пути на диске.
fn unpack(
    gzip: &Path,
    target: &Path,
    done: u64,
    total: u64,
    cb: &mut impl FnMut(u64, u64) -> bool,
) -> Result<(), String> {
    let mut input = GzDecoder::new(BufReader::new(File::open(gzip).map_err(io_error)?));
    let mut out = File::create_new(target).map_err(io_error)?;
    let mut sha = Sha256::new();
    let mut buf = vec![0; 128 * 1024];
    let mut nbytes = 0usize;
    loop {
        let n = input.read(&mut buf).map_err(|e| {
            tr_format!(
                "Ошибка распаковки модели. {e}",
                "Could not unpack the model. {e}"
            )
        })?;
        if n == 0 {
            break;
        }
        nbytes += n;
        if nbytes > 128 * 1024 * 1024 {
            return Err(tr(
                "Размер распакованной модели превышает допустимый.",
                "The unpacked model is too large.",
            )
            .into());
        }
        sha.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(io_error)?;
        proceed(cb, done, total)?;
    }
    out.sync_all().map_err(io_error)?;
    drop(out);
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let expected = match name {
        "en-ru-uk.tzf" => Some(fp32::INT4_SHA),
        _ => SUPPORT.iter().find(|f| f.name == name).map(|f| f.hash),
    };
    if let Some(expected) = expected {
        if hex::encode(sha.finalize()) != expected {
            return Err(tr_format!(
                "Контрольная сумма {name} после распаковки не совпала.",
                "Checksum mismatch for {name} after extraction."
            ));
        }
    } else if !has_header(target) {
        return Err(tr(
            "В архиве отсутствует модель TinyASR.",
            "The archive does not contain a TinyASR model.",
        )
        .into());
    }
    Ok(())
}

// Отдельный параметр open позволяет тестировать установку с байтами из
// памяти. В сетевом режиме URL собирается только из констант каталога.
fn install_using(
    models: &Path,
    m: &Model,
    source: Source,
    mut progress: impl FnMut(u64, u64) -> bool,
    mut open: impl FnMut(&str) -> Result<Box<dyn Read>, String>,
) -> Result<(), String> {
    let files = plan(models, m, source)?;
    let total = files.iter().map(|f| f.size).sum();
    proceed(&mut progress, 0, total)?;
    if files.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(models).map_err(io_error)?;

    // Проверяем конфликты до первого HTTP-запроса. Не затираем вручную
    // установленные версии или файлы с неожиданным размером.
    let mut destinations: Vec<_> = files
        .iter()
        .filter_map(|file| file.filename.strip_suffix(".gz"))
        .map(|name| models.join(name))
        .collect();
    let convert = m.id == FP32 && files.iter().any(|f| f.filename == "model.safetensors");
    if m.whisper || convert {
        destinations.push(m.destination(models));
    }
    for dest in &destinations {
        if dest.try_exists().map_err(io_error)? {
            return Err(tr_format!(
                "Файл или папка «{}» уже существует. Сохраните отдельно и повторите установку.",
                "A file or folder named “{}” already exists. Save it elsewhere and try installing again.",
                dest.display()
            ));
        }
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = models.join(format!(".{}-{}-{now}.part", m.id, std::process::id()));
    fs::create_dir(&path).map_err(io_error)?;
    let stage = Stage(path);
    // Папка Whisper будет перемещена целиком. У TinyASR в bundle остаются
    // промежуточные архивы и исходный checkpoint. Stage удалит их при выходе.
    let bundle = if m.whisper {
        stage.0.join(m.id)
    } else {
        stage.0.join("bundle")
    };
    fs::create_dir(&bundle).map_err(io_error)?;
    let mut done = 0;
    for file in &files {
        proceed(&mut progress, done, total)?;
        let input = open(&m.url(source, file.filename))?;
        let path = bundle.join(file.filename);
        verified_copy(input, &path, file, done, total, &mut progress)?;
        done += file.size;
        if let Some(name) = file.filename.strip_suffix(".gz") {
            unpack(&path, &stage.0.join(name), done, total, &mut progress)?;
        }
    }
    if convert {
        proceed(&mut progress, total, total)?;
        let staged = QUICK.destination(&stage.0);
        let template = if staged.is_file() {
            staged
        } else {
            QUICK.destination(models)
        };
        fp32::convert(&bundle, &template, &m.destination(&stage.0)).map_err(|e| e.to_string())?;
    }

    // Ни одна часть не видна снаружи до завершения всех проверок. Публикуем
    // сначала общие компоненты, затем саму модель. Если последний перенос
    // не удался, следующая попытка сможет переиспользовать готовые файлы.
    proceed(&mut progress, total, total)?;
    for dest in destinations {
        let name = dest.file_name().ok_or(tr(
            "Не задано имя файла модели.",
            "No model filename specified.",
        ))?;
        let ready = stage.0.join(name);
        if dest.try_exists().map_err(io_error)? {
            return Err(tr(
                "Модель уже установлена другим процессом.",
                "Another process has already installed the model.",
            )
            .into());
        }
        fs::rename(ready, dest).map_err(io_error)?;
    }
    Ok(())
}

/// Параметр models — каталог моделей приложения. Обратный вызов получает
/// количество принятых байтов и общий размер для выбранного источника.
/// Возврат false отменяет операцию. Во время проверки и распаковки счётчик
/// может не меняться. Успешная установка подтверждается только Ok(()).
pub fn install(
    models: &Path,
    id: &str,
    source: Source,
    progress: impl FnMut(u64, u64) -> bool,
) -> Result<(), String> {
    let m = model(id).ok_or(tr("Неизвестная модель.", "Unknown model."))?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(6)
        .timeout_resolve(Some(Duration::from_secs(10)))
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(25)))
        .timeout_global(Some(Duration::from_secs(1800)))
        .build()
        .into();
    install_using(models, m, source, progress, |url| {
        let response = agent
            .get(url)
            .header("Accept-Encoding", "identity")
            .call()
            .map_err(|e| {
                tr_format!(
                    "Не удалось загрузить модель. Проверьте соединение и источник. {e}",
                    "Could not download the model. Check your connection and download source. {e}"
                )
            })?;
        if response.status().as_u16() != 200 {
            return Err(tr_format!(
                "Сервер вернул код {}.",
                "The server returned status code {}.",
                response.status()
            ));
        }
        Ok(Box::new(response.into_body().into_reader()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    // Никакой сети и весов в тестах. Все пути уникальны даже при
    // параллельном запуске. За удаление временной папки отвечает Stage.
    fn empty(name: &str) -> Stage {
        let path = std::env::temp_dir().join(format!(
            "telegaz-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Stage(path)
    }

    #[test]
    fn fresh_install_plans_all_and_only_required_files() {
        let folder = empty("plan");
        let models = &folder.0;
        assert_eq!(
            download_bytes(models, INT4, Source::HuggingFace),
            36_052_622
        );
        assert_eq!(download_bytes(models, INT4, Source::GitHub), 36_052_644);
        assert_eq!(
            download_bytes(models, FP32, Source::HuggingFace),
            301_982_407
        );
        assert!(plan(models, &FULL, Source::GitHub).is_err());
        assert_eq!(plan(models, &FULL, Source::HuggingFace).unwrap().len(), 7);
        for m in CATALOG {
            let bytes = download_bytes(models, m.id, Source::HuggingFace);
            let overhead = if m.whisper { 0 } else { 1_936_861 + 714_826 };
            assert_eq!(bytes, m.bytes + overhead);
        }
        assert!(!installed(models, INT4));
        assert!(!installed(models, FP32));
        assert_eq!(fs::read_dir(models).unwrap().count(), 0);
    }

    #[test]
    fn conflict_is_detected_before_connecting() {
        let dir = empty("conflict");
        let old = QUICK.destination(&dir.0);
        fs::write(&old, b"unfinished").unwrap();
        let error = install_using(
            &dir.0,
            &FULL,
            Source::HuggingFace,
            |_, _| true,
            |_| panic!("network"),
        );
        assert!(error.is_err());
        assert_eq!(fs::read(&old).unwrap(), b"unfinished");
    }

    #[test]
    fn cancel_or_corrupt_input_leaves_no_files() {
        let folder = empty("failure");
        let no_data =
            |_: &str| -> Result<Box<dyn Read>, String> { Ok(Box::new(Cursor::new(b"truncated"))) };
        assert!(
            install_using(&folder.0, &FULL, Source::HuggingFace, |_, _| true, no_data).is_err()
        );
        assert!(
            install_using(
                &folder.0,
                &QUICK,
                Source::HuggingFace,
                |_, _| false,
                |_| panic!("network")
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }

    #[test]
    fn small_bundle_is_verified_before_publication() {
        let folder = empty("bundle");
        const FILE: Artifact = Artifact {
            filename: "hello.txt",
            size: 6,
            checksum: Checksum::GitBlob("ce013625030ba8dba906f756967f9e9ca394464a"),
        };
        let m = Model {
            id: "fixture",
            title: ("Test", "Test"),
            languages: &[],
            bytes: 6,
            whisper: true,
            revision: "test",
            files: &[FILE],
            github: None,
        };
        let dest = m.destination(&folder.0);
        for bytes in [b"oops!!", b"hello\n"] {
            let result = install_using(
                &folder.0,
                &m,
                Source::HuggingFace,
                |_, _| !dest.exists(),
                |_| Ok(Box::new(Cursor::new(bytes))),
            );
            assert_eq!(result.is_ok(), bytes == b"hello\n");
        }
        assert_eq!(fs::read(dest.join(FILE.filename)).unwrap(), b"hello\n");
    }
}
