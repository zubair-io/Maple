//! Before and after, as the Mac's `EditorComparison`: the photo as the editor opened it,
//! under the crop being edited so the two pictures stay registered. A tap latches the
//! original; a press held past `PEEK` shows it only until release. Nothing here touches
//! the document, its history or the sidecar.
use std::time::{Duration, Instant};

use gpui::{accesskit::Role, div, prelude::*, px, Context, KeyDownEvent, KeyUpEvent};
use raw_core::types::adjustment::AdjustmentModel;

use super::{Editor, Session};
use crate::{
    app::{Browser, Mode},
    icons::icon,
    theme::editor,
};

const PEEK: Duration = Duration::from_millis(300);
const KEYS: [&str; 2] = ["b", "\\"];

/// Which picture the canvas holds, and the press that may turn out to be a peek.
#[derive(Default)]
pub struct Comparison {
    /// The edit the original was shown over: any later edit shows the edited photo again.
    over: Option<u64>,
    /// When the press began, and the edit it began over.
    pressed: Option<(Instant, u64)>,
}

impl Session {
    /// The settings the canvas pictures: the document's, or the opening ones.
    pub(super) fn pictured(&self, original: bool) -> AdjustmentModel {
        if !original {
            return self.document.model.clone();
        }
        AdjustmentModel {
            crop: self.document.model.crop,
            ..self.opened.clone()
        }
    }
}

impl Comparison {
    fn original(&self, generation: u64) -> bool {
        self.over == Some(generation)
    }

    fn flip(&mut self, generation: u64) {
        self.over = (!self.original(generation)).then_some(generation);
    }

    /// A press shows the other picture at once; key repeats are the same press.
    fn press(&mut self, generation: u64, now: Instant) -> bool {
        if self.pressed.is_some() {
            return false;
        }
        self.pressed = Some((now, generation));
        self.flip(generation);
        true
    }

    /// A press held past `PEEK` was a look, so the release puts the picture back, unless
    /// an edit during the hold already has.
    fn release(&mut self, generation: u64, now: Instant) -> bool {
        let held = self.pressed.take().is_some_and(|(pressed, over)| {
            over == generation && now.duration_since(pressed) >= PEEK
        });
        if held {
            self.flip(generation);
        }
        held
    }
}

impl Editor {
    pub fn showing_original(&self) -> bool {
        self.comparison.original(self.generation)
    }

    pub fn compare_press(&mut self, now: Instant) {
        if self.session().is_some() && self.comparison.press(self.generation, now) {
            self.request();
        }
    }

    pub fn compare_release(&mut self, now: Instant) {
        if self.comparison.release(self.generation, now) {
            self.request();
        }
    }
}

impl Browser {
    pub(crate) fn compare(&mut self, press: bool, cx: &mut Context<Self>) {
        let free = self.mode == Mode::Edit && !self.grid_menu.asking();
        let Some(editor) = self.editor.as_mut().filter(|_| free) else {
            return;
        };
        if press {
            editor.compare_press(Instant::now());
        } else {
            editor.compare_release(Instant::now());
        }
        cx.notify();
    }

    /// B and backslash, down and up: a key binding would only report the press.
    pub(crate) fn compare_keys(&self, root: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        let ours = |keystroke: &gpui::Keystroke| KEYS.contains(&keystroke.key.as_str());
        root.on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            if ours(&event.keystroke) && !event.keystroke.modifiers.modified() {
                this.compare(true, cx);
            }
        }))
        // A modifier pressed during the hold must not leave the press open.
        .on_key_up(cx.listener(move |this, event: &KeyUpEvent, _, cx| {
            if ours(&event.keystroke) {
                this.compare(false, cx);
            }
        }))
    }

    pub(super) fn compare_button(&self, size: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let original = self.editor.as_ref().is_some_and(Editor::showing_original);
        div()
            .id("editor-before-after")
            .role(Role::Button)
            .aria_label(if original {
                "Show edited"
            } else {
                "Show original"
            })
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.compare(true, cx)),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.compare(false, cx)),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.compare(false, cx)),
            )
            .child(icon(
                "contrast",
                editor("header_icon"),
                if original { theme.active } else { theme.ink },
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_latches_a_hold_peeks_and_an_edit_ends_it() {
        let mut comparison = Comparison::default();
        let start = Instant::now();
        assert!(comparison.press(4, start));
        assert!(!comparison.press(4, start + Duration::from_millis(40)));
        assert!(!comparison.release(4, start + Duration::from_millis(80)));
        assert!(comparison.original(4), "a tap latches the original");
        assert!(!comparison.original(5), "an edit shows the edited photo");
        assert!(comparison.press(5, start));
        assert!(comparison.original(5));
        assert!(comparison.release(5, start + PEEK));
        assert!(!comparison.original(5), "a hold only peeks");
        assert!(comparison.press(5, start));
        assert!(
            !comparison.release(6, start + PEEK),
            "an edit during a hold ends it"
        );
        assert!(!comparison.original(6));
        assert!(comparison.press(6, start), "and the press is over");
    }
}
