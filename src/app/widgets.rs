//! Маленькие детали интерфейса. Цвета и размеры взяты из открытого
//! GazChess, docs/rust-gpui/tokens.json и style-guide.md (AGPL-3.0).
//! Как и в исходном виджете, разделяем инструменты тонкой границей в 1 px.
use super::*;
pub(super) const TEXT: u32 = 0xe1e6ef;
pub(super) const GREEN: u32 = 0x93c29e;
pub(super) const BLUE: u32 = 0x91c3ff;
pub(super) const CORAL: u32 = 0xff9978;
pub(super) const MUTE: u32 = 0xaab4c4;
pub(super) fn row(h: f32) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .h(px(h))
        .flex_shrink_0()
}
pub(super) fn col() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}
pub(super) fn space() -> Div {
    div().flex_1()
}
pub(super) fn plain(s: impl Into<SharedString>) -> Div {
    div().whitespace_nowrap().child(s.into())
}
pub(super) fn mono(s: impl Into<SharedString>, n: f32) -> Div {
    plain(s)
        .font_family("Consolas")
        .text_size(px(n))
        .line_height(px(n + 4.))
}
pub(super) fn dim(s: impl Into<SharedString>) -> Div {
    plain(s).text_color(rgb(MUTE)).text_size(px(12.))
}
pub(super) fn stamp(seconds: f32) -> String {
    let t = seconds.max(0.) as u32;
    format!("{:02}:{:02}", t / 60, t % 60)
}
pub(super) fn logo(t: Colors, n: f32) -> impl IntoElement {
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        t.svg().into_bytes(),
    )))
    .size(px(n))
    .flex_shrink_0()
}

/// В Проводнике EXE всегда имеет базовый значок. У самого окна есть ещё два
/// размера — для заголовка и переключателя задач. Они меняются вместе с темой.
#[cfg(windows)]
pub(super) fn set_window_icon(w: &Window, index: usize) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};
    let Ok(handle) = HasWindowHandle::window_handle(w) else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    if index >= THEMES.len() {
        return;
    }
    // SAFETY: HWND принадлежит текущему окну GPUI, вызов идёт в потоке UI.
    // 101+i — целочисленный ID ресурса из build.rs, аналог MAKEINTRESOURCEW.
    // LR_SHARED оставляет владение значками у системы до выгрузки модуля.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module.is_null() {
            return;
        }
        for (kind, side) in [(ICON_SMALL, 24), (ICON_BIG, 64)] {
            let icon = LoadImageW(
                module,
                (101 + index) as *const u16,
                IMAGE_ICON,
                side,
                side,
                LR_SHARED,
            );
            if !icon.is_null() {
                SendMessageW(
                    win.hwnd.get() as _,
                    WM_SETICON,
                    kind as usize,
                    icon as isize,
                );
            }
        }
    }
}
#[cfg(not(windows))]
pub(super) fn set_window_icon(_: &Window, _: usize) {}
/// Обводка задаётся в SVG, а не символом шрифта. Линии одинаковы на всех языках.
pub(super) fn icon(d: &str, c: u32, n: f32) -> impl IntoElement {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 16 16"><path d="{d}" fill="none" stroke="#{c:06x}" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
    );
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        svg.into_bytes(),
    )))
    .size(px(n))
    .flex_shrink_0()
}
pub(super) const OPEN: &str = "M1 4V2H6L8 4H14V6M1 4V13.5H13L15 6H3L1 13";
pub(super) const MIC: &str =
    "M5.5 4A2.5 2.5 0 0 1 10.5 4V8A2.5 2.5 0 0 1 5.5 8ZM3 8A5 5 0 0 0 13 8M8 13V15M6 15H10";
pub(super) const PLAY: &str = "M4 2L13 8L4 14Z";
pub(super) const STOP: &str = "M3 3H13V13H3Z";
pub(super) const COPY: &str = "M6 5H14V14H6ZM10 3V2H2V11H4";
pub(super) const SAVE: &str = "M2 2H11L14 5V14H2ZM5 2V6H10V2M5 14V9H11V14";
pub(super) const GRAPH: &str = "M2 14V9M6 14V6M10 14V10M14 14V2";
pub(super) const THEME: &str =
    "M8 1.5A6.5 6.5 0 1 0 8 14.5A6.5 6.5 0 1 0 8 1.5ZM8 2V14M10 3V13M12 5V11";
pub(super) const HISTORY: &str = "M1 3V7H5M1.5 7A6.5 6.5 0 1 1 3 12M8 4V8L11 10";
pub(super) const PANEL: &str = "M1 2.5H15V13.5H1ZM10 2.5V13.5";
pub(super) const LINES: &str = "M2 3H14M2 6.5H14M2 10H14M2 13.5H9";
pub(super) const WAVE: &str = "M1 7V9M4.5 4V12M8 1V15M11.5 5V11M15 7V9";
pub(super) const VS: &str = "M1 3H6V13H1ZM10 3H15V13H10Z";
struct Hint(SharedString);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .text_size(px(12.))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI")
            .bg(rgb(0x232830))
            .border_1()
            .border_color(rgb(0x465062))
            .rounded(px(3.))
            .px(px(9.))
            .py(px(4.))
            .child(self.0.clone())
    }
}
impl Studio {
    /// Базовая кнопка создаёт уникальный ID по команде и месту вывода.
    /// Единый обработчик оставляет горячие клавиши и клики равноправными.
    pub(super) fn button(
        &self,
        id: &str,
        c: Cmd,
        hint: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.colors();
        let enabled = (!self.busy()
            || matches!(
                c,
                Cmd::Cancel
                    | Cmd::Close
                    | Cmd::Min
                    | Cmd::Max
                    | Cmd::Themes
                    | Cmd::ApplyTheme(_)
                    | Cmd::Panel
                    | Cmd::Palette
            )
            || (c == Cmd::Mic && self.recorder.is_some()))
            && (!matches!(c, Cmd::Play | Cmd::Srt | Cmd::Save | Cmd::Copy) || self.rec().is_some());
        div()
            .id(SharedString::from(format!("{id}-{c:?}")))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .gap(px(7.))
            .h(px(28.))
            .rounded(px(3.))
            .whitespace_nowrap()
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |e| e.bg(rgb(t.select)))
                    .on_click(cx.listener(move |s, _, w, cx| s.handle(c, w, cx)))
            })
            .when(!enabled, |d| d.opacity(0.38))
            .when(!hint.is_empty(), |d| {
                d.tooltip(move |_, cx| cx.new(|_| Hint(hint.into())).into())
            })
    }
    pub(super) fn tool(
        &self,
        c: Cmd,
        path: &str,
        hint: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.button("tool", c, hint, cx)
            .w(px(30.))
            .child(icon(path, MUTE, 15.))
    }
    pub(super) fn action(
        &self,
        id: &str,
        c: Cmd,
        title: &'static str,
        symbol: &str,
        key: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let stop = c == Cmd::Cancel || (c == Cmd::Mic && self.recorder.is_some());
        let t = self.colors();
        let (bg, line, text, hover) = if stop {
            (0x312324, 0x70473e, 0xf0d3cd, 0x402c2c)
        } else {
            (t.tint(12), t.tint(44), t.accent, t.tint(22))
        };
        self.button(id, c, "", cx)
            .h(px(33.))
            .px(px(10.))
            .border_1()
            .border_color(rgb(line))
            .bg(rgb(bg))
            .text_color(rgb(text))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .hover(move |d| d.bg(rgb(hover)))
            .child(icon(symbol, text, 15.))
            .child(title)
            .when(!key.is_empty(), |d| {
                d.child(
                    mono(key, 11.)
                        .px(px(4.))
                        .py(px(1.))
                        .bg(rgb(if stop { 0x442b2a } else { t.tint(18) }))
                        .border_1()
                        .border_color(rgb(line))
                        .rounded(px(2.)),
                )
            })
    }
    pub(super) fn options(&self, choices: &[(&str, Cmd, bool)], cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        row(30.)
            .w_full()
            .bg(rgb(t.bg))
            .rounded(px(3.))
            .p(px(2.))
            .children(choices.iter().map(|(label, c, active)| {
                self.button("option", *c, "", cx)
                    .h(px(26.))
                    .flex_1()
                    .min_w_0()
                    .border_1()
                    .border_color(rgb(t.bg))
                    .font_family("Consolas")
                    .text_size(px(12.5))
                    .text_color(rgb(MUTE))
                    .when(*active, |d| {
                        d.bg(rgb(t.select))
                            .border_color(rgb(t.accent))
                            .text_color(rgb(TEXT))
                    })
                    .child(label.to_string())
            }))
    }
}
