//! A one-line text field, for the names the Mac asks for in an alert's `TextField`.
//! Typing, IME composition and the clipboard go through the platform's input handler.
use std::ops::Range;

use crate::{
    text_offsets::{after, before, byte_offset, one_line, utf16_units},
    theme::{self, Theme},
};
use gpui::{
    accesskit::Role, actions, canvas, div, fill, point, prelude::*, px, size, App, Bounds,
    ClipboardItem, Context, ElementInputHandler, EntityInputHandler, FocusHandle, Hsla, KeyBinding,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ShapedLine, SharedString,
    TextAlign, TextRun, UTF16Selection, Window,
};

actions!(
    maple_text_field,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        Home,
        End,
        SelectToHome,
        SelectToEnd,
        SelectAllText,
        Copy,
        Cut,
        Paste,
        Submit,
        NextField,
        PreviousField,
    ]
);

const CONTEXT: &str = "TextField";
const HEIGHT: f32 = 32.0;
const TEXT_SIZE: f32 = 13.0;
const LINE_HEIGHT: f32 = 18.0;
const CARET_WIDTH: f32 = 1.5;

/// The keys that differ by platform: line start, line end, and the clipboard's modifier.
const KEYS: [&str; 8] = if cfg!(target_os = "macos") {
    [
        "cmd-left",
        "cmd-right",
        "shift-cmd-left",
        "shift-cmd-right",
        "cmd-a",
        "cmd-c",
        "cmd-x",
        "cmd-v",
    ]
} else {
    [
        "home",
        "end",
        "shift-home",
        "shift-end",
        "ctrl-a",
        "ctrl-c",
        "ctrl-x",
        "ctrl-v",
    ]
};

pub(crate) fn bind_keys(cx: &mut App) {
    let [home, end, select_home, select_end, all, copy, cut, paste] = KEYS;
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new(home, Home, context),
        KeyBinding::new(end, End, context),
        KeyBinding::new(select_home, SelectToHome, context),
        KeyBinding::new(select_end, SelectToEnd, context),
        KeyBinding::new(all, SelectAllText, context),
        KeyBinding::new(copy, Copy, context),
        KeyBinding::new(cut, Cut, context),
        KeyBinding::new(paste, Paste, context),
        KeyBinding::new("enter", Submit, context),
        KeyBinding::new("tab", NextField, context),
        KeyBinding::new("shift-tab", PreviousField, context),
    ]);
}

#[derive(Clone, Copy)]
struct Colours {
    ink: Hsla,
    placeholder: Hsla,
    edge: Hsla,
    focused: Hsla,
    fill: Hsla,
}

pub(crate) struct TextField {
    focus: FocusHandle,
    label: SharedString,
    text: String,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    selecting: bool,
    shown: Option<(ShapedLine, Bounds<Pixels>, Pixels)>,
    colours: Colours,
}

impl TextField {
    /// Starts with `text` selected, as a name about to be replaced.
    pub(crate) fn new(
        label: impl Into<SharedString>,
        text: String,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            label: label.into(),
            selected: 0..text.len(),
            text,
            reversed: false,
            marked: None,
            selecting: false,
            shown: None,
            colours: Colours {
                ink: theme.ink,
                placeholder: theme.ink_muted,
                edge: theme.line,
                focused: theme.active,
                fill: theme.base,
            },
        }
    }

    /// A flat field: `fill` with no edge until it has the keys.
    pub(crate) fn filled(mut self, fill: gpui::Hsla) -> Self {
        self.colours.fill = fill;
        self.colours.edge = fill;
        self
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Adds `text` at the end, where the caret then stands.
    pub(crate) fn append(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text.push_str(&one_line(text));
        self.selected = self.text.len()..self.text.len();
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    pub(crate) fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub(crate) fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let anchor = if self.reversed {
            self.selected.end
        } else {
            self.selected.start
        };
        self.reversed = offset < anchor;
        self.selected = offset.min(anchor)..offset.max(anchor);
        cx.notify();
    }

    fn before(&self, offset: usize) -> usize {
        before(&self.text, offset)
    }

    fn after(&self, offset: usize) -> usize {
        after(&self.text, offset)
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() {
            self.before(self.cursor())
        } else {
            self.selected.start
        };
        self.move_to(to, cx);
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() {
            self.after(self.cursor())
        } else {
            self.selected.end
        };
        self.move_to(to, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.before(self.cursor()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.after(self.cursor()), cx);
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.text.len(), cx);
    }

    fn select_to_home(&mut self, _: &SelectToHome, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(0, cx);
    }

    fn select_to_end(&mut self, _: &SelectToEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.text.len(), cx);
    }

    fn select_all(&mut self, _: &SelectAllText, _: &mut Window, cx: &mut Context<Self>) {
        self.selected = 0..self.text.len();
        self.reversed = false;
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.before(self.cursor()), cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.after(self.cursor()), cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            let copied = self.text[self.selected.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(copied));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            self.copy(&Copy, window, cx);
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn next_field(&mut self, _: &NextField, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn previous_field(&mut self, _: &PreviousField, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pasted) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &one_line(&pasted), window, cx);
        }
    }

    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let Some((line, bounds, scrolled)) = self.shown.as_ref() else {
            return self.text.len();
        };
        line.closest_index_for_x(position.x - bounds.left() + *scrolled)
            .min(self.text.len())
    }

    fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        self.selecting = true;
        let offset = self.offset_at(event.position);
        if event.modifiers.shift {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
    }

    fn dragged(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            self.select_to(self.offset_at(event.position), cx);
        }
    }

    fn utf16(&self, offset: usize) -> usize {
        utf16_units(&self.text[..offset])
    }

    fn utf16_range(&self, range: &Range<usize>) -> Range<usize> {
        self.utf16(range.start)..self.utf16(range.end)
    }

    fn range(&self, utf16: &Range<usize>) -> Range<usize> {
        byte_offset(&self.text, utf16.start)..byte_offset(&self.text, utf16.end)
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range(&range_utf16);
        adjusted.replace(self.utf16_range(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf16_range(&self.selected),
            reversed: self.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.utf16_range(range))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .map(|range| self.range(&range))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        let new_text = one_line(new_text);
        self.text.replace_range(range.clone(), &new_text);
        let cursor = range.start + new_text.len();
        self.selected = cursor..cursor;
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .map(|range| self.range(&range))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        let new_text = one_line(new_text);
        self.text.replace_range(range.clone(), &new_text);
        let end = range.start + new_text.len();
        self.marked = (!new_text.is_empty()).then_some(range.start..end);
        self.selected = new_selected_utf16.map_or(end..end, |selected| {
            range.start + byte_offset(&new_text, selected.start)
                ..range.start + byte_offset(&new_text, selected.end)
        });
        self.reversed = false;
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range(&range_utf16);
        let (line, _, scrolled) = self.shown.as_ref()?;
        Some(Bounds::from_corners(
            point(
                bounds.left() + line.x_for_index(range.start) - *scrolled,
                bounds.top(),
            ),
            point(
                bounds.left() + line.x_for_index(range.end) - *scrolled,
                bounds.bottom(),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.utf16(self.offset_at(position)))
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = cx.entity();
        let focus = self.focus.clone();
        let focused = self.focus.is_focused(window);
        let colours = self.colours;
        let (text, ink): (SharedString, _) = if self.text.is_empty() {
            (self.label.clone(), colours.placeholder)
        } else {
            (self.text.clone().into(), colours.ink)
        };
        let typed = !self.text.is_empty();
        let selected = self.selected.clone();
        let cursor = self.cursor();
        let text_area = canvas(
            move |_, window, _| {
                let run = TextRun {
                    len: text.len(),
                    font: window.text_style().font(),
                    color: ink,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                window
                    .text_system()
                    .shape_line(text, px(TEXT_SIZE), &[run], None)
            },
            move |bounds, line, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, field.clone()), cx);
                let x = |offset: usize| {
                    if typed {
                        line.x_for_index(offset)
                    } else {
                        px(0.0)
                    }
                };
                let scrolled = (x(cursor) + px(CARET_WIDTH) - bounds.size.width).max(px(0.0));
                let origin = point(bounds.left() - scrolled, bounds.top());
                if focused && !selected.is_empty() {
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(origin.x + x(selected.start), bounds.top()),
                            point(origin.x + x(selected.end), bounds.bottom()),
                        ),
                        colours.focused.opacity(0.35),
                    ));
                }
                let _ = line.paint(origin, px(LINE_HEIGHT), TextAlign::Left, None, window, cx);
                if focused && selected.is_empty() {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(origin.x + x(cursor), bounds.top()),
                            size(px(CARET_WIDTH), bounds.size.height),
                        ),
                        colours.ink,
                    ));
                }
                field.update(cx, |field, _| field.shown = Some((line, bounds, scrolled)));
            },
        )
        .w_full()
        .h(px(LINE_HEIGHT));
        div()
            .id("text-field")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .role(Role::TextInput)
            .aria_label(self.label.clone())
            .aria_value(self.text.clone())
            .h(px(HEIGHT))
            .px(px(theme::space(1)))
            .flex()
            .items_center()
            .overflow_hidden()
            .rounded(px(theme::radius("control")))
            .border_1()
            .border_color(if focused {
                colours.focused
            } else {
                colours.edge
            })
            .bg(colours.fill)
            .cursor_text()
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_to_home))
            .on_action(cx.listener(Self::select_to_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::next_field))
            .on_action(cx.listener(Self::previous_field))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_move(cx.listener(Self::dragged))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|field, _, _, _| field.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|field, _, _, _| field.selecting = false),
            )
            .child(text_area)
    }
}
