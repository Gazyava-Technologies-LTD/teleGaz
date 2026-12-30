//! Язык интерфейса не зависит от языка распознаваемой речи.
//! Русский остаётся значением по умолчанию для старых настроек.
use std::sync::atomic::{AtomicBool, Ordering};

// Окно GPUI меняет язык, а фоновые потоки читают его при создании сообщения.
// Других данных вместе с флагом не передаём, поэтому достаточно Relaxed.
static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(value: bool) {
    ENGLISH.store(value, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Выбираем подпись при отрисовке без копирования и поиска по тексту.
/// В этот механизм не попадают имена файлов и текст, введённый пользователем.
pub fn tr<'a>(ru: &'a str, en: &'a str) -> &'a str {
    if english() { en } else { ru }
}

/// Оба шаблона проверяются при компиляции, форматируется только выбранный.
/// Поддерживает те же аргументы, что и format!, включая захват по имени.
macro_rules! tr_format {
    ($ru:literal, $en:literal $(, $($args:tt)*)?) => {
        if $crate::i18n::english() {
            format!($en $(, $($args)*)?)
        } else {
            format!($ru $(, $($args)*)?)
        }
    };
}
pub(crate) use tr_format;
