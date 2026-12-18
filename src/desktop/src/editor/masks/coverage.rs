//! The tint over what the selected layer's mask covers, as the Mac's `MaskCoveragePreview`:
//! the shapes alone, before any colour range. It answers "what is selected", so it
//! shows while a layer is picked and gets out of the way while a slider or a handle is
//! held and while the original is shown.
use std::sync::Arc;

use gpui::{Context, RenderImage, Rgba, Task, Window};
use raw_core::{
    stages::local_adjustments::mask::evaluate,
    types::{Mask, MaskRaster},
};

use super::overlay::Projection;
use crate::app::{free, Browser};

const LONG_EDGE: f32 = 512.0;
const STRENGTH: f32 = 0.45;

#[derive(Clone, PartialEq)]
struct Key {
    mask: Mask,
    /// A brush layer's painted picture; the other shapes are their own geometry.
    picture: Option<Arc<MaskRaster>>,
    projection: Projection,
    size: (u32, u32),
    tint: [u8; 3],
}

#[derive(Default)]
pub struct Coverage {
    shown: Option<(Key, Arc<RenderImage>)>,
    asked: Option<(Key, Task<()>)>,
}

impl Coverage {
    pub(super) fn release(&mut self) -> Option<Arc<RenderImage>> {
        self.asked = None;
        self.shown.take().map(|(_, image)| image)
    }
}

fn sized(width: f32, height: f32) -> (u32, u32) {
    let scale = (LONG_EDGE / width.max(height)).min(1.0);
    let edge = |length: f32| (length * scale).round().max(1.0) as u32;
    (edge(width), edge(height))
}

/// BGRA rows with straight alpha: the tint everywhere, as opaque as the mask is strong.
/// A point of the shown photo that falls outside the whole photo is clear.
fn tinted(key: &Key) -> Vec<u8> {
    let (width, height) = key.size;
    let [red, green, blue] = key.tint;
    let along = |at: u32, length: u32| at as f32 / (length.max(2) - 1) as f32;
    (0..height)
        .flat_map(|row| (0..width).map(move |column| (column, row)))
        .flat_map(|(column, row)| {
            let weight = key
                .projection
                .to_photo((along(column, width), along(row, height)))
                .filter(|at| (0.0..=1.0).contains(&at.x) && (0.0..=1.0).contains(&at.y))
                .map_or(0.0, |at| {
                    evaluate(&key.mask, key.picture.as_deref(), at.x, at.y)
                });
            let alpha = if weight.is_finite() {
                (weight.clamp(0.0, 1.0) * STRENGTH * 255.0).round() as u8
            } else {
                0
            };
            [blue, green, red, alpha]
        })
        .collect()
}

impl Browser {
    fn mask_coverage_key(&self) -> Option<Key> {
        let editor = self.editor.as_ref().filter(|editor| editor.masking())?;
        let held = editor
            .masks
            .held
            .is_some_and(|slide| !matches!(slide, super::Slide::Tip(_)))
            || editor.masks.grabbed.is_some();
        if held || editor.showing_original() {
            return None;
        }
        let mask = editor.selected_mask()?.1.mask.clone();
        let picture = match &mask {
            Mask::Brush { dabs, .. } => editor.masks.brushes.picture(dabs),
            _ => None,
        };
        let (projection, frame) = self.mask_projection()?;
        let tint = Rgba::from(self.theme.active);
        let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(Key {
            mask,
            picture,
            projection,
            size: sized(f32::from(frame.size.width), f32::from(frame.size.height)),
            tint: [byte(tint.r), byte(tint.g), byte(tint.b)],
        })
    }

    /// The tint to draw over the photo's frame, asked for anew when the mask, the crop
    /// or the frame's shape has left the one held.
    pub(in crate::editor) fn mask_coverage(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let key = self.mask_coverage_key();
        let editor = self.editor.as_mut()?;
        let coverage = &mut editor.masks.coverage;
        let Some(key) = key else {
            if !editor.masks.open {
                free(window, coverage.release());
            }
            return None;
        };
        if let Some((_, image)) = coverage.shown.as_ref().filter(|(shown, _)| *shown == key) {
            return Some(image.clone());
        }
        // A stroke changes the mask on every pointer move: the tint in hand stays up, and
        // the one being painted finishes, rather than each move starting over unseen.
        let painted = |mask: &Mask| matches!(mask, Mask::Brush { .. });
        let stale = coverage
            .shown
            .as_ref()
            .filter(|(shown, _)| painted(&shown.mask) && painted(&key.mask))
            .map(|(_, image)| image.clone());
        if coverage
            .asked
            .as_ref()
            .is_some_and(|(asked, _)| *asked == key || stale.is_some())
        {
            return stale;
        }
        let wanted = key.clone();
        let painting = cx.spawn_in(window, async move |this, cx| {
            let (key, bgra) = cx
                .background_executor()
                .spawn(async move {
                    let bgra = tinted(&wanted);
                    (wanted, bgra)
                })
                .await;
            let image = image::RgbaImage::from_raw(key.size.0, key.size.1, bgra)
                .map(|buffer| Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])));
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(editor) = this.editor.as_mut() else {
                    return;
                };
                let coverage = &mut editor.masks.coverage;
                if !coverage
                    .asked
                    .as_ref()
                    .is_some_and(|(asked, _)| *asked == key)
                {
                    return;
                }
                coverage.asked = None;
                let previous = coverage.shown.take().map(|(_, image)| image);
                coverage.shown = image.map(|image| (key, image));
                free(window, previous);
                cx.notify();
            });
        });
        coverage.asked = Some((key, painting));
        stale
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_core::types::{adjustment::AdjustmentModel, Point2};

    #[test]
    fn the_tint_is_as_opaque_as_the_mask_is_strong() {
        let key = Key {
            mask: Mask::Linear {
                start: Point2::new(0.25, 0.5),
                end: Point2::new(0.75, 0.5),
                feather: 0.0,
            },
            picture: None,
            projection: Projection::new(&AdjustmentModel::default(), (400, 200)).unwrap(),
            size: sized(400.0, 200.0),
            tint: [200, 40, 30],
        };
        assert_eq!(key.size, (400, 200));
        let bgra = tinted(&key);
        let pixel = |column: usize| &bgra[(100 * 400 + column) * 4..][..4];
        assert_eq!(pixel(10), [30, 40, 200, 0]);
        assert_eq!(pixel(390), [30, 40, 200, (STRENGTH * 255.0).round() as u8]);
        assert_eq!(sized(4000.0, 1000.0), (512, 128));
    }
}
