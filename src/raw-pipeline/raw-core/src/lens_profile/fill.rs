//! Zooms the corrected picture in just enough that no visible pixel is read
//! from outside what the sensor recorded (#6836).

use super::{apply::source, model::Calibration};
use crate::{
    image::CropRect,
    pipeline::pano::{opcode_apply::LensCorrectionScales, opcodes::ActiveAreaRect},
};

/// Below this the profile is treated as unusable for filling, not as a reason
/// to throw most of the picture away.
const MIN_SCALE: f64 = 0.5;
const BORDER_STEPS: usize = 64;
const BISECTIONS: usize = 40;

/// A zoom about `center`, a fraction of the calibration rectangle, so one value
/// serves every demosaic resolution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    scale: f64,
    center: [f64; 2],
}

impl Fill {
    /// Every output pixel keeps its place; the outermost recorded pixels repeat
    /// where the correction reaches past them.
    pub const NONE: Self = Self {
        scale: 1.0,
        center: [0.5; 2],
    };

    /// The gentlest zoom that keeps the border of `visible` (sensor pixels,
    /// like `area`) inside `area`. [`Fill::NONE`] unless the distortion model
    /// is what reaches outside.
    pub fn for_frame(
        calibration: &Calibration,
        area: ActiveAreaRect,
        visible: Option<CropRect>,
        scales: LensCorrectionScales,
    ) -> Self {
        if scales.distortion <= 0.0 || calibration.distortion.is_none() {
            return Self::NONE;
        }
        let (width, height) = (area.width as f64, area.height as f64);
        let edges = visible_edges(area, visible);
        let center = [
            (edges[0] + edges[1]) * 0.5 / width,
            (edges[2] + edges[3]) * 0.5 / height,
        ];
        let limit = [width - 1.0, height - 1.0];
        let stays_inside = |scale: f64| {
            let fill = Self { scale, center };
            border(edges).all(|point| {
                (0..3).all(|channel| {
                    let position = source(calibration, scales, fill, width, height, point, channel);
                    (0..2).all(|axis| (0.0..=limit[axis]).contains(&position[axis]))
                })
            })
        };
        if stays_inside(1.0) || !stays_inside(MIN_SCALE) {
            return Self::NONE;
        }
        let (scale, _) = (0..BISECTIONS).fold((MIN_SCALE, 1.0), |(inside, outside), _| {
            let middle = (inside + outside) * 0.5;
            if stays_inside(middle) {
                (middle, outside)
            } else {
                (inside, middle)
            }
        });
        Self { scale, center }
    }

    pub(super) fn point(self, width: f64, height: f64, point: [f64; 2]) -> [f64; 2] {
        if self == Self::NONE {
            return point;
        }
        let center = [self.center[0] * width, self.center[1] * height];
        std::array::from_fn(|axis| center[axis] + self.scale * (point[axis] - center[axis]))
    }

    /// Largest distance, in pixels of a `width x height` rectangle, between a
    /// pixel and where the zoom reads it.
    pub(super) fn reach_px(self, width: f64, height: f64) -> usize {
        let farthest = |center: f64, length: f64| center.max(1.0 - center) * length;
        let extent = farthest(self.center[0], width).max(farthest(self.center[1], height));
        ((1.0 - self.scale) * extent).ceil() as usize
    }
}

/// `[left, right, top, bottom]` of the outermost visible pixels, relative to `area`.
fn visible_edges(area: ActiveAreaRect, visible: Option<CropRect>) -> [f64; 4] {
    let whole = [0.0, area.width as f64 - 1.0, 0.0, area.height as f64 - 1.0];
    let Some(crop) = visible else {
        return whole;
    };
    let span = |start: u32, length: u32, origin: u32, last: f64| {
        let first = start as f64 - origin as f64;
        [
            first.clamp(0.0, last),
            (first + length as f64 - 1.0).clamp(0.0, last),
        ]
    };
    let [left, right] = span(crop.x, crop.w, area.left, whole[1]);
    let [top, bottom] = span(crop.y, crop.h, area.top, whole[3]);
    if left < right && top < bottom {
        [left, right, top, bottom]
    } else {
        whole
    }
}

fn border([left, right, top, bottom]: [f64; 4]) -> impl Iterator<Item = [f64; 2]> {
    (0..=BORDER_STEPS).flat_map(move |step| {
        let along = step as f64 / BORDER_STEPS as f64;
        let (x, y) = (left + (right - left) * along, top + (bottom - top) * along);
        [[x, top], [x, bottom], [left, y], [right, y]]
    })
}

#[cfg(test)]
#[path = "tests_fill.rs"]
mod tests;
