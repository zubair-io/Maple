//! The brush on screen: the surface a stroke is painted through, the tip's ring under
//! the pointer, and the tip's rows in the Mask panel.
use gpui::{
    accesskit::Role, canvas, div, prelude::*, px, AnyElement, Bounds, Context, MouseButton,
    MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point,
};
use raw_core::types::Point2;

use super::TipField;
use crate::{
    app::Browser,
    editor::{
        masks::{overlay::on_screen, Slide},
        panel::slider_inset,
        Editor,
    },
    theme::space,
};

const LABEL_SIZE: f32 = 12.0;
const RING: f32 = 1.5;

impl Browser {
    /// True while a stroke is being painted.
    pub(in crate::editor::masks) fn drag_brush(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editor.as_ref().is_some_and(Editor::stroking) {
            return false;
        }
        let at = self.photo_point(event.position);
        let Some(editor) = self.editor.as_mut() else {
            return false;
        };
        editor.masks.brushes.hover = Some(event.position);
        match at.filter(|_| event.pressed_button == Some(MouseButton::Left)) {
            Some(at) => editor.extend_stroke(at),
            None if event.pressed_button == Some(MouseButton::Left) => {}
            None => editor.end_stroke(),
        }
        cx.notify();
        true
    }

    pub(in crate::editor::masks) fn release_brush(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut().filter(|editor| editor.stroking()) {
            editor.end_stroke();
            cx.notify();
        }
    }

    /// The tip's reach on screen: its radius is a share of the photo's width, which the
    /// crop and the zoom scale together.
    fn tip_ring(&self, frame: Bounds<Pixels>, at: Point<Pixels>) -> Option<f32> {
        let editor = self.editor.as_ref()?;
        let (projection, _) = self.mask_projection()?;
        let centre = self.photo_point(at)?;
        let edge = Point2::new(centre.x + editor.tip().size, centre.y);
        let shown = on_screen(frame, projection.to_shown(edge)?);
        Some(f32::from(shown.x - at.x).hypot(f32::from(shown.y - at.y)))
    }

    /// The surface a selected brush layer is painted through, with the tip's ring.
    pub(in crate::editor) fn brush_surface(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref().filter(|editor| editor.brushing())?;
        let (_, frame) = self.mask_projection()?;
        let ring = editor
            .masks
            .brushes
            .hover
            .and_then(|at| Some((at, self.tip_ring(frame, at)?)));
        let (ink, shade) = (self.theme.ink, self.theme.base);
        let drawn = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let Some((at, radius)) = ring else {
                    return;
                };
                for (width, colour) in [(RING + 2.0, shade.opacity(0.6)), (RING, ink)] {
                    let mut path = PathBuilder::stroke(px(width));
                    let radius = px(radius);
                    path.move_to(gpui::point(at.x + radius, at.y));
                    path.arc_to(
                        gpui::point(radius, radius),
                        px(0.0),
                        false,
                        true,
                        gpui::point(at.x - radius, at.y),
                    );
                    path.arc_to(
                        gpui::point(radius, radius),
                        px(0.0),
                        false,
                        true,
                        gpui::point(at.x + radius, at.y),
                    );
                    if let Ok(path) = path.build() {
                        window.paint_path(path, colour);
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let photo = div()
            .id("editor-mask-brush-canvas")
            .role(Role::Button)
            .aria_label("Brush canvas")
            .absolute()
            .left(frame.origin.x)
            .top(frame.origin.y)
            .w(frame.size.width)
            .h(frame.size.height)
            .cursor_crosshair()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.masks.brushes.hover = Some(event.position);
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if let Some(editor) = this.editor.as_mut().filter(|_| !*over) {
                    editor.masks.brushes.hover = None;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    let at = this.photo_point(event.position);
                    if let Some((editor, at)) = this.editor.as_mut().zip(at) {
                        editor.begin_stroke(at);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        Some(
            div()
                .id("editor-mask-brush")
                .absolute()
                .inset_0()
                .overflow_hidden()
                .child(photo)
                .child(drawn)
                .into_any_element(),
        )
    }

    /// The tip's rows for a selected brush layer: paint or erase, then size, feather
    /// and flow.
    pub(in crate::editor::masks) fn brush_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let Some(state) = self.editor.as_ref() else {
            return Vec::new();
        };
        let erasing = state.tip().erase;
        let choices = [(false, "Paint"), (true, "Erase")].map(|(choice, name)| {
            self.chip(
                format!("editor-mask-brush-{name}"),
                name,
                format!("Brush: {name}"),
                (choice == erasing, false),
                (theme.active, LABEL_SIZE),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.set_erasing(choice);
                    cx.notify();
                }
            }))
        });
        let mode = div()
            .px(px(slider_inset()))
            .py(px(space(1)))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(LABEL_SIZE))
                    .text_color(theme.ink_muted)
                    .child("Brush"),
            )
            .child(
                div()
                    .w(px(148.0))
                    .flex()
                    .gap(px(space(0)))
                    .children(choices),
            )
            .into_any_element();
        let sliders = TipField::ALL
            .into_iter()
            .map(|field| self.mask_slider(Slide::Tip(field), state.tip_value(field), cx));
        std::iter::once(mode).chain(sliders).collect()
    }
}
