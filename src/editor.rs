//! Редактор расшифровок с переносом строк средствами GPUI.
//! Интерфейс ввода опирается на пример GPUI 0.3.0 examples/input.rs
//! (Copyright 2022–2025 Zed Industries, Inc., Apache-2.0).
//! https://github.com/zed-industries/gpui
//! Изменены вёрстка, выделение, обработка клавиш и хранение истории.

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Div, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, InspectorElementId, KeyBinding,
    LayoutId, LineLayout, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollHandle,
    SharedString, TextLayout, UTF16Selection, Window, actions, div, fill, point, prelude::*, px,
    rgb, size,
};
use std::{ops::Range, sync::Arc};

// Ограничиваем привязки фокусом редактора, чтобы они не мешали остальному окну.
macro_rules! shortcuts {
    ($($name:ident => $key:literal),+ $(,)?) => {
        actions!(transcript, [$($name),+]);
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Cmd { $($name),+ }
        pub fn install(cx: &mut App) {
            cx.bind_keys([$(KeyBinding::new($key, $name, Some("TranscriptEditor"))),+]);
        }
        fn bindings(root: Div, cx:&mut Context<Editor>) -> Div {
            root$(.on_action(cx.listener(|ed, _: &$name, window, cx| {
                ed.command(Cmd::$name, window, cx);
            })))+
        }
    };
}

shortcuts! {
    Backspace=>"backspace", Delete=>"delete", Enter=>"enter", SoftEnter=>"shift-enter",
    Copy=>"ctrl-c", Cut=>"ctrl-x", Paste=>"ctrl-v", SelectAll=>"ctrl-a",
    Undo=>"ctrl-z", Redo=>"ctrl-y", RedoShift=>"ctrl-shift-z",
    Left=>"left", Right=>"right", Up=>"up", Down=>"down", Home=>"home", End=>"end",
    PrevWord=>"ctrl-left", NextWord=>"ctrl-right", First=>"ctrl-home", Last=>"ctrl-end",
    SelLeft=>"shift-left", SelRight=>"shift-right", SelUp=>"shift-up", SelDown=>"shift-down",
    SelHome=>"shift-home", SelEnd=>"shift-end", SelFirst=>"ctrl-shift-home", SelLast=>"ctrl-shift-end",
    SelPrevWord=>"ctrl-shift-left", SelNextWord=>"ctrl-shift-right",
}

#[derive(Clone, Default)]
struct Document {
    text: SharedString,
    anchor: usize,
    head: usize,
}

impl Document {
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn utf16(&self, byte: usize) -> usize {
        self.text[..byte].encode_utf16().count()
    }

    fn utf8(&self, units: usize) -> usize {
        let mut count = 0;
        for (byte, ch) in self.text.char_indices() {
            if count >= units {
                return byte;
            }
            count += ch.len_utf16();
        }
        self.text.len()
    }

    fn byte_range(&self, r: Range<usize>) -> Range<usize> {
        self.utf8(r.start)..self.utf8(r.end.max(r.start))
    }

    fn native_range(&self, r: Range<usize>) -> Range<usize> {
        self.utf16(r.start)..self.utf16(r.end)
    }
}

// Границы — байты UTF-8 во всём документе. При переносе два соседних
// фрагмента разделяют одну границу, при явном переводе между ними есть '\n'.
struct Row {
    from: usize,
    to: usize,
    paragraph: usize,
    layout: Arc<LineLayout>,
    origin: Point<Pixels>,
    height: Pixels,
    start_x: Pixels,
}

impl Row {
    fn x(&self, byte: usize) -> Pixels {
        self.origin.x
            + self
                .layout
                .x_for_index(byte.clamp(self.from, self.to) - self.paragraph)
            - self.start_x
    }

    fn hit(&self, x: Pixels) -> usize {
        let idx = self
            .layout
            .closest_index_for_x(x - self.origin.x + self.start_x);
        (self.paragraph + idx).clamp(self.from, self.to)
    }

    fn rect(&self, start: usize, end: usize) -> Bounds<Pixels> {
        let x = self.x(start);
        let width = self.x(end) - x + if end > self.to { px(3.) } else { px(0.) };
        Bounds::new(
            point(x, self.origin.y),
            size(width.max(px(1.5)), self.height),
        )
    }
}

fn visual_rows(layout: &TextLayout) -> Vec<Row> {
    let mut origin = layout.bounds().origin;
    let height = layout.line_height();
    let mut rows = Vec::new();
    let mut paragraph = 0;
    for line in layout.line_layouts() {
        let mut from = paragraph;
        let ends = line
            .wrap_boundaries()
            .iter()
            .map(|b| line.unwrapped_layout.runs[b.run_ix].glyphs[b.glyph_ix].index)
            .chain([line.len()]);
        for end in ends {
            let to = paragraph + end;
            if to < from {
                continue;
            }
            rows.push(Row {
                from,
                to,
                paragraph,
                layout: line.unwrapped_layout.clone(),
                origin,
                height,
                start_x: line.unwrapped_layout.x_for_index(from - paragraph),
            });
            origin.y += height;
            from = to;
        }
        paragraph += line.len() + 1;
    }
    rows
}

pub struct Editor {
    focus: FocusHandle,
    doc: Document,
    marked: Option<Range<usize>>,
    rows: Vec<Row>,
    dragging: bool,
    preferred_x: Option<Pixels>,
    undo: Vec<Document>,
    redo: Vec<Document>,
    scroll: ScrollHandle,
    reveal: bool,
}

fn newlines(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

impl Editor {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            doc: Document::default(),
            marked: None,
            rows: Vec::new(),
            dragging: false,
            preferred_x: None,
            undo: Vec::new(),
            redo: Vec::new(),
            scroll: ScrollHandle::new(),
            reveal: false,
        }
    }

    pub fn text(&self) -> &str {
        self.doc.text.as_ref()
    }

    pub fn set_text(&mut self, text: String, cx: &mut Context<Self>) {
        self.doc = Document {
            text: newlines(&text).into(),
            ..Document::default()
        };
        self.marked = None;
        self.rows.clear();
        self.dragging = false;
        self.preferred_x = None;
        self.undo.clear();
        self.redo.clear();
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.reveal = false;
        cx.notify();
    }

    /// Передать внешнему прокручиваемому контейнеру через .track_scroll().
    pub fn scroll_handle(&self) -> ScrollHandle {
        self.scroll.clone()
    }

    fn current_row(&self, byte: usize) -> usize {
        self.rows
            .partition_point(|r| r.from <= byte)
            .saturating_sub(1)
    }

    fn clean_offset(&self, n: usize) -> usize {
        self.text().floor_char_boundary(n.min(self.text().len()))
    }

    fn hit(&self, p: Point<Pixels>) -> usize {
        let Some(first) = self.rows.first() else {
            return 0;
        };
        if p.y < first.origin.y {
            return 0;
        }
        let i = ((p.y - first.origin.y) / first.height) as usize;
        self.rows
            .get(i)
            .map_or(self.text().len(), |row| self.clean_offset(row.hit(p.x)))
    }

    fn rectangles(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        if range.is_empty() {
            return self
                .rows
                .get(self.current_row(range.start))
                .map(|r| r.rect(range.start, range.start))
                .into_iter()
                .collect();
        }
        self.rows
            .iter()
            .filter(|r| {
                let newline = self.text().as_bytes().get(r.to) == Some(&b'\n');
                r.from < range.end && (r.to > range.start || (newline && r.to == range.start))
            })
            .map(|r| r.rect(range.start, range.end))
            .collect()
    }

    fn refresh(&mut self, edited: bool, w: &Window, cx: &mut Context<Self>) {
        self.reveal = true;
        if edited {
            self.rows.clear();
            w.notify_text_input_changed(&self.focus);
        } else {
            w.notify_text_selection_changed(&self.focus);
        }
        cx.notify();
    }

    fn select(&mut self, index: usize, extend: bool, w: &Window, cx: &mut Context<Self>) {
        self.doc.head = self.clean_offset(index);
        if !extend {
            self.doc.anchor = self.doc.head;
        }
        self.marked = None;
        self.preferred_x = None;
        self.refresh(false, w, cx);
    }

    fn change(
        &mut self,
        r: Range<usize>,
        text: &str,
        composing: bool,
        selected: Option<Range<usize>>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.marked.is_none() {
            if self.undo.len() == 100 {
                self.undo.remove(0);
            }
            self.undo.push(self.doc.clone());
            self.redo.clear();
        }
        let value = newlines(text);
        let end = r.start + value.len();
        let mut full = self.text().to_owned();
        full.replace_range(r.clone(), &value);
        self.doc.text = full.into();
        self.marked = (composing && end > r.start).then_some(r.start..end);
        let sel = selected
            .map(|s| {
                let base = self.doc.utf16(r.start);
                let len = value.encode_utf16().count();
                self.doc
                    .byte_range(base + s.start.min(len)..base + s.end.min(len))
            })
            .unwrap_or(end..end);
        self.doc.anchor = sel.start;
        self.doc.head = sel.end;
        self.preferred_x = None;
        self.refresh(true, w, cx);
    }

    fn before(&self, i: usize) -> usize {
        self.text()[..i]
            .char_indices()
            .next_back()
            .map_or(0, |(p, _)| p)
    }

    fn after(&self, i: usize) -> usize {
        i + self.text()[i..].chars().next().map_or(0, char::len_utf8)
    }

    fn word(&self, pos: usize, forward: bool) -> usize {
        if forward {
            let mut it = self.text()[pos..].char_indices().peekable();
            while it.next_if(|(_, c)| c.is_alphanumeric()).is_some() {}
            while it.next_if(|(_, c)| !c.is_alphanumeric()).is_some() {}
            it.next().map_or(self.text().len(), |(n, _)| n + pos)
        } else {
            let mut it = self.text()[..pos].char_indices().rev().peekable();
            let mut target = pos;
            while let Some((n, _)) = it.next_if(|(_, c)| !c.is_alphanumeric()) {
                target = n;
            }
            while let Some((n, _)) = it.next_if(|(_, c)| c.is_alphanumeric()) {
                target = n;
            }
            target
        }
    }

    fn command(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        use Cmd::*;
        let mut r = self.doc.range();
        let p = self.doc.head;
        let extend = matches!(
            cmd,
            SelLeft
                | SelRight
                | SelUp
                | SelDown
                | SelHome
                | SelEnd
                | SelPrevWord
                | SelNextWord
                | SelFirst
                | SelLast
        );
        let line = self.current_row(p);
        let target = match cmd {
            Copy | Cut => {
                if !r.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.text()[r.clone()].replace('\n', "\r\n"),
                    ));
                    if cmd == Cut {
                        self.change(r, "", false, None, w, cx);
                    }
                }
                return;
            }
            Paste => {
                if let Some(s) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.change(r, &s, false, None, w, cx);
                }
                return;
            }
            Undo | Redo | RedoShift => {
                let (src, dst) = if cmd == Undo {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                if let Some(doc) = src.pop() {
                    dst.push(std::mem::replace(&mut self.doc, doc));
                    self.marked = None;
                    self.preferred_x = None;
                    self.refresh(true, w, cx);
                }
                return;
            }
            Enter | SoftEnter => return self.change(r, "\n", false, None, w, cx),
            Backspace | Delete => {
                if r.is_empty() {
                    if cmd == Backspace {
                        r.start = self.before(p);
                    } else {
                        r.end = self.after(p);
                    }
                }
                if !r.is_empty() {
                    self.change(r, "", false, None, w, cx);
                }
                return;
            }
            SelectAll => {
                self.doc.anchor = 0;
                return self.select(self.text().len(), true, w, cx);
            }
            Left if !r.is_empty() => r.start,
            Right if !r.is_empty() => r.end,
            Left | SelLeft => self.before(p),
            Right | SelRight => self.after(p),
            PrevWord | SelPrevWord => self.word(p, false),
            NextWord | SelNextWord => self.word(p, true),
            First | SelFirst => 0,
            Last | SelLast => self.text().len(),
            Home | SelHome => self.rows.get(line).map_or(0, |row| row.from),
            End | SelEnd => self.rows.get(line).map_or(self.text().len(), |row| {
                if self
                    .rows
                    .get(line + 1)
                    .is_some_and(|next| next.from == row.to)
                {
                    self.before(row.to)
                } else {
                    row.to
                }
            }),
            Up | SelUp | Down | SelDown => {
                let Some(row) = self.rows.get(line) else {
                    return;
                };
                let x = self.preferred_x.unwrap_or_else(|| row.x(p));
                let up = matches!(cmd, Up | SelUp);
                let pos = if up && line == 0 {
                    0
                } else if !up && line + 1 == self.rows.len() {
                    self.text().len()
                } else {
                    let dest = if up { line - 1 } else { line + 1 };
                    let b = self.rows[dest].hit(x);
                    if self.rows.get(dest + 1).is_some_and(|next| next.from == b) {
                        self.before(b)
                    } else {
                        b
                    }
                };
                self.select(pos, extend, w, cx);
                self.preferred_x = Some(x);
                return;
            }
        };
        self.select(target, extend, w, cx);
    }

    fn click(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        w.request_virtual_keyboard();
        let p = self.hit(e.position);
        self.dragging = true;
        if e.click_count >= 3 {
            self.doc.anchor = self.text()[..p].rfind('\n').map_or(0, |n| n + 1);
            let end = self.text()[p..]
                .find('\n')
                .map_or(self.text().len(), |n| p + n);
            self.select(end, true, w, cx);
        } else if e.click_count == 2 {
            let at = if !self.text()[p..].starts_with(char::is_alphanumeric) {
                self.before(p)
            } else {
                p
            };
            if self.text()[at..].starts_with(char::is_alphanumeric) {
                self.doc.anchor = self.word(self.after(at), false);
                let end = self.text()[at..]
                    .find(|c: char| !c.is_alphanumeric())
                    .map_or(self.text().len(), |n| at + n);
                self.select(end, true, w, cx);
            } else {
                self.select(p, false, w, cx);
            }
        } else {
            self.select(p, e.modifiers.shift, w, cx);
        }
    }
}

// Службы ввода Windows передают смещения в кодовых единицах UTF-16.
// Модель документа и движок раскладки работают в байтах UTF-8.
impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.doc.byte_range(range);
        *actual = Some(self.doc.native_range(r.clone()));
        Some(self.text()[r].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.doc.native_range(self.doc.range()),
            reversed: self.doc.head < self.doc.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = self.doc.byte_range(range);
        self.doc.anchor = r.start;
        self.doc.head = r.end;
        self.preferred_x = None;
        self.refresh(false, w, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.doc.utf16(self.text().len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|r| self.doc.native_range(r))
    }

    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        target: Option<Range<usize>>,
        new_text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = target
            .map(|r| self.doc.byte_range(r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.doc.range());
        self.change(r, new_text, false, None, w, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        target: Option<Range<usize>>,
        new_text: &str,
        selected: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = target
            .map(|r| self.doc.byte_range(r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.doc.range());
        self.change(r, new_text, true, selected, w, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.rectangles(self.doc.byte_range(range))
            .into_iter()
            .next()
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.rectangles(self.doc.byte_range(range))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.doc.utf16(self.hit(p)))
    }
}

struct Surface {
    editor: Entity<Editor>,
    text: SharedString,
}

// Поручаем измерение и отрисовку текста самому GPUI. Геометрию строк
// получаем от того же объекта TextLayout, так что переносы совпадают.
impl Element for Surface {
    type RequestLayoutState = TextLayout;
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, TextLayout) {
        Element::request_layout(&mut self.text, id, inspector, w, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut TextLayout,
        w: &mut Window,
        cx: &mut App,
    ) {
        Element::prepaint(&mut self.text, id, inspector, bounds, layout, w, cx);
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut TextLayout,
        state: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.editor.read(cx).focus.clone();
        w.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        let focused = focus.is_focused(w);
        self.editor.update(cx, |ed, _| {
            ed.rows = visual_rows(layout);
            let range = ed.doc.range();
            if !range.is_empty() {
                for rect in ed.rectangles(range) {
                    w.paint_quad(fill(rect, rgb(0x3d567a)));
                }
            }
            if focused && let Some(mark) = ed.marked.clone() {
                for rect in ed.rectangles(mark) {
                    let line = Bounds::new(
                        point(rect.left(), rect.bottom() - px(2.)),
                        size(rect.size.width, px(1.)),
                    );
                    w.paint_quad(fill(line, rgb(0xbcd8ff)));
                }
            }
        });
        Element::paint(&mut self.text, id, inspector, bounds, layout, state, w, cx);
        self.editor.update(cx, |ed, _| {
            let p = ed.doc.head;
            let Some(row) = ed.rows.get(ed.current_row(p)) else {
                return;
            };
            let caret = row.rect(p, p);
            if focused && ed.doc.range().is_empty() {
                w.paint_quad(fill(caret, rgb(0xe1e6ef)));
            }
            if std::mem::take(&mut ed.reveal) && focused {
                let viewport = ed.scroll.bounds();
                if viewport.size.height < caret.size.height {
                    return;
                }
                let shift = if caret.top() < viewport.top() {
                    viewport.top() - caret.top()
                } else if caret.bottom() > viewport.bottom() {
                    viewport.bottom() - caret.bottom()
                } else {
                    return;
                };
                let mut offset = ed.scroll.offset();
                offset.y += shift;
                ed.scroll.set_offset(offset);
                w.request_animation_frame();
            }
        });
    }
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        bindings(div(), cx)
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .min_h(px(24.))
            .font_family("Segoe UI")
            .text_size(px(16.))
            .line_height(px(24.))
            .whitespace_normal()
            .text_color(rgb(0xe1e6ef))
            .cursor(CursorStyle::IBeam)
            .track_focus(&self.focus)
            .key_context("TranscriptEditor")
            .on_mouse_down(MouseButton::Left, cx.listener(Self::click))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|ed, _, _, _| ed.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|ed, _, _, _| ed.dragging = false),
            )
            .on_mouse_move(cx.listener(|ed, e: &MouseMoveEvent, w, cx| {
                if ed.dragging {
                    ed.select(ed.hit(e.position), true, w, cx);
                }
            }))
            .child(Surface {
                editor: cx.entity(),
                text: self.doc.text.clone(),
            })
    }
}
