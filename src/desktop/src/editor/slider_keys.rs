//! Keyboard control of the editor's sliders, as the living slider's contract has it: the
//! slider last pressed, or reached with Tab, takes the arrow keys, Home and End. Holding
//! a key is one edit, saved and made one undo step when the key comes up.
use gpui::{prelude::*, Context, KeyDownEvent, KeyUpEvent};
use maple_sidecar::controls::Control;

use super::Editor;
use crate::app::{Browser, Mode};

const KEYS: [&str; 6] = ["left", "down", "right", "up", "home", "end"];

fn nudged(control: Control, value: f32, key: &str) -> Option<f32> {
    let (min, max) = control.spec().range;
    match key {
        "left" | "down" => Some((value - control.step()).max(min)),
        "right" | "up" => Some((value + control.step()).min(max)),
        "home" => Some(min),
        "end" => Some(max),
        _ => None,
    }
}

/// The slider Tab moves to from `from` among `sliders`, wrapping at either end.
pub(super) fn neighbour<T: Copy + PartialEq>(
    sliders: &[T],
    from: Option<T>,
    back: bool,
) -> Option<T> {
    let at = from.and_then(|from| sliders.iter().position(|slider| *slider == from));
    let next = match (at, back) {
        (None, false) => 0,
        (None, true) => sliders.len().checked_sub(1)?,
        (Some(at), false) => (at + 1) % sliders.len(),
        (Some(at), true) => (at + sliders.len() - 1) % sliders.len(),
    };
    sliders.get(next).copied()
}

impl Editor {
    /// The sliders the panel shows now, top to bottom: nested sections too, and none
    /// of a band or a group that is no longer drawn.
    fn shown_sliders(&self) -> Vec<Control> {
        let places = self.grade.places.borrow();
        let mut drawn: Vec<(Control, f32, f32)> = places
            .tracks
            .iter()
            .filter(|(control, _)| self.enabled(**control))
            .map(|(control, track)| {
                (
                    *control,
                    f32::from(track.origin.y),
                    f32::from(track.origin.x),
                )
            })
            .collect();
        drawn.sort_by(|left, right| left.1.total_cmp(&right.1).then(left.2.total_cmp(&right.2)));
        drawn.into_iter().map(|(control, _, _)| control).collect()
    }

    /// True when the key was a slider's.
    fn key_slider(&mut self, key: &str, back: bool) -> bool {
        if self.masking() || self.healing() {
            return self.key_tool_slider(key, back);
        }
        if key == "tab" {
            self.keyed = neighbour(&self.shown_sliders(), self.keyed, back);
            return self.keyed.is_some();
        }
        let shown = self.shown_sliders();
        let Some(control) = self.keyed.filter(|control| shown.contains(control)) else {
            self.keyed = None;
            return false;
        };
        let moved = self
            .value(control)
            .and_then(|value| nudged(control, value, key));
        if let Some(value) = moved {
            self.set(control, value);
        }
        moved.is_some()
    }
}

impl Browser {
    fn slider_keys_wanted(&self) -> bool {
        self.mode == Mode::Edit
            && !self.grid_menu.asking()
            && self
                .editor
                .as_ref()
                .is_some_and(|editor| !editor.cropping())
    }

    pub(crate) fn slider_keys(&self, root: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        root.on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            let modifiers = event.keystroke.modifiers;
            let plain = !(modifiers.control || modifiers.alt || modifiers.platform);
            if !plain || !this.slider_keys_wanted() || this.tagging(window, cx) {
                return;
            }
            let taken = this.editor.as_mut().is_some_and(|editor| {
                editor.key_slider(event.keystroke.key.as_str(), modifiers.shift)
            });
            if taken {
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
            if !KEYS.contains(&event.keystroke.key.as_str()) {
                return;
            }
            let keyed =
                |editor: &&mut Editor| editor.keyed.is_some() || editor.masks.keyed.is_some();
            if let Some(editor) = this.editor.as_mut().filter(keyed) {
                editor.save();
                cx.notify();
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_move_one_step_and_stop_at_the_ends() {
        let (min, max) = Control::Exposure.spec().range;
        let step = Control::Exposure.step();
        assert_eq!(nudged(Control::Exposure, 0.0, "right"), Some(step));
        assert_eq!(nudged(Control::Exposure, 0.0, "down"), Some(-step));
        assert_eq!(nudged(Control::Exposure, max, "up"), Some(max));
        assert_eq!(nudged(Control::Exposure, min, "left"), Some(min));
        assert_eq!(nudged(Control::Exposure, 0.0, "home"), Some(min));
        assert_eq!(nudged(Control::Exposure, 0.0, "end"), Some(max));
        assert_eq!(nudged(Control::Exposure, 0.0, "a"), None);
    }

    #[test]
    fn tab_walks_the_sliders_and_wraps() {
        let sliders = [Control::Exposure, Control::Contrast];
        assert_eq!(neighbour(&sliders, None, false), Some(Control::Exposure));
        assert_eq!(neighbour(&sliders, None, true), Some(Control::Contrast));
        assert_eq!(
            neighbour(&sliders, Some(Control::Exposure), false),
            Some(Control::Contrast)
        );
        assert_eq!(
            neighbour(&sliders, Some(Control::Contrast), false),
            Some(Control::Exposure)
        );
        assert_eq!(
            neighbour(&sliders, Some(Control::Exposure), true),
            Some(Control::Contrast)
        );
        assert_eq!(neighbour::<Control>(&[], None, false), None);
    }
}
