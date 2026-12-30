//! Перенос оригинальных весов TinyASR en-ru-uk в контейнер TZF3.
//!
//! Запуск из PowerShell после сборки
//!
//! `.\convert.exe .\checkpoint .\models\en-ru-uk.tzf .\models\en-ru-uk.fp32.tzf`
//!
//! В каталоге checkpoint нужны четыре файла из checkpoints/float32/en-ru-uk
//! репозитория TelegramMessenger/TinyASR на Hugging Face.
//! * model.safetensors содержит исходные веса FP32 для распознавания речи.
//! * eou_head.dequantized.safetensors содержит восстановленные веса детектора
//!   конца реплики. Автор опубликовал эту часть уже после деквантования.
//! * config.json и tokens.json задают параметры сети и словарь.
//!
//! Подробнее о проверке и порядке тензоров в модуле fp32.
//! Выходной файл создаётся с новым именем. Укажите свободный путь.

#[path = "../fp32.rs"]
mod fp32;
#[path = "../i18n.rs"]
#[allow(dead_code)]
mod i18n;
use std::{env, path::Path, process::ExitCode};

const USAGE: &str = "convert.exe DIR_CHECKPOINT INPUT_INT4_TZF NEW_FILE_TZF\n\
    Укажите каталог с model.safetensors, eou_head.dequantized.safetensors, config.json и tokens.json,\n\
    распакованный en-ru-uk.tzf и свободное имя выходного файла FP32.";

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let [dir, input, output] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let output = Path::new(output);
    fp32::convert(Path::new(dir), Path::new(input), output)?;
    println!("Готово. {}", output.display());
    println!(
        "{} байт, 805 тензоров FP32, 3104 токена. Все блоки проверены.",
        output.metadata()?.len()
    );
    println!("SHA-256 {}", fp32::FP32_SHA);
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
