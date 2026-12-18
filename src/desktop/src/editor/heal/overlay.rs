//! The repair discs over the photo: every spot's destination, and the selected spot's
//! source with the line that joins them. A press on the photo goes to the tool.
use std::f32::consts::TAU;

use gpui::{
    accesskit::Role, canvas, div, prelude::*, AnyElement, Context, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point,
};
use raw_core::types::Point2;

use crate::{
    app::Browser,
    editor::masks::{on_screen, stroke},
};

const SEGMENTS: usize = 48;
const LINE: f32 = 1.5;

/// A disc's rim in the photo's own coordinates: a circle in pixels.
fn rim(centre: Point2, radius: f32, aspect: f32) -> Vec<Point2> {
    (0..=SEGMENTS)
        .map(|step| {
            let turn = step as f32 / SEGMENTS as f32 * TAU;
            Point2::new(
                centre.x + radius * turn.cos(),
                centre.y + radius * aspect * turn.sin(),
            )
        })
        .collect()
}

impl Browser {
    pub(in crate::editor) fn photo_point(&self, position: Point<Pixels>) -> Option<Point2> {
        let (projection, frame) = self.mask_projection()?;
        let across = f32::from(position.x - frame.origin.x) / f32::from(frame.size.width);
        let down = f32::from(position.y - frame.origin.y) / f32::from(frame.size.height);
        projection.to_photo((across, down))
    }

    pub(in crate::editor) fn drag_heal(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let held = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.heal.grabbed.is_some());
        if !held {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.release_heal(cx);
            return;
        }
        let to = self.photo_point(event.position);
        if let Some((editor, to)) = self.editor.as_mut().zip(to) {
            editor.drag_spot(to);
            cx.notify();
        }
    }

    pub(in crate::editor) fn release_heal(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .editor
            .as_mut()
            .filter(|editor| editor.heal.grabbed.is_some())
        {
            editor.end_heal_gesture();
            cx.notify();
        }
    }

    pub(in crate::editor) fn heal_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref().filter(|editor| editor.healing())?;
        let (projection, frame) = self.mask_projection()?;
        let (width, height) = editor.session()?.source.display;
        let aspect = width as f32 / height.max(1) as f32;
        let selected = editor.heal.selected;
        let line = |points: Vec<Point2>| -> Vec<Point<Pixels>> {
            points
                .into_iter()
                .filter_map(|at| Some(on_screen(frame, projection.to_shown(at)?)))
                .collect()
        };
        let (mut plain, mut chosen) = (Vec::new(), Vec::new());
        for (index, spot) in editor.spots().iter().enumerate() {
            let destination = line(rim(spot.center, spot.radius, aspect));
            if selected == Some(index) {
                chosen.push(destination);
                chosen.push(line(rim(spot.source, spot.radius, aspect)));
                chosen.push(line(vec![spot.center, spot.source]));
            } else {
                plain.push(destination);
            }
        }
        let (ink, shade, active) = (self.theme.ink, self.theme.base, self.theme.active);
        let drawn = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                for (lines, colour) in [(&plain, ink), (&chosen, active)] {
                    for line in lines {
                        stroke(window, line, LINE + 2.0, shade.opacity(0.6));
                        stroke(window, line, LINE, colour);
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let photo = div()
            .id("editor-heal-photo")
            .role(Role::Button)
            .aria_label("Repair a spot")
            .absolute()
            .left(frame.origin.x)
            .top(frame.origin.y)
            .w(frame.size.width)
            .h(frame.size.height)
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    let at = this.photo_point(event.position);
                    if let Some((editor, at)) = this.editor.as_mut().zip(at) {
                        editor.press_spot(at);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        Some(
            div()
                .id("editor-heal-overlay")
                .absolute()
                .inset_0()
                .child(photo)
                .child(drawn)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rim_is_round_on_a_wide_photo() {
        let rim = rim(Point2::new(0.5, 0.5), 0.1, 1.5);
        assert_eq!(rim.len(), SEGMENTS + 1);
        let quarter = rim[SEGMENTS / 4];
        assert!((quarter.x - 0.5).abs() < 1e-5 && (quarter.y - 0.65).abs() < 1e-5);
    }
}
