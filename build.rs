//! Значки приложения и окна получаются из одного исходника assets/teleGaz.svg.
//! Скрипт не загружает файлы из сети и не пишет в каталог исходников.
//! Cargo создаёт отдельный OUT_DIR для каждого профиля и набора возможностей.

#[path = "src/themes.rs"]
mod themes;

use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};

/// Размеры для Проводника, панели задач и разных значений масштаба Windows.
/// Порядок фиксирован, поэтому каталог и смещения в ICO воспроизводимы.
const SIZES: [u32; 10] = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];

/// Каждый вариант рисуем непосредственно из вектора в целевом размере.
/// Пиксели изначально прозрачны, закруглённые углы сохраняют альфа-канал.
/// Встроенный кодировщик tiny-skia перед сохранением убирает умножение на
/// альфа-канал, которое используется внутри при смешивании цветов.
fn rasterize(tree: &usvg::Tree, side: u32) -> Vec<u8> {
    let mut image =
        tiny_skia::Pixmap::new(side, side).expect("Не удалось создать холст значка teleGaz");
    let scale = tiny_skia::Transform::from_scale(
        side as f32 / tree.size().width(),
        side as f32 / tree.size().height(),
    );
    resvg::render(tree, scale, &mut image.as_mut());
    image
        .encode_png()
        .expect("Не удалось закодировать значок PNG")
}

/// Windows поддерживает PNG внутри ICO. Заголовок занимает 6 байт, за ним
/// следует по 16 байт на каждый вариант, далее идут сами изображения.
/// Целые числа записываются младшим байтом вперёд независимо от архитектуры
/// компьютера, на котором выполняется сборка.
fn icon_file(frames: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut ico = Vec::new();
    ico.extend(0u16.to_le_bytes()); // зарезервировано
    ico.extend(1u16.to_le_bytes()); // тип 1 обозначает значок приложения
    ico.extend((frames.len() as u16).to_le_bytes());

    let mut offset = 6 + 16 * frames.len() as u32;
    for (side, png) in frames {
        // Поле размера однобайтовое. Специальное значение 0 означает 256.
        let dim = match *side {
            1..=255 => *side as u8,
            256 => 0,
            _ => panic!("Недопустимый размер значка {side}"),
        };
        let len = u32::try_from(png.len()).expect("Слишком большой значок PNG");
        ico.extend([dim, dim, 0, 0]); // ширина, высота, без палитры, резерв
        ico.extend(1u16.to_le_bytes()); // одна цветовая плоскость
        ico.extend(32u16.to_le_bytes()); // четыре канала по восемь бит
        ico.extend(len.to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += len;
    }
    for (_, png) in frames {
        ico.extend_from_slice(png);
    }
    ico
}

fn main() {
    println!("cargo:rerun-if-changed=assets/teleGaz.svg");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/themes.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Сборку нужно запускать через Cargo"));
    let svg = include_bytes!("assets/teleGaz.svg");
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default())
        .expect("Не удалось прочитать векторный значок assets/teleGaz.svg");
    let frames = SIZES.map(|side| (side, rasterize(&tree, side)));

    // Базовые файлы для отдельной поставки. Для работающего окна
    // ниже создаются свои ресурсы в цветах каждой темы.
    let (_, png) = frames
        .iter()
        .find(|(size, _)| *size == 256)
        .expect("В наборе значков отсутствует размер 256");
    fs::write(out.join("teleGaz.png"), png).expect("Не удалось записать teleGaz.png");
    fs::write(out.join("teleGaz.ico"), icon_file(&frames))
        .expect("Не удалось записать teleGaz.ico");

    // Исходник для Retina нужен только упаковщику .app. Рисуем его из
    // SVG сразу в максимальном размере, чтобы не растягивать PNG 256×256.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        fs::write(out.join("retina.png"), rasterize(&tree, 1024))
            .expect("Не удалось создать значок macOS");
    }

    // Отдельная консольная сборка не должна зависеть от компилятора ресурсов.
    // Проверяем целевую ОС, поскольку сам build.rs запускается на машине сборки.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && env::var_os("CARGO_FEATURE_DESKTOP").is_some()
    {
        let rc = out.join("teleGaz.rc");
        // Каталог передаём компилятору отдельным аргументом. В самой строке
        // ресурса нет абсолютного пути, пробелов или зависимости от кодировки.
        let mut resources = String::from("1 ICON \"teleGaz.ico\"\r\n");
        for (i, theme) in themes::THEMES.iter().enumerate() {
            let tree =
                usvg::Tree::from_str(&theme.svg(), &usvg::Options::default()).expect("SVG темы");
            let frames = SIZES.map(|side| (side, rasterize(&tree, side)));
            let filename = format!("theme{i}.ico");
            fs::write(out.join(&filename), icon_file(&frames)).expect("Значок темы");
            resources.push_str(&format!("{} ICON \"{filename}\"\r\n", 101 + i));
        }
        fs::write(&rc, resources).expect("Не удалось записать teleGaz.rc");
        embed_resource::compile_for(&rc, ["teleGaz"], embed_resource::ParamsIncludeDirs([&out]))
            .manifest_required()
            .expect("Не удалось встроить значок в teleGaz.exe. Проверьте установку Windows SDK");
    }
}
