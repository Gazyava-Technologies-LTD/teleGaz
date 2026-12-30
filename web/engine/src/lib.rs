//! Один экземпляр WebAssembly живёт в одном Worker. У него нет доступа
//! к файловой системе, сети и микрофону. Из JS поступают распакованные
//! модели и звук 16 кГц, а обратно возвращается текст UTF-8.
use std::cell::RefCell;
use tinyasr::{DEFAULT_BEAM, Files, Models, SAMPLE_RATE, Transcription, Word};

// Делаем только два синхронных вызова в Worker. Он заполняет выделенную
// Rust память, не хранит указатели и не вызывает методы движка рекурсивно.
#[link(wasm_import_module = "input")]
unsafe extern "C" {
    fn copy(slot: u32, offset: usize, ptr: *mut u8, count: usize);
    fn progress(fraction: f32);
}

thread_local! {
    // Веса сохраняются между записями. Transcription создаётся заново для
    // каждого вызова run: состояние детектора речи не переходит к соседу.
    static MODEL: RefCell<Option<Models>> = const { RefCell::new(None) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Слот 0 — TinyASR, 1 — Silero VAD, 2 — разметка абзацев TinyPar.
fn input_bytes(slot: u32, len: usize) -> Result<Vec<u8>, String> {
    if len == 0 {
        return Err("Пустой файл модели".into());
    }
    let mut bytes = vec![0; len];
    // SAFETY: JS копирует ровно len байт в действующий буфер нужной длины.
    unsafe { copy(slot, 0, bytes.as_mut_ptr(), len) };
    Ok(bytes)
}

fn load_models(asr: usize, vad: usize, para: usize) -> Result<Models, String> {
    let mut model = {
        let asr = input_bytes(0, asr)?;
        let vad = input_bytes(1, vad)?;
        Models::load(Files {
            asr: &asr,
            vad: &vad,
        })?
    }; // Освобождаем исходные файлы после упаковки тензоров.
    model.set_para(Some(&input_bytes(2, para)?))?;
    Ok(model)
}

/// То же склеивание слов, что в настольном src/engine.rs.
/// Типографские знаки и начала абзацев не получают лишнего пробела.
fn append(text: &mut String, words: Vec<Word>) {
    for word in words {
        if !text.is_empty() && !word.join && !text.ends_with('\n') {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

fn recognize(model: &Models, lang: u32, len: usize) -> Result<String, String> {
    let language = match lang {
        0 => "ru",
        1 => "en",
        2 => "uk",
        _ => return Err("Выберите язык записи".into()),
    };
    if len == 0 {
        return Err("В записи нет звука".into());
    }
    let mut transcriber = Transcription::new(model, language, DEFAULT_BEAM)?;
    let mut text = String::new();
    // Держим в WASM только очередные две секунды исходного PCM. Внутреннее
    // скользящее окно TinyASR самостоятельно сохраняет контекст предыдущей речи.
    const CHUNK: usize = 2 * SAMPLE_RATE as usize;
    let mut pcm = vec![0.0f32; CHUNK.min(len)];
    for offset in (0..len).step_by(CHUNK) {
        let count = pcm.len().min(len - offset);
        let part = &mut pcm[..count];
        // SAFETY: в слоте 3 offset и count измеряются в отсчётах f32.
        // Буфер выровнен под f32. JS пишет в него не более count отсчётов.
        unsafe { copy(3, offset, part.as_mut_ptr().cast(), count) };
        for sample in part.iter_mut() {
            if !sample.is_finite() {
                return Err("Некорректный отсчёт в аудио".into());
            }
            *sample = sample.clamp(-1.0, 1.0);
        }
        transcriber.push(part);
        for words in transcriber.by_ref() {
            append(&mut text, words);
        }
        // Прогресс чтения отделён от последней фазы декодирования. 100 %
        // отправляет Worker только после успешного finish().
        // SAFETY: обработчик только отправляет число в основной поток.
        unsafe { progress(0.95 * (offset + count) as f32 / len as f32) };
    }
    transcriber.finish();
    for words in transcriber {
        append(&mut text, words);
    }
    Ok(text)
}

// ABI без внешнего генератора JS. 1 означает успех, 0 — текст ошибки.
// Прочитать output нужно до следующего вызова load или run.
fn respond(result: Result<String, String>) -> u32 {
    let success = result.is_ok();
    OUTPUT.with(|slot| *slot.borrow_mut() = result.unwrap_or_else(|message| message));
    u32::from(success)
}

#[unsafe(no_mangle)]
pub extern "C" fn load(asr: usize, vad: usize, para: usize) -> u32 {
    MODEL.with(|slot| {
        // При повторной загрузке не держим два набора весов одновременно.
        *slot.borrow_mut() = None;
        respond(load_models(asr, vad, para).map(|models| {
            *slot.borrow_mut() = Some(models);
            String::new()
        }))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn run(language: u32, samples: usize) -> u32 {
    respond(MODEL.with(|slot| match slot.borrow().as_ref() {
        Some(models) => recognize(models, language, samples),
        None => Err("Сначала загрузите модель".into()),
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn output_ptr() -> *const u8 {
    OUTPUT.with(|slot| slot.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn output_len() -> usize {
    OUTPUT.with(|slot| slot.borrow().len())
}
