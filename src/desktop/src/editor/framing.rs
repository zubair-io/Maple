//! Where the editor draws a frame on its canvas. The photo's box follows the current
//! crop at once, but a frame developed for an earlier crop stays on screen until the
//! next one lands. That frame is drawn where its region of the photo sits in the new
//! box, at its own aspect and clipped to the box, so the photo and its box change
//! together and a frame is never stretched to a shape it wasn't developed for.
use std::sync::Arc;

use gpui::RenderImage;
use raw_core::{
    canvas::{fit_footprint, Rect, Size},
    stages::crop::CropPresentation,
    types::Crop,
};

use super::{canvas::Pixels, Editor};

/// Device pixels, relative to the canvas's top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub image: Rect,
    /// The photo's box: nothing of the frame is drawn outside it.
    pub clip: Rect,
}

impl Editor {
    /// Where the frame on screen, or `standin` before one arrives, is drawn on a
    /// `canvas` (device pixels).
    pub fn framing(
        &self,
        standin: Option<&Arc<RenderImage>>,
        canvas: (u32, u32),
    ) -> Option<(Pixels, Framing)> {
        let (pixels, frame, pictures) = match (&self.shown, standin) {
            (Some(shown), _) => (shown.pixels.clone(), shown.size, Some(&shown.crop)),
            (None, Some(standin)) => {
                let size = standin.size(0);
                let frame = (size.width.0.max(0) as u32, size.height.0.max(0) as u32);
                (Pixels::Image(standin.clone()), frame, None)
            }
            (None, None) => return None,
        };
        let session = self.session();
        let now = session.map_or(Crop::IDENTITY, |session| {
            presented_crop(&session.document.model.crop, self.cropping())
        });
        let display = session.map(|session| session.source.display);
        Some((pixels, framing(frame, pictures, &now, display, canvas)))
    }
}

/// The crop the canvas pictures: the whole photo, straightened, while the crop tool
/// is open.
pub(super) fn presented_crop(crop: &Crop, cropping: bool) -> Crop {
    if cropping {
        Crop {
            angle: crop.angle,
            ..Crop::IDENTITY
        }
    } else {
        *crop
    }
}

/// How far a frame's size may miss its drawn size and still be drawn pixel for pixel.
const SLACK: f64 = 2.0;

/// Frames `frame` (its size in pixels, and the crop it pictures if known) for a
/// `canvas` showing the photo, `display` pixels uncropped, under the crop `now`.
pub fn framing(
    frame: (u32, u32),
    pictures: Option<&Crop>,
    now: &Crop,
    display: Option<(u32, u32)>,
    canvas: (u32, u32),
) -> Framing {
    let frame_size = Size::new(f64::from(frame.0.max(1)), f64::from(frame.1.max(1)));
    let room = Size::new(f64::from(canvas.0), f64::from(canvas.1));
    let photo = display.map_or(frame_size, |(width, height)| {
        let (width, height) = CropPresentation::new(now, width, height).dims;
        Size::new(f64::from(width.max(1)), f64::from(height.max(1)))
    });
    let clip = fit_footprint(room, photo);
    let image = match (pictures, display) {
        (Some(pictures), Some(_)) if same_rotation(pictures, now) => region(pictures, now, clip),
        _ => {
            let inside = fit_footprint(Size::new(clip.width, clip.height), frame_size);
            Rect::new(
                clip.x + inside.x,
                clip.y + inside.y,
                inside.width,
                inside.height,
            )
        }
    };
    let drawn_one_to_one = (image.width - frame_size.width).abs() <= SLACK
        && (image.height - frame_size.height).abs() <= SLACK;
    Framing {
        image: if drawn_one_to_one {
            // A sharp frame developed for this canvas is drawn pixel for pixel, on
            // whole pixels: any resample, even 1 %, softens the whole photo.
            Rect::new(
                (image.x + (image.width - frame_size.width) / 2.0).round(),
                (image.y + (image.height - frame_size.height) / 2.0).round(),
                frame_size.width,
                frame_size.height,
            )
        } else {
            image
        },
        clip: outward(clip),
    }
}

/// Two crops whose rects share one coordinate space: the same straighten, and not a
/// quarter turn, whose rect is taken before the turn and would need turning too.
fn same_rotation(a: &Crop, b: &Crop) -> bool {
    let turn = a.angle.rem_euclid(360.0);
    let quarter_turn = [90.0, 180.0, 270.0]
        .iter()
        .any(|quarter: &f32| (turn - quarter).abs() < 0.01);
    a.angle == b.angle && !quarter_turn
}

/// Where the region `pictures` falls when `now` fills `photo`.
fn region(pictures: &Crop, now: &Crop, photo: Rect) -> Rect {
    let span = |from: f32, to: f32| f64::from((to - from).max(f32::EPSILON));
    let (across, down) = (span(now.left, now.right), span(now.top, now.bottom));
    Rect::new(
        photo.x + f64::from(pictures.left - now.left) / across * photo.width,
        photo.y + f64::from(pictures.top - now.top) / down * photo.height,
        span(pictures.left, pictures.right) / across * photo.width,
        span(pictures.top, pictures.bottom) / down * photo.height,
    )
}

/// The smallest whole-pixel rect covering `rect`.
fn outward(rect: Rect) -> Rect {
    let (x, y) = (rect.x.floor(), rect.y.floor());
    Rect::new(x, y, rect.max_x().ceil() - x, rect.max_y().ceil() - y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAY: (u32, u32) = (6000, 4000);
    const CANVAS: (u32, u32) = (2260, 1360);

    fn square() -> Crop {
        Crop {
            left: 1.0 / 6.0,
            right: 5.0 / 6.0,
            ..Crop::IDENTITY
        }
    }

    /// The frame a crop's develop delivers for `CANVAS`, as `Source::viewport_edge`
    /// sizes it, scaled by `scale` (a drag frame is half size).
    fn developed(crop: &Crop, scale: f64) -> (u32, u32) {
        let (width, height) = CropPresentation::new(crop, DISPLAY.0, DISPLAY.1).dims;
        let fit = (f64::from(CANVAS.0) / f64::from(width))
            .min(f64::from(CANVAS.1) / f64::from(height))
            .min(1.0);
        let full = (
            (f64::from(DISPLAY.0) * fit * scale).round() as u32,
            (f64::from(DISPLAY.1) * fit * scale).round() as u32,
        );
        CropPresentation::new(crop, full.0, full.1).dims
    }

    fn aspect(rect: Rect) -> f64 {
        rect.width / rect.height
    }

    fn ratio((width, height): (u32, u32)) -> f64 {
        f64::from(width) / f64::from(height)
    }

    fn close(a: f64, b: f64, slack: f64) -> bool {
        (a - b).abs() <= slack
    }

    #[test]
    fn a_frame_for_this_canvas_is_drawn_pixel_for_pixel_on_whole_pixels() {
        let frame = developed(&square(), 1.0);
        let drawn = framing(frame, Some(&square()), &square(), Some(DISPLAY), CANVAS);
        assert_eq!(
            (drawn.image.width, drawn.image.height),
            (f64::from(frame.0), f64::from(frame.1))
        );
        assert_eq!(drawn.image.x, drawn.image.x.round());
        assert!(close(
            drawn.image.x,
            f64::from(CANVAS.0 - frame.0) / 2.0,
            1.0
        ));
        assert_eq!(drawn.image.y, 0.0);
    }

    #[test]
    fn a_half_size_drag_frame_fills_the_same_box() {
        let crop = Crop {
            angle: 3.5,
            ..Crop::IDENTITY
        };
        let sharp = framing(
            developed(&crop, 1.0),
            Some(&crop),
            &crop,
            Some(DISPLAY),
            CANVAS,
        );
        let drag = framing(
            developed(&crop, 0.5),
            Some(&crop),
            &crop,
            Some(DISPLAY),
            CANVAS,
        );
        assert!(close(drag.image.width, sharp.image.width, SLACK));
        assert!(close(drag.image.height, sharp.image.height, SLACK));
        assert_eq!(drag.clip, sharp.clip);
    }

    /// Opening the crop tool shows the whole photo; until its frame lands, the cropped
    /// frame keeps its square shape, drawn where the square sits in the whole photo.
    #[test]
    fn a_stale_cropped_frame_keeps_its_shape_and_place_when_the_tool_opens() {
        let frame = developed(&square(), 1.0);
        let drawn = framing(
            frame,
            Some(&square()),
            &Crop::IDENTITY,
            Some(DISPLAY),
            CANVAS,
        );
        let whole = framing(
            developed(&Crop::IDENTITY, 1.0),
            Some(&Crop::IDENTITY),
            &Crop::IDENTITY,
            Some(DISPLAY),
            CANVAS,
        );
        assert!(
            close(aspect(drawn.image), ratio(frame), 0.01),
            "not stretched"
        );
        assert!(close(
            drawn.image.width,
            whole.image.width * 4.0 / 6.0,
            SLACK
        ));
        assert!(close(drawn.image.height, whole.image.height, SLACK));
        assert!(close(
            drawn.image.x,
            whole.image.x + whole.image.width / 6.0,
            SLACK
        ));
        assert!(drawn.image.y >= drawn.clip.y);
        assert!(drawn.image.max_y() <= drawn.clip.max_y());
    }

    /// Done narrows the box to the crop; the whole-photo frame still up is drawn with
    /// the crop filling the box and the rest cut off, at its own aspect.
    #[test]
    fn a_stale_whole_frame_is_cut_to_the_new_crop_not_squeezed_into_it() {
        let frame = developed(&Crop::IDENTITY, 1.0);
        let drawn = framing(
            frame,
            Some(&Crop::IDENTITY),
            &square(),
            Some(DISPLAY),
            CANVAS,
        );
        let cropped = framing(
            developed(&square(), 1.0),
            Some(&square()),
            &square(),
            Some(DISPLAY),
            CANVAS,
        );
        assert!(
            close(aspect(drawn.image), ratio(frame), 0.01),
            "not squeezed"
        );
        assert!(close(
            drawn.image.width,
            cropped.image.width * 6.0 / 4.0,
            SLACK
        ));
        assert!(close(drawn.clip.width, cropped.image.width, SLACK));
        assert!(drawn.image.x < drawn.clip.x && drawn.image.max_x() > drawn.clip.max_x());
    }

    #[test]
    fn a_frame_of_unknown_crop_is_letterboxed_at_its_own_aspect() {
        let standin = (1280, 853);
        for display in [None, Some(DISPLAY)] {
            let drawn = framing(standin, None, &square(), display, CANVAS);
            assert!(close(aspect(drawn.image), ratio(standin), 0.01));
            assert!(drawn.image.x >= drawn.clip.x && drawn.image.y >= drawn.clip.y);
            assert!(drawn.image.max_x() <= drawn.clip.max_x() + 0.5);
            assert!(drawn.image.max_y() <= drawn.clip.max_y() + 0.5);
        }
    }

    #[test]
    fn a_frame_from_another_straighten_is_letterboxed_not_remapped() {
        let tilted = Crop {
            angle: 5.0,
            ..square()
        };
        let frame = developed(&square(), 1.0);
        let drawn = framing(frame, Some(&square()), &tilted, Some(DISPLAY), CANVAS);
        assert!(close(aspect(drawn.image), ratio(frame), 0.01));
        assert!(!same_rotation(
            &Crop {
                angle: 90.0,
                ..Crop::IDENTITY
            },
            &Crop {
                angle: 90.0,
                ..Crop::IDENTITY
            }
        ));
    }
}
