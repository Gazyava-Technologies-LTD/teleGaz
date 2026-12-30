//! Отдельные системные окна используют тот же источник настроек, что и Studio.
//! Закрытие окна не откатывает выбор. Запись настроек выполняет только Studio.
use super::{widgets::*, *};
use crate::i18n;
use semver::Version;
use std::io::Read;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const SITE: &str = "https://gazyava-technologies-ltd.github.io/teleGaz/";
const LATEST: &str =
    "https://api.github.com/repos/Gazyava-Technologies-LTD/teleGaz/releases/latest";
const COMPANY: &str = "Gazyava Technologies LTD.";
const CHECK: &str = "M2 8L6 12L14 4";
const ARROW: &str = "M4 12L12 4M5 4H12V11";

/// Не храним готовые подписи, так как язык меняется даже во время запроса.
enum Update {
    Idle,
    Checking,
    Unavailable,
    Found {
        tag: String,
        order: std::cmp::Ordering,
    },
}

fn stable_release(data: &Value, installed: &str) -> Option<Update> {
    if data["draft"] != false || data["prerelease"] != false {
        return None;
    }
    let tag = data["tag_name"].as_str()?;
    if tag.len() > 80 {
        return None;
    }
    let remote = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    if !remote.pre.is_empty() {
        return None;
    }
    let local = Version::parse(installed).ok()?;
    // Метаданные сборки (+build) не должны выдавать новую версию. При этом
    // 1.3.0-dev опережает 1.2.0, но уступает окончательной 1.3.0.
    Some(Update::Found {
        tag: tag.to_owned(),
        order: remote.cmp_precedence(&local),
    })
}

/// Выполняется только по нажатию. Запрашиваем метаданные стабильного релиза,
/// не передаём параметры компьютера, имена записей и содержимое редактора.
fn release_info() -> Option<Update> {
    let mut response = ureq::get(LATEST)
        .header("User-Agent", concat!("teleGaz/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .config()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(12)))
        .timeout_per_read(Some(Duration::from_secs(5)))
        .build()
        .call()
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    stable_release(&serde_json::from_slice(&bytes).ok()?, VERSION)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Options {
    theme: usize,
    english: bool,
    panel: bool,
    threads: usize,
    beam: usize,
    busy: bool,
}
impl Options {
    fn read(s: &Studio) -> Self {
        Self {
            theme: s.theme,
            english: i18n::english(),
            panel: s.panel,
            threads: s.threads,
            beam: s.beam,
            busy: s.busy(),
        }
    }
}

#[derive(Clone, Copy)]
enum Change {
    Language(bool),
    Theme(usize),
    Panel(bool),
    Threads(usize),
    Beam(usize),
}

/// Два различных корневых типа позволяют найти окно через downcast. Ссылка
/// на основное окно не удерживает в памяти аудио после закрытия студии.
struct Dialog<const ABOUT: bool> {
    owner: WindowHandle<Studio>,
    focus: FocusHandle,
    options: Options,
    updates_page: bool,
    update: Update,
}

impl Studio {
    pub(super) fn open_settings(&mut self, c: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = w.window_handle().downcast::<Studio>() else {
            return;
        };
        // Перед созданием второго окна освобождаем изменяемое заимствование
        // студии. Диалог читает настройки через handle главного окна.
        cx.defer(move |cx| {
            if c == Cmd::About {
                Dialog::<true>::show(owner, false, cx);
            } else {
                Dialog::<false>::show(owner, c == Cmd::Updates, cx);
            }
        });
    }
}

impl<const ABOUT: bool> Dialog<ABOUT> {
    fn title() -> &'static str {
        if ABOUT {
            tr("О программе teleGaz", "About teleGaz")
        } else {
            tr("Настройки teleGaz", "teleGaz settings")
        }
    }

    fn show(owner: WindowHandle<Studio>, updates: bool, cx: &mut App) {
        if let Some(window) = cx.windows().iter().find_map(|h| h.downcast::<Self>()) {
            let _ = window.update(cx, |dialog, w, cx| {
                dialog.updates_page = updates;
                if updates {
                    dialog.check(cx);
                }
                w.activate_window();
                cx.notify();
            });
            return;
        }
        let bounds = Bounds::centered(
            None,
            size(px(548.), px(if ABOUT { 532. } else { 565. })),
            cx,
        );
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(480.), px(350.))),
            titlebar: Some(TitlebarOptions {
                title: Some(Self::title().into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.open_window(options, move |w, cx| {
            cx.new(|cx: &mut Context<Self>| {
                let focus = cx.focus_handle();
                focus.focus(w, cx);
                let mut dialog = Self {
                    owner,
                    focus,
                    options: Options {
                        theme: 0,
                        english: i18n::english(),
                        panel: true,
                        threads: 4,
                        beam: 4,
                        busy: false,
                    },
                    updates_page: updates,
                    update: Update::Idle,
                };
                // Открытие асинхронно. Студию могли закрыть между командой
                // и созданием системного окна.
                if let Ok(studio) = owner.entity(cx) {
                    dialog.options = Options::read(studio.read(cx));
                    set_window_icon(w, dialog.options.theme);
                    cx.observe_release_in(&studio, w, |_, _, w, _| w.remove_window())
                        .detach();
                    // На каждом тике проигрывателя проверяем лишь несколько чисел.
                    // Дорогое обновление окна нужно только при реальной смене настроек.
                    cx.observe_in(&studio, w, |dialog, entity, w, cx| {
                        let next = Options::read(entity.read(cx));
                        if next != dialog.options {
                            if next.theme != dialog.options.theme {
                                set_window_icon(w, next.theme);
                            }
                            if next.english != dialog.options.english {
                                w.set_window_title(Self::title());
                            }
                            dialog.options = next;
                            cx.notify();
                        }
                    })
                    .detach();
                    if updates {
                        dialog.check(cx);
                    }
                } else {
                    w.remove_window();
                }
                dialog
            })
        })
        .detach_and_log_err(cx);
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        if matches!(self.update, Update::Checking) {
            return;
        }
        self.update = Update::Checking;
        cx.notify();
        let pending = cx.background_spawn(async { release_info().unwrap_or(Update::Unavailable) });
        cx.spawn(async move |view, cx| {
            let result = pending.await;
            // После закрытия окна слабая ссылка просто перестанет обновляться.
            let _ = view.update(cx, |dialog, cx| {
                dialog.update = result;
                cx.notify();
            });
        })
        .detach();
    }

    fn change(&self, value: Change, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |s, w, cx| {
            match value {
                Change::Language(en) => {
                    // Никогда не меняем s.language: это язык исходной речи.
                    i18n::set_english(en);
                    s.refresh_arcade_language(cx);
                    s.status =
                        tr("Язык интерфейса — русский", "Interface language — English").into();
                }
                Change::Theme(i) => {
                    s.theme = i;
                    set_window_icon(w, i);
                }
                Change::Panel(visible) => {
                    s.panel = visible;
                    if f32::from(w.viewport_size().width) < 765. {
                        s.narrow_panel = visible;
                    }
                }
                Change::Threads(n) if !s.busy() => s.threads = n,
                Change::Beam(n) if !s.busy() => s.beam = n,
                _ => return,
            }
            s.preferences();
            cx.notify();
            if matches!(value, Change::Theme(_) | Change::Language(_)) {
                cx.refresh_windows();
            }
        });
    }

    fn choice(
        &self,
        label: &'static str,
        selected: bool,
        value: Change,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let disabled = self.options.busy && matches!(value, Change::Threads(_) | Change::Beam(_));
        let t = THEMES[self.options.theme];
        let id = match value {
            Change::Language(v) => ("locale", v as usize),
            Change::Panel(v) => ("panel", v as usize),
            Change::Theme(n) => ("theme", n),
            Change::Threads(n) => ("threads", n),
            Change::Beam(n) => ("beam", n),
        };
        row(32.)
            .id(id)
            .flex_1()
            .min_w_0()
            .justify_center()
            .gap(px(6.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(if selected { t.tint(55) } else { t.line }))
            .bg(rgb(if selected { t.tint(16) } else { t.panel }))
            .text_color(rgb(if selected { t.accent } else { TEXT }))
            .when(disabled, |d| d.opacity(0.52))
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.select)))
                    .on_click(cx.listener(move |view, _, _, cx| view.change(value, cx)))
            })
            .when_some(
                if let Change::Theme(i) = value {
                    Some(i)
                } else {
                    None
                },
                |d, i| {
                    let accent = THEMES[i].accent;
                    d.child(div().size(px(10.)).rounded(px(5.)).bg(rgb(accent)))
                },
            )
            .child(label)
    }

    fn general(&self, cx: &mut Context<Self>) -> Div {
        let o = self.options;
        let t = THEMES[o.theme];
        let mut themes = col().gap(px(6.));
        for (r, chunk) in THEMES.chunks(4).enumerate() {
            themes = themes.child(row(32.).gap(px(6.)).children(chunk.iter().enumerate().map(
                |(c, theme)| {
                    let i = r * 4 + c;
                    self.choice(theme.name, o.theme == i, Change::Theme(i), cx)
                },
            )));
        }
        let line = |name| row(38.).gap(px(6.)).child(plain(name).w(px(167.)));
        col().gap(px(8.))
            .child(line(tr("Язык интерфейса", "Interface language"))
                .child(self.choice("Русский", !o.english, Change::Language(false), cx))
                .child(self.choice("English", o.english, Change::Language(true), cx)))
            .child(note(tr("Язык аудио выбирается отдельно в боковой панели.", "Choose the audio language separately in the sidebar.")))
            .child(line(tr("Боковая панель", "Sidebar"))
                .child(self.choice(tr("Видна", "Show"), o.panel, Change::Panel(true), cx))
                .child(self.choice(tr("Скрыта", "Hide"), !o.panel, Change::Panel(false), cx)))
            .child(section(t, tr("Тема", "Theme")))
            .child(themes)
            .child(section(t, tr("Распознавание TinyASR", "TinyASR transcription")))
            .child(line(tr("Потоки CPU", "CPU threads")).children([(1,"1"),(2,"2"),(4,"4"),(6,"6")].into_iter()
                .map(|(n,label)|self.choice(label, o.threads == n, Change::Threads(n), cx))))
            .child(line(tr("Ширина поиска", "Beam width")).children([(1,"1"),(4,"4"),(8,"8")].into_iter()
                .map(|(n,label)|self.choice(label, o.beam == n, Change::Beam(n), cx))))
            .child(note(if o.busy {
                tr("Эти параметры доступны после завершения обработки.", "These controls are available once processing finishes.")
            } else {
                tr("Более широкий поиск сравнивает больше вариантов и обычно занимает больше времени.", "A wider beam compares more alternatives and usually takes longer.")
            }))
    }

    fn updates(&self, cx: &mut Context<Self>) -> Div {
        use std::cmp::Ordering::*;
        let t = THEMES[self.options.theme];
        let checking = matches!(self.update, Update::Checking);
        let (message, color) = match &self.update {
            Update::Idle => (tr("Проверка по запросу", "Manual update check"), TEXT),
            Update::Checking => (tr("Связываюсь с GitHub…", "Contacting GitHub…"), t.accent),
            Update::Unavailable => (
                tr(
                    "Не удалось проверить обновления",
                    "Could not check for updates",
                ),
                CORAL,
            ),
            Update::Found { order: Greater, .. } => {
                (tr("Доступна новая версия", "Update available"), t.accent)
            }
            Update::Found { order: Equal, .. } => (
                tr("Установлен последний релиз", "You have the latest release"),
                GREEN,
            ),
            Update::Found { order: Less, .. } => (
                tr(
                    "Эта сборка новее стабильной",
                    "This build is ahead of stable",
                ),
                GREEN,
            ),
        };
        let mut info = col()
            .gap(px(8.))
            .child(section(t, tr("Стабильный канал", "Stable channel")))
            .child(fact(tr("Установлено", "Installed"), format!("v{VERSION}")))
            .child(fact(
                tr("Последний релиз", "Latest release"),
                match &self.update {
                    Update::Found { tag, .. } => tag.clone(),
                    Update::Checking => "…".into(),
                    _ => "—".into(),
                },
            ))
            .child(
                plain(message)
                    .text_color(rgb(color))
                    .text_size(px(17.))
                    .mt(px(12.)),
            );
        if matches!(self.update, Update::Unavailable) {
            info = info.child(note(tr(
                "Проверьте соединение или повторите позже. Страницу релизов можно открыть вручную.",
                "Check your connection or try again later. You can also open the releases page manually.",
            )));
        }
        // Ссылку собираем из доверенного адреса и проверенного номера версии.
        // Поля html_url и browser_download_url из сетевого ответа не используем.
        let url = if let Update::Found { tag, .. } = &self.update {
            format!("{REPO}/releases/tag/{tag}")
        } else {
            format!("{REPO}/releases")
        };
        info.child(row(46.).gap(px(10.))
            .child(button("check", tr("Проверить", "Check now"), t, true)
                .when(checking, |b| b.opacity(0.5))
                .when(!checking, |b| b.on_click(cx.listener(|d, _, _, cx| d.check(cx)))))
            .child(link("release", tr("Релиз на GitHub", "Release on GitHub"), url, t)))
            .child(note(tr(
                "По кнопке teleGaz запрашивает у GitHub номер стабильного релиза. Скачивание и установка остаются за вами.",
                "teleGaz checks GitHub for the latest stable version on request. You choose whether to download and install it.",
            )))
    }

    fn about(&self, _cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.options.theme];
        let os = match std::env::consts::OS {
            "windows" => "Windows",
            "linux" => "Linux",
            "macos" => "macOS",
            other => other,
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => "x64",
            "aarch64" => "ARM64",
            other => other,
        };
        let owner = self.owner;
        col()
            .gap(px(8.))
            .child(
                row(84.)
                    .gap(px(16.))
                    .child(logo(t, 68.))
                    .child(
                        col()
                            .gap(px(5.))
                            .child(
                                plain("teleGaz")
                                    .text_size(px(30.))
                                    .line_height(px(36.))
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(dim(tr(
                                "Студия распознавания речи",
                                "Speech-to-text studio",
                            ))),
                    )
                    .child(space())
                    .child(mono(format!("v{VERSION}"), 14.).text_color(rgb(t.accent))),
            )
            .child(section(t, tr("О сборке", "Build information")))
            .child(fact(
                tr("Платформа", "Platform"),
                format!("{os}  /  {arch}"),
            ))
            .child(fact(
                tr("Технологии", "Built with"),
                "Rust  /  GPUI  /  TinyASR".into(),
            ))
            .child(fact(tr("Авторы", "Authors"), COMPANY.into()))
            .child(
                row(36.)
                    .gap(px(8.))
                    .child(link(
                        "license",
                        env!("CARGO_PKG_LICENSE"),
                        format!("{REPO}/blob/main/LICENSE"),
                        t,
                    ))
                    .child(link(
                        "credits",
                        tr("Лицензии", "Licenses"),
                        format!("{REPO}/blob/main/THIRD_PARTY.md"),
                        t,
                    ))
                    .child(link(
                        "authors",
                        tr("Участники", "Contributors"),
                        format!("{REPO}/graphs/contributors"),
                        t,
                    )),
            )
            .child(section(t, tr("Проект", "Project")))
            .child(
                row(36.)
                    .gap(px(8.))
                    .child(link("repo", "GitHub", REPO.into(), t))
                    .child(link("web", tr("Сайт", "Website"), SITE.into(), t))
                    .child(link(
                        "changes",
                        tr("Изменения", "Changelog"),
                        format!("{REPO}/releases"),
                        t,
                    ))
                    .child(link(
                        "issues",
                        tr("Задачи", "Issues"),
                        format!("{REPO}/issues"),
                        t,
                    )),
            )
            .child(
                row(44.)
                    .gap(px(8.))
                    .child(
                        button(
                            "check-version",
                            tr("Проверить обновления", "Check for updates"),
                            t,
                            true,
                        )
                        .on_click(move |_, _, cx| Dialog::<false>::show(owner, true, cx)),
                    )
                    .child(
                        button(
                            "copy-build",
                            tr("Копировать версию", "Copy version"),
                            t,
                            false,
                        )
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                "teleGaz v{VERSION} / {os} / {arch} / Rust + GPUI"
                            )))
                        }),
                    ),
            )
    }
}

fn section(t: Colors, label: &'static str) -> Div {
    row(32.)
        .border_b_1()
        .border_color(rgb(t.line))
        .text_color(rgb(t.accent))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}
fn note(label: &'static str) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(rgb(MUTE))
        .child(label)
}
fn fact(label: &'static str, text: String) -> Div {
    row(22.)
        .child(dim(label))
        .child(space())
        .child(mono(text, 13.))
}
fn button(id: &'static str, label: &'static str, t: Colors, primary: bool) -> Stateful<Div> {
    row(32.)
        .id(id)
        .px(px(11.))
        .gap(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(if primary { t.tint(45) } else { t.line }))
        .bg(rgb(if primary { t.tint(15) } else { t.panel }))
        .text_color(rgb(if primary { t.accent } else { TEXT }))
        .cursor_pointer()
        .hover(move |d| d.bg(rgb(t.select)))
        .child(label)
}
fn link(id: &'static str, label: &'static str, url: String, t: Colors) -> Stateful<Div> {
    button(id, label, t, false)
        .child(icon(ARROW, t.accent, 12.))
        .on_click(move |_, _, cx| cx.open_url(&url))
}

impl<const ABOUT: bool> Render for Dialog<ABOUT> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = THEMES[self.options.theme];
        let mut root = col()
            .size_full()
            .track_focus(&self.focus)
            .bg(rgb(t.bg))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI")
            .text_size(px(13.))
            .line_height(px(18.))
            .on_key_down(|ev, w, cx| {
                if ev.keystroke.key == "escape" {
                    w.remove_window();
                    cx.stop_propagation();
                }
            });
        if !ABOUT {
            root = root.child(
                row(64.)
                    .px(px(20.))
                    .gap(px(8.))
                    .bg(rgb(t.chrome))
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(logo(t, 34.))
                    .child(
                        plain(tr("Настройки", "Settings"))
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(space())
                    .children(
                        [
                            (false, "general", tr("Основные", "General")),
                            (true, "updates", tr("Обновления", "Updates")),
                        ]
                        .into_iter()
                        .map(|(updates, id, label)| {
                            button(id, label, t, self.updates_page == updates).on_click(
                                cx.listener(move |view, _, _, cx| {
                                    view.updates_page = updates;
                                    cx.notify();
                                }),
                            )
                        }),
                    ),
            );
        }
        let content = if ABOUT {
            self.about(cx)
        } else if self.updates_page {
            self.updates(cx)
        } else {
            self.general(cx)
        };
        let footer = row(48.)
            .px(px(20.))
            .gap(px(8.))
            .bg(rgb(t.chrome))
            .border_t_1()
            .border_color(rgb(t.line))
            .when(ABOUT, |d| {
                d.child(
                    plain("GAZYAVA FOREVER")
                        .text_color(rgb(t.accent))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(dim(format!(
                    "© {}",
                    ::time::OffsetDateTime::now_utc().year()
                )))
            })
            .when(!ABOUT, |d| {
                d.child(icon(CHECK, t.accent, 15.)).child(dim(tr(
                    "Изменения применяются сразу",
                    "Changes take effect immediately",
                )))
            })
            .child(space())
            .when(!ABOUT, |d| {
                let owner = self.owner;
                d.child(
                    button("about", tr("О программе", "About"), t, false)
                        .on_click(move |_, _, cx| Dialog::<true>::show(owner, false, cx)),
                )
            })
            .child(
                button("close", tr("Закрыть", "Close"), t, false)
                    .on_click(|_, w, _| w.remove_window()),
            );
        root.child(
            div()
                .id(if self.updates_page {
                    "updates-body"
                } else {
                    "dialog-body"
                })
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(20.))
                .py(px(14.))
                .child(content),
        )
        .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::{Update, stable_release};
    use serde_json::json;
    use std::cmp::Ordering::*;

    #[test]
    fn stable_version_uses_semver_precedence() {
        let data = json!({"tag_name":"v1.3.0","draft":false,"prerelease":false});
        for (installed, expected) in [
            ("1.3.0-dev", Greater),
            ("1.3.0+build.42", Equal),
            ("1.10.0", Less),
        ] {
            assert!(
                matches!(stable_release(&data, installed), Some(Update::Found { order, .. }) if order == expected)
            );
        }
        let stable = json!({"tag_name":"v1.2.0","draft":false,"prerelease":false});
        assert!(matches!(
            stable_release(&stable, "1.3.0-dev"),
            Some(Update::Found { order: Less, .. })
        ));
    }
    #[test]
    fn only_a_published_stable_tag_can_be_linked() {
        for tag in ["v2.0.0-rc.1", "v2.0.0/other", "https://example.org", ""] {
            let data = json!({"tag_name":tag,"draft":false,"prerelease":false});
            assert!(stable_release(&data, "1.2.0").is_none());
        }
        for field in ["draft", "prerelease"] {
            let mut data = json!({"tag_name":"v2.0.0","draft":false,"prerelease":false});
            data[field] = json!(true);
            assert!(stable_release(&data, "1.2.0").is_none());
        }
    }
}
