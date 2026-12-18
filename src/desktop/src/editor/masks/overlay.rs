//! The selected gradient's or ellipse's outline and handles over the photo. A mask lives
//! in the whole upright photo, so its points pass through the perspective and the crop on
//! their way to the screen, and a dragged handle comes back the same way.
use std::sync::Arc;

use gpui::{
    accesskit::Role, canvas, div, img, point, prelude::*, px, AnyElement, Bounds, Context, Hsla,
    ImageSource, MouseButton, MouseMoveEvent, PathBuilder, Pixels, Point, RenderImage,
};
use raw_core::{
    stages::{
        crop::CropPresentation,
        perspective::{aspect_ratio, Homography, Perspective},
    },
    types::{adjustment::AdjustmentModel, Point2},
};

use super::handles::{outline, positions};
use crate::app::Browser;

const KNOB: f32 = 14.0;
const LINE: f32 = 1.5;

#[derive(Clone, PartialEq)]
pub(in crate::editor) struct Projection {
    crop: Homography,
    unwarp: Homography,
    warp: Homography,
    recrop: Homography,
}

fn through(first: &Homography, second: &Homography, (x, y): (f32, f32)) -> Option<(f32, f32)> {
    let (x, y) = first.project(x * 2.0 - 1.0, y * 2.0 - 1.0)?;
    let (x, y) = second.project(x, y)?;
    Some(((x + 1.0) * 0.5, (y + 1.0) * 0.5))
}

impl Projection {
    pub(super) fn new(model: &AdjustmentModel, (width, height): (u32, u32)) -> Option<Self> {
        let crop = CropPresentation::new(&model.crop, width, height).inverse;
        let unwarp = Perspective::from_model(model).inverse_matrix(aspect_ratio(width, height));
        Some(Self {
            warp: unwarp.inverse()?,
            recrop: crop.inverse()?,
            crop,
            unwarp,
        })
    }

    /// A point of the shown photo as the point of the whole photo under it.
    pub(in crate::editor) fn to_photo(&self, shown: (f32, f32)) -> Option<Point2> {
        through(&self.crop, &self.unwarp, shown).map(|(x, y)| Point2::new(x, y))
    }

    pub(in crate::editor) fn to_shown(&self, photo: Point2) -> Option<(f32, f32)> {
        through(&self.warp, &self.recrop, (photo.x, photo.y))
    }
}

pub(in crate::editor) fn on_screen(
    frame: Bounds<Pixels>,
    (across, down): (f32, f32),
) -> Point<Pixels> {
    point(
        frame.origin.x + frame.size.width * across,
        frame.origin.y + frame.size.height * down,
    )
}

pub(in crate::editor) fn stroke(
    window: &mut gpui::Window,
    line: &[Point<Pixels>],
    width: f32,
    colour: Hsla,
) {
    let Some((first, rest)) = line.split_first() else {
        return;
    };
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(*first);
    for to in rest {
        path.line_to(*to);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

impl Browser {
    pub(in crate::editor) fn mask_projection(&self) -> Option<(Projection, Bounds<Pixels>)> {
        let editor = self.editor.as_ref()?;
        let session = editor.session()?;
        let projection = Projection::new(&session.document.model, session.source.display)?;
        Some((projection, editor.picker.frame?))
    }

    /// True while a handle is held, whether or not the pointer maps onto the photo.
    pub(super) fn drag_mask_handle(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(handle) = self.editor.as_ref().and_then(|editor| editor.masks.grabbed) else {
            return false;
        };
        let to = self.mask_projection().and_then(|(projection, frame)| {
            let across = f32::from(event.position.x - frame.origin.x) / f32::from(frame.size.width);
            let down = f32::from(event.position.y - frame.origin.y) / f32::from(frame.size.height);
            projection.to_photo((across, down))
        });
        if let Some((editor, to)) = self.editor.as_mut().zip(to) {
            editor.reshape_mask(handle, to);
            cx.notify();
        }
        true
    }

    pub(in crate::editor) fn mask_layer(
        &self,
        tint: Option<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.editor.as_ref().filter(|editor| editor.masking())?;
        let mask = editor.mask_shape()?;
        let (projection, frame) = self.mask_projection()?;
        let tint = tint.map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .left(frame.origin.x)
                .top(frame.origin.y)
                .w(frame.size.width)
                .h(frame.size.height)
        });
        let place = |at: Point2| Some(on_screen(frame, projection.to_shown(at)?));
        let lines: Vec<Vec<Point<Pixels>>> = outline(mask)
            .iter()
            .map(|line| line.iter().filter_map(|at| place(*at)).collect())
            .collect();
        let (ink, shade) = (self.theme.ink, self.theme.base);
        let drawn = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                for line in &lines {
                    stroke(window, line, LINE + 2.0, shade.opacity(0.6));
                    stroke(window, line, LINE, ink);
                }
            },
        )
        .absolute()
        .size_full();
        let knobs = positions(mask)
            .into_iter()
            .enumerate()
            .filter_map(|(index, (handle, at))| {
                let at = place(at)?;
                let held = editor.masks.grabbed == Some(handle);
                Some(
                    div()
                        .id(("editor-mask-handle", index))
                        .role(Role::Button)
                        .aria_label(handle.name())
                        .absolute()
                        .left(at.x - px(KNOB / 2.0))
                        .top(at.y - px(KNOB / 2.0))
                        .size(px(KNOB))
                        .rounded_full()
                        .border_2()
                        .border_color(shade)
                        .bg(if held { self.theme.active } else { ink })
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some(editor) = this.editor.as_mut() {
                                    editor.masks.grabbed = Some(handle);
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .collect::<Vec<_>>();
        Some(
            div()
                .id("editor-mask-overlay")
                .absolute()
                .inset_0()
                .children(tint)
                .child(drawn)
                .children(knobs)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_core::types::Crop;

    #[test]
    fn a_point_goes_to_the_screen_and_back_through_a_turned_crop() {
        let model = AdjustmentModel {
            crop: Crop {
                top: 0.1,
                left: 0.2,
                bottom: 0.8,
                right: 0.9,
                angle: 7.0,
            },
            perspective_vertical: 20.0,
            ..AdjustmentModel::default()
        };
        let projection = Projection::new(&model, (600, 400)).unwrap();
        let photo = Point2::new(0.42, 0.57);
        let back = projection
            .to_photo(projection.to_shown(photo).unwrap())
            .unwrap();
        assert!((back.x - photo.x).abs() < 1e-4 && (back.y - photo.y).abs() < 1e-4);
        let whole = Projection::new(&AdjustmentModel::default(), (600, 400)).unwrap();
        assert_eq!(whole.to_shown(photo), Some((photo.x, photo.y)));
    }
}
