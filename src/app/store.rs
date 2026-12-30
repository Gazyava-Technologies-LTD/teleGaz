//! Модель не скачивается при входе на вкладку. Первый клик раскрывает
//! состав загрузки и источник. Лишь команда Confirm запускает HTTP-клиент.
use super::{widgets::*, *};
use download::Source;
use std::sync::atomic::AtomicU64;
const DOWNLOAD: &str = "M8 1V10M4 6L8 10L12 6M2 10V14H14V10";
pub(super) fn installed(id: &str) -> bool {
    let dir = crate::root().join("models");
    if gigaam::name(id).is_some() {
        gigaam::ready(&dir, id)
    } else {
        download::installed(&dir, id)
    }
}
/// Оба базовых режима проходят тот же путь, что и расширения каталога.
pub(super) fn model_id(mode: Mode) -> &'static str {
    match mode {
        Mode::Full | Mode::Both => download::FP32,
        Mode::Quick => download::INT4,
        Mode::Extra(id) => id,
    }
}
fn for_package(id: &'static str) -> Mode {
    match id {
        download::INT4 => Mode::Quick,
        download::FP32 => Mode::Full,
        _ => Mode::Extra(id),
    }
}
pub(super) fn available(mode: Mode) -> bool {
    installed(model_id(mode)) && (mode != Mode::Both || installed(download::INT4))
}
pub(super) fn first_available() -> Option<Mode> {
    [Mode::Quick, Mode::Full]
        .into_iter()
        .chain(download::CATALOG.iter().map(|m| Mode::Extra(m.id)))
        .chain(gigaam::GIGA.iter().map(|m| Mode::Extra(m.0)))
        .find(|&m| available(m))
}
/// Эти счётчики не содержат аудио. Их обновляет загрузчик, читает окно.
#[derive(Clone)]
pub(super) struct Transfer {
    id: &'static str,
    received: Arc<AtomicU64>,
    size: Arc<AtomicU64>,
}
impl Studio {
    pub(super) fn fetch(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.busy() || installed(id) {
            return;
        }
        let source = if id == download::FP32 || catalog_item(id).is_some_and(|m| m.whisper) {
            Source::HuggingFace
        } else {
            self.source
        };
        let dir = crate::root().join("models");
        let ticket = Transfer {
            id,
            received: Arc::default(),
            size: Arc::default(),
        };
        self.transfer = Some(ticket.clone());
        let want_pair = std::mem::take(&mut self.pending_pair);
        self.ticket = None;
        self.status = tr_format!("Подготовка / {}", "Preparing / {}", for_package(id).label());
        self.started = Instant::now();
        let status = Arc::new(AtomicUsize::new(0));
        self.progress = Some(status.clone());
        self.ticker(cx);
        let pending = cx.background_spawn(async move {
            let report = |bytes: u64, total: u64| {
                ticket.received.store(bytes, Ordering::Relaxed);
                ticket.size.store(total, Ordering::Relaxed);
                let value = bytes.saturating_mul(100) / total.max(1);
                status.fetch_max(value.min(100) as usize, Ordering::Relaxed) != CANCEL
            };
            if gigaam::name(id).is_some() {
                gigaam::install(&dir, id, report)
            } else {
                download::install(&dir, id, source, report)
            }
        });
        cx.spawn(async move |view, cx| {
            let outcome = pending.await;
            let _ = view.update(cx, |s, cx| {
                s.progress = None;
                s.transfer = None;
                match outcome {
                    Ok(()) if installed(id) => {
                        s.mode = if want_pair && available(Mode::Both) {
                            Mode::Both
                        } else {
                            for_package(id)
                        };
                        if !languages(s.mode).contains(&s.language) {
                            s.language = languages(s.mode)[0];
                        }
                        s.status = tr_format!("Установлено / {}", "Installed / {}", s.mode.label());
                        s.preferences();
                        s.advance(cx);
                    }
                    Ok(()) => {
                        s.status = tr(
                            "Не удалось проверить результат загрузки",
                            "Could not verify the download",
                        )
                        .into()
                    }
                    Err(err) => s.status = err,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Отдельный индикатор без выдуманного процента на этапе установки библиотек.
    pub(super) fn progress_title(&self) -> String {
        let Some(item) = &self.transfer else {
            return tr_format!("Распознавание / {}", "Transcribing / {}", self.mode.label());
        };
        let bytes = item.received.load(Ordering::Relaxed);
        let total = item.size.load(Ordering::Relaxed);
        let label = for_package(item.id).label();
        if total == 0 {
            return tr_format!("{label} / подготовка", "{label} / preparing");
        }
        if bytes >= total {
            return tr_format!("{label} / проверка", "{label} / verifying");
        }
        tr_format!(
            "{:.1} / {:.1} МБ",
            "{:.1} / {:.1} MB",
            bytes as f64 / 1e6,
            total as f64 / 1e6
        )
    }
    fn model_row(
        &self,
        mode: Mode,
        name: &str,
        detail: &str,
        mb: f64,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.colors();
        let key = model_id(mode);
        let ready = installed(key);
        let active = ready && self.mode == mode;
        // Выводим размер установки с текущего зеркала. Для готового пакета
        // оставляем справочный размер модели, даже если сеть отключена.
        let source = if mode == Mode::Full || !native(mode) {
            Source::HuggingFace
        } else {
            self.source
        };
        let mb = if !ready && gigaam::name(key).is_none() {
            download::download_bytes(&crate::root().join("models"), key, source) as f64 / 1e6
        } else {
            mb
        };
        let pending = self.ticket == Some(key) && !ready;
        let loading = self.transfer.as_ref().is_some_and(|d| d.id == key);
        let mut item = col()
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(t.line))
            .when(active, |b| b.bg(rgb(t.select)));
        let mut top = row(55.)
            .w_full()
            .px(px(12.))
            .gap(px(12.))
            .child(
                col()
                    .flex_1()
                    .gap(px(1.))
                    .child(
                        plain(name.to_string())
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(dim(detail.to_string()).truncate()),
            )
            .child(
                mono(tr_format!("{mb:.1} МБ", "{mb:.1} MB"), 13.).text_color(rgb(if ready {
                    TEXT
                } else {
                    MUTE
                })),
            );
        if loading {
            top = top.child(
                mono(tr("Загрузка…", "Downloading…"), 13.)
                    .text_color(rgb(BLUE))
                    .w(px(108.))
                    .text_center(),
            );
        } else if active {
            top = top.child(
                self.action("active", Cmd::Run, tr("Запустить", "Run"), PLAY, "", cx)
                    .w(px(108.)),
            );
        } else if !ready {
            top = top.child(
                self.button(
                    "get",
                    Cmd::Install(key),
                    tr(
                        "Показать источник и размер загрузки",
                        "Show download source and size",
                    ),
                    cx,
                )
                .w(px(108.))
                .h(px(30.))
                .border_1()
                .border_color(rgb(if pending { t.accent } else { t.tint(42) }))
                .text_color(rgb(t.accent))
                .bg(rgb(t.tint(11)))
                .child(icon(DOWNLOAD, t.accent, 14.))
                .child(tr("Скачать", "Download")),
            );
        } else {
            top = top.child(
                self.button(
                    "select",
                    Cmd::Model(mode),
                    tr("Использовать эту модель", "Use this model"),
                    cx,
                )
                .w(px(108.))
                .h(px(30.))
                .border_1()
                .border_color(rgb(t.line))
                .child(tr("Выбрать", "Select")),
            );
        }
        item = item.child(top);
        if pending {
            let more = if gigaam::name(key).is_some() {
                tr("Источник / SberDevices. Для установки нужен uv. Он добавит отдельные Python 3.12, PyTorch CPU и GigaAM из GitHub. Библиотеки требуют дополнительного места на диске.", "Source / SberDevices. Installation requires uv. It installs a separate Python 3.12 environment, PyTorch CPU and GigaAM from GitHub. These libraries require additional disk space.").to_string()
            } else {
                let host = if source == Source::GitHub {
                    "GitHub"
                } else {
                    "Hugging Face"
                };
                if mode == Mode::Full {
                    let dep = if installed(download::INT4) {
                        ""
                    } else {
                        tr(
                            " Включает INT4 как шаблон конвертации.",
                            " Includes INT4 as a conversion template.",
                        )
                    };
                    tr_format!(
                        "Hugging Face / {mb:.1} МБ. Конвертация FP32 на этом компьютере займёт до 600 МБ на диске.{dep}",
                        "Hugging Face / {mb:.1} MB. Converting FP32 on this computer requires up to 600 MB of disk space.{dep}"
                    )
                } else {
                    tr_format!(
                        "{host} / {mb:.1} МБ. Файлы сохранятся в папке models. После установки распознавание работает без сети.",
                        "{host} / {mb:.1} MB. Files will be saved in the models folder. Transcription works offline after installation."
                    )
                }
            };
            item = item.child(
                col()
                    .bg(rgb(t.panel))
                    .gap(px(8.))
                    .p(px(12.))
                    .child(div().text_size(px(12.5)).text_color(rgb(MUTE)).child(more))
                    .child(
                        row(34.)
                            .justify_end()
                            .gap(px(12.))
                            .child(
                                self.button("later", Cmd::Dismiss, "", cx)
                                    .px(px(8.))
                                    .child(tr("Не сейчас", "Not now")),
                            )
                            .child(self.action(
                                "confirm",
                                Cmd::Confirm(key),
                                tr("Начать загрузку", "Start download"),
                                DOWNLOAD,
                                "",
                                cx,
                            )),
                    ),
            );
        }
        item
    }
    pub(super) fn store_page(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let title = |label: &'static str| {
            row(32.)
                .mt(px(7.))
                .px(px(12.))
                .text_color(rgb(t.accent))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
                .border_b_1()
                .border_color(rgb(t.line))
        };
        let mut list = col()
            .flex_shrink_0()
            .px(px(14.))
            .pb(px(20.))
            .child(
                row(46.)
                    .px(px(10.))
                    .child(
                        plain(tr("Модели", "Models"))
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(space())
                    .child(dim(tr(
                        "Загрузка только по кнопке",
                        "Downloads only start on request",
                    ))),
            )
            .when_some(
                self.files
                    .iter()
                    .find(|f| matches!(f.state, TabState::Queued)),
                |d, tab| {
                    let name = tr_format!(
                        "В очереди {}  /  {}",
                        "Queued {}  /  {}",
                        self.files
                            .iter()
                            .filter(|f| matches!(f.state, TabState::Queued))
                            .count(),
                        tab.display_name()
                    );
                    d.child(
                        row(43.)
                            .gap(px(10.))
                            .px(px(10.))
                            .bg(rgb(t.select))
                            .child(plain(name).min_w_0().flex_1().truncate())
                            .when(available(self.mode), |r| {
                                r.child(self.action(
                                    "queued",
                                    Cmd::Run,
                                    tr("Распознать", "Transcribe"),
                                    PLAY,
                                    "",
                                    cx,
                                ))
                            })
                            .child(
                                self.button(
                                    "forget",
                                    Cmd::ForgetFile,
                                    tr(
                                        "Убрать ожидающие файлы из очереди",
                                        "Remove waiting files from the queue",
                                    ),
                                    cx,
                                )
                                .px(px(7.))
                                .child(tr("Убрать", "Remove")),
                            ),
                    )
                },
            )
            .child(title("Telegram / TinyASR"))
            .child(self.model_row(
                Mode::Full,
                "TinyASR FP32",
                tr(
                    "RU / EN / UK  /  Полные веса",
                    "RU / EN / UK  /  Full weights",
                ),
                253.129917,
                cx,
            ))
            .child(self.model_row(
                Mode::Quick,
                "TinyASR INT4",
                tr(
                    "RU / EN / UK  /  Быстрый режим",
                    "RU / EN / UK  /  Fast mode",
                ),
                38.257705,
                cx,
            ))
            .child(title(tr("Другие движки", "Other engines")));
        for m in download::CATALOG.iter().filter(|m| m.whisper) {
            list = list.child(self.model_row(
                Mode::Extra(m.id),
                m.title(),
                "OpenAI / Hugging Face / Candle CPU",
                m.bytes as f64 / 1e6,
                cx,
            ));
        }
        for &(id, name, bytes) in gigaam::GIGA {
            list = list.child(self.model_row(
                Mode::Extra(id),
                name,
                "RU / SberDevices / Python + PyTorch",
                bytes as f64 / 1e6,
                cx,
            ));
        }
        list = list.child(
            row(49.)
                .px(px(12.))
                .gap(px(8.))
                .border_b_1()
                .border_color(rgb(t.line))
                .child(
                    plain(tr("Языки TinyASR", "TinyASR languages"))
                        .text_color(rgb(t.accent))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(space())
                .child(dim(tr("Источник", "Source")))
                .child(div().w(px(212.)).child(self.options(
                    &[
                        (
                            "Hugging Face",
                            Cmd::Source(Source::HuggingFace),
                            self.source == Source::HuggingFace,
                        ),
                        (
                            "GitHub",
                            Cmd::Source(Source::GitHub),
                            self.source == Source::GitHub,
                        ),
                    ],
                    cx,
                ))),
        );
        for m in download::CATALOG.iter().filter(|m| !m.whisper) {
            list = list.child(self.model_row(
                Mode::Extra(m.id),
                m.title(),
                &format!("{} / Telegram", m.id.to_uppercase()),
                m.bytes as f64 / 1e6,
                cx,
            ));
        }
        col().flex_1().child(
            div()
                .id("catalog")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(list),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Mode, download, for_package, gigaam, languages, model_id};
    #[test]
    fn selecting_an_installed_pack_preserves_its_engine() {
        for mode in [Mode::Quick, Mode::Full]
            .into_iter()
            .chain(download::CATALOG.iter().map(|m| Mode::Extra(m.id)))
            .chain(gigaam::GIGA.iter().map(|m| Mode::Extra(m.0)))
        {
            assert_eq!(for_package(model_id(mode)), mode);
            assert!(!languages(mode).is_empty());
        }
    }
}
