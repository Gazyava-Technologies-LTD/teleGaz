//! Перенос оригинальных весов TinyASR en-ru-uk в контейнер TZF3.
//!
//! Шаблон — распакованный en-ru-uk.tzf из того же выпуска.
//! Из него берём схему, порядок тензоров и словарь. Все байты весов в выходном
//! файле приходят из двух файлов safetensors. Код пропускает четыре проекции,
//! используемые только при обучении. Формат TZF3 допускает блоки FP32 (тип 0)
//! с выравниванием по четыре байта. Пересчёт значений не требуется.
//!
//! Проверка рассчитана на выпуск 0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239.
//! Контрольные суммы исключают случайное смешивание разных версий весов.
//! Конвертер проверяет результат чтением с диска и сравнением каждого блока.
//! Он создаёт только новый файл. При сбое диска неполный файл может остаться
//! на месте. Для следующего запуска выберите другое имя.

use crate::i18n::{tr, tr_format};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) const ASR_SHA: &str = "e5c47d158af0c31fe0dde7471876b967f6b0cadb99964caa9e2e3108dc72f461";
pub(super) const EOU_SHA: &str = "63e143395b2692060ae0193fad9b903b567f83cde8f8a884d0014d7bf0b4a2ea";
pub(super) const INT4_SHA: &str =
    "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69";
pub(super) const FP32_SHA: &str =
    "c69163f38f00cfe739cbe618854075d58cac326af9710abf48d9a8558e95e835";
fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| {
        tr_format!(
            "Не удалось прочитать «{}». {e}",
            "Could not read “{}”. {e}",
            path.display()
        )
        .into()
    })
}

fn checked(path: &Path, expected: &str) -> Result<Vec<u8>> {
    let data = read(path)?;
    if hex::encode(Sha256::digest(&data)) != expected {
        return Err(tr_format!(
            "Контрольная сумма SHA-256 не совпала для «{}».",
            "SHA-256 checksum mismatch for “{}”.",
            path.display()
        )
        .into());
    }
    Ok(data)
}

/// В обоих форматах размеры записаны младшим байтом вперёд. Все срезы
/// указывают на исходный буфер и остаются действительными до конца сверки.
struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(tr("Слишком большой блок.", "Block too large."))?;
        let part = self
            .data
            .get(self.pos..end)
            .ok_or(tr("Файл оборван.", "Unexpected end of file."))?;
        self.pos = end;
        Ok(part)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?))
    }
    fn string(&mut self) -> Result<&'a str> {
        let n = u16::from_le_bytes(self.take(2)?.try_into()?);
        Ok(std::str::from_utf8(self.take(n as usize)?)?)
    }
    fn align(&mut self) -> Result<()> {
        self.take(padding(self.pos))?;
        Ok(())
    }
}

fn padding(offset: usize) -> usize {
    (4 - offset % 4) % 4
}

struct Tensor<'a> {
    shape: Vec<u32>,
    bytes: &'a [u8],
}

/// В safetensors смещения отсчитываются от конца заголовка JSON.
/// Для каждого ключа проверяем источник, тип, форму и границы блока данных.
fn parse_weights<'a>(
    data: &'a [u8],
    head: bool,
    all: &mut BTreeMap<String, Tensor<'a>>,
) -> Result<()> {
    let mut r = Cursor { data, pos: 0 };
    let size = usize::try_from(u64::from_le_bytes(r.take(8)?.try_into()?))?;
    let mut info: Map<String, Value> = serde_json::from_slice(r.take(size)?)?;
    let payload = &data[r.pos..];
    let metadata = info.remove("__metadata__").ok_or(tr(
        "Отсутствуют метаданные весов.",
        "Missing model weight metadata.",
    ))?;
    let expected = if head { "dequantized" } else { "original" };
    if metadata["weight_origin"] != expected {
        return Err(tr(
            "Неожиданное происхождение весов.",
            "Unexpected model weight source.",
        )
        .into());
    }
    for (name, spec) in info {
        let [start, end]: [usize; 2] = serde_json::from_value(spec["data_offsets"].clone())?;
        let shape: Vec<u32> = serde_json::from_value(spec["shape"].clone())?;
        let bytes = payload.get(start..end).ok_or(tr(
            "Тензор за границами данных.",
            "Tensor extends beyond the available data.",
        ))?;
        if spec["dtype"] != "F32"
            || name.starts_with("eou_head.") != head
            || shape
                .iter()
                .try_fold(4usize, |s, &d| s.checked_mul(d as usize))
                != Some(bytes.len())
        {
            return Err(tr_format!(
                "Проверьте тип и размеры тензора «{name}».",
                "Check the type and dimensions of tensor “{name}”."
            )
            .into());
        }
        if all.insert(name, Tensor { shape, bytes }).is_some() {
            return Err(tr("Повторное имя тензора.", "Duplicate tensor name.").into());
        }
    }
    Ok(())
}

/// Шаблон содержит также INT8 и FP32. Пропускаем все исходные значения
/// вместе с масштабами квантования, сохраняя порядок и заголовки блоков.
fn skip_values(r: &mut Cursor<'_>, kind: u8, shape: &[u32], bytes: usize) -> Result<()> {
    match kind {
        0 => {
            r.align()?;
            r.take(bytes)?;
        }
        1 => {
            let bits = r.byte()? as usize;
            let group = r.u32()? as usize;
            let scale = r.byte()?;
            if group == 0 || !matches!(bits, 4 | 8) || scale > 1 {
                return Err(tr(
                    "Неизвестный формат квантования.",
                    "Unknown quantization format.",
                )
                .into());
            }
            let rows = *shape
                .first()
                .ok_or(tr("Нет строк в матрице.", "The matrix has no rows."))?
                as usize;
            let columns = shape[1..].iter().map(|&d| d as usize).product::<usize>();
            let groups = rows * columns.div_ceil(group);
            r.align()?;
            r.take((groups * group * bits).div_ceil(8))?;
            r.align()?;
            r.take(groups * if scale == 1 { 2 } else { 4 })?;
        }
        _ => return Err(tr("Неизвестный тип блока TZF3.", "Unknown TZF3 block type.").into()),
    }
    Ok(())
}

/// Формируем список срезов вместо ещё одной копии всей модели в памяти.
/// Входы защищены проверкой SHA-256 до разбора. Меняются только тип,
/// выравнивание и тело блока. Новый тип 0 означает FP32 даже у скаляров.
fn layout<'a>(
    template: &'a [u8],
    config: &Value,
    tokens: &[String],
    mut weights: BTreeMap<String, Tensor<'a>>,
) -> Result<Vec<&'a [u8]>> {
    let mut r = Cursor {
        data: template,
        pos: 0,
    };
    if r.take(4)? != b"TZF3" || config["format"] != "TZF3" {
        return Err(tr("Ожидался формат TZF3.", "Expected TZF3 format.").into());
    }
    let mut numeric = Map::new();
    for _ in 0..r.u32()? {
        numeric.insert(r.string()?.to_owned(), Value::from(r.u32()? as i32));
    }
    let mut text = Map::new();
    for _ in 0..r.u32()? {
        text.insert(r.string()?.to_owned(), Value::from(r.string()?));
    }
    if config["runtime_config"] != Value::Object(numeric)
        || config["text_config"] != Value::Object(text)
    {
        return Err(tr(
            "Конфигурация сети отличается от шаблона.",
            "The network configuration differs from the template.",
        )
        .into());
    }
    if r.u32()? != 805 {
        return Err(tr("Ожидалось 805 тензоров.", "Expected 805 tensors.").into());
    }
    let mut pieces = vec![&template[..r.pos]];
    let mut pos = r.pos;
    for _ in 0..805 {
        let start = r.pos;
        let name = r.string()?;
        let marker = r.pos;
        let kind = r.byte()?;
        let shape = (0..r.byte()?)
            .map(|_| r.u32())
            .collect::<Result<Vec<_>>>()?;
        let tensor = weights.remove(name).ok_or_else(|| {
            tr_format!(
                "Нет исходных весов для «{name}».",
                "No source weights for “{name}”."
            )
        })?;
        if tensor.shape != shape {
            return Err(tr_format!(
                "Форма тензора «{name}» отличается от шаблона.",
                "The shape of tensor “{name}” differs from the template."
            )
            .into());
        }
        pieces.push(&template[start..marker]);
        pieces.push(&[0]);
        pieces.push(&template[marker + 1..r.pos]);
        pos += r.pos - start;
        let pad = padding(pos);
        pieces.push(&[0; 3][..pad]);
        pieces.push(tensor.bytes);
        pos += pad + tensor.bytes.len();
        skip_values(&mut r, kind, &shape, tensor.bytes.len())?;
    }
    let unused: Vec<_> = weights.keys().map(String::as_str).collect();
    if unused
        != [
            "simple_am_proj.bias",
            "simple_am_proj.weight",
            "simple_lm_proj.bias",
            "simple_lm_proj.weight",
        ]
    {
        return Err(tr(
            "Не совпал список вспомогательных проекций обучения.",
            "The list of auxiliary training projections does not match.",
        )
        .into());
    }
    let footer = r.pos;
    if r.u32()? != 3104 || tokens.len() != 3104 {
        return Err(tr("Неверный размер словаря.", "Invalid vocabulary size.").into());
    }
    for token in tokens {
        if r.string()? != token {
            return Err(tr(
                "Словарь отличается от tokens.json.",
                "The vocabulary differs from tokens.json.",
            )
            .into());
        }
    }
    if r.pos != template.len() {
        return Err(tr(
            "Лишние байты в конце TZF3.",
            "Unexpected trailing bytes in the TZF3 file.",
        )
        .into());
    }
    pieces.push(&template[footer..]);
    Ok(pieces)
}

/// Создание через create_new исключает перезапись даже при одновременных
/// запусках. После сброса буфера перечитываем те же блоки и проверяем файл.
fn save_new(path: &Path, pieces: &[&[u8]]) -> Result<()> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| {
            tr_format!(
                "Не удалось создать «{}». Укажите свободное имя. {e}",
                "Could not create “{}”. Choose an unused filename. {e}",
                path.display()
            )
        })?;
    {
        let mut writer = std::io::BufWriter::new(&mut file);
        for block in pieces {
            writer.write_all(block)?;
        }
        writer.flush()?;
    }
    file.sync_all()?;
    file.rewind()?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut reader = std::io::BufReader::new(&file);
    for block in pieces {
        for part in block.chunks(buffer.len()) {
            let actual = &mut buffer[..part.len()];
            reader.read_exact(actual)?;
            if actual != part {
                return Err(tr(
                    "Байты на диске не совпали с источником.",
                    "The bytes on disk differ from the source.",
                )
                .into());
            }
            hash.update(actual);
        }
    }
    let sha = hex::encode(hash.finalize());
    if reader.read(&mut buffer[..1])? != 0 || sha != FP32_SHA {
        return Err(tr(
            "Ошибка итоговой проверки модели FP32.",
            "Final FP32 model verification failed.",
        )
        .into());
    }
    Ok(())
}

pub(super) const CONFIG_SHA: &str =
    "cef99850fb16254d358eeab9153c60947e45a57544afb219e67d8637278f5a99";
pub(super) const TOKENS_SHA: &str =
    "008f37348ae8075df2ba0ad6a0772d5a924dfe54da2c23948d9e34cc4032093d";

/// Общая точка входа для консольного конвертера и для окна загрузки.
/// Все источники проверяем ещё раз и при ручном запуске без сети.
pub(super) fn convert(dir: &Path, input: &Path, output: &Path) -> Result<()> {
    if output.try_exists()? {
        return Err(tr_format!(
            "Файл «{}» уже существует. Выберите новое имя.",
            "“{}” already exists. Choose a new filename.",
            output.display()
        )
        .into());
    }
    let config = serde_json::from_slice(&checked(&dir.join("config.json"), CONFIG_SHA)?)?;
    let tokens: Vec<String> =
        serde_json::from_slice(&checked(&dir.join("tokens.json"), TOKENS_SHA)?)?;
    let template = checked(input, INT4_SHA)?;
    let main = checked(&dir.join("model.safetensors"), ASR_SHA)?;
    let head = checked(&dir.join("eou_head.dequantized.safetensors"), EOU_SHA)?;
    let mut weights = BTreeMap::new();
    parse_weights(&main, false, &mut weights)?;
    parse_weights(&head, true, &mut weights)?;
    let pieces = layout(&template, &config, &tokens, weights)?;
    save_new(output, &pieces)
}
