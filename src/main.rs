//! teleGaz. Сначала регистрируем действия редактора, потом открываем одно
//! окно GPUI. Модели лениво загружаются только при первом задании.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod app;
mod audio;
mod diff;
mod download;
mod editor;
mod engine;
mod gigaam;
mod player;
mod themes;
mod worker;
use gpui::{prelude::*, *};
use std::path::PathBuf;

/// Не завязываемся на текущий каталог. Путь может содержать пробелы и кириллицу.
fn root() -> PathBuf {
    let exe = std::env::current_exe().expect("Не удалось определить путь teleGaz");
    let base = exe.parent().unwrap();
    // Содержимое подписанного .app не меняем. Каталог данных лежит рядом.
    #[cfg(target_os = "macos")]
    if base.ends_with("teleGaz.app/Contents/MacOS")
        && let Some(root) = base.ancestors().nth(3)
    {
        return root.to_owned();
    }
    // Сборка из клона и портативный exe не ищут модели в посторонних
    // каталогах. Исключения — только наша структура Cargo и папка source.
    if base.join("models").is_dir() {
        return base.to_path_buf();
    }
    if let Some(target) = base.parent()
        && target.ends_with("target")
        && let Some(src) = target.parent()
        && src.join("src/main.rs").is_file()
        && src.join("Cargo.toml").is_file()
    {
        if src.ends_with("source")
            && let Some(root) = src.parent()
            && root.join("models").is_dir()
        {
            return root.to_owned();
        }
        return src.to_owned();
    }
    base.to_path_buf()
}
fn main() {
    let start = std::env::args_os().nth(1);
    gpui_platform::application().run(move |cx| {
        editor::install(cx);
        let bounds = Bounds::centered(None, size(px(940.), px(628.)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(590.), px(440.))),
            titlebar: Some(TitlebarOptions {
                title: Some("teleGaz".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        cx.open_window(opts, move |w, cx| {
            cx.new(|cx| app::Studio::new(start, w, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
