//! A frame's warp onto the seam canvas, stored only over the rectangle it
//! covers (#6231). A 40-frame ring holds 40 of these at once, so keeping
//! each at full seam-canvas size cost ~485 MB for pixels that are all
//! invalid.

use crate::ingest::{PlanarImage, ValidityMask};

/// Half-open `x0..x1` × `y0..y1` rectangle in seam-canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeamRect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl SeamRect {
    const EMPTY: Self = Self {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };

    pub fn intersect(self, other: Self) -> Self {
        let (x0, y0) = (self.x0.max(other.x0), self.y0.max(other.y0));
        let (x1, y1) = (self.x1.min(other.x1), self.y1.min(other.y1));
        if x0 < x1 && y0 < y1 {
            Self { x0, y0, x1, y1 }
        } else {
            Self::EMPTY
        }
    }

    pub fn contains(self, x: u32, y: u32) -> bool {
        (self.x0..self.x1).contains(&x) && (self.y0..self.y1).contains(&y)
    }

    pub fn width(self) -> u32 {
        self.x1 - self.x0
    }

    pub fn height(self) -> u32 {
        self.y1 - self.y0
    }

    pub fn pixels(self) -> impl Iterator<Item = (u32, u32)> {
        (self.y0..self.y1).flat_map(move |y| (self.x0..self.x1).map(move |x| (x, y)))
    }
}

/// One frame's seam-canvas layer. Every pixel outside [`Self::bounds`] is
/// invalid. The bounds keep a one-pixel margin around the valid pixels,
/// so a pairwise cut cropped to two layers' shared bounds sees every
/// neighbour its gradients and border anchoring read on the full canvas.
pub struct SeamLayer {
    canvas_width: u32,
    canvas_height: u32,
    bounds: SeamRect,
    pixels: PlanarImage,
}

impl SeamLayer {
    pub fn new(warped: &PlanarImage) -> Self {
        let (w, h) = (warped.width(), warped.height());
        let valid_bounds = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| warped.validity.get(x, y))
            .fold(None, |acc: Option<SeamRect>, (x, y)| {
                Some(acc.map_or(
                    SeamRect {
                        x0: x,
                        y0: y,
                        x1: x + 1,
                        y1: y + 1,
                    },
                    |r| SeamRect {
                        x0: r.x0.min(x),
                        y0: r.y0.min(y),
                        x1: r.x1.max(x + 1),
                        y1: r.y1.max(y + 1),
                    },
                ))
            });
        let bounds = valid_bounds.map_or(SeamRect::EMPTY, |r| SeamRect {
            x0: r.x0.saturating_sub(1),
            y0: r.y0.saturating_sub(1),
            x1: (r.x1 + 1).min(w),
            y1: (r.y1 + 1).min(h),
        });
        Self {
            canvas_width: w,
            canvas_height: h,
            bounds,
            pixels: crop(warped, bounds),
        }
    }

    pub fn canvas_width(&self) -> u32 {
        self.canvas_width
    }

    pub fn canvas_height(&self) -> u32 {
        self.canvas_height
    }

    pub fn bounds(&self) -> SeamRect {
        self.bounds
    }

    pub fn valid(&self, x: u32, y: u32) -> bool {
        self.bounds.contains(x, y)
            && self
                .pixels
                .validity
                .get(x - self.bounds.x0, y - self.bounds.y0)
    }

    /// This layer's pixels over `rect`, which must lie inside
    /// [`Self::bounds`].
    pub fn region(&self, rect: SeamRect) -> PlanarImage {
        debug_assert_eq!(rect.intersect(self.bounds), rect);
        crop(
            &self.pixels,
            SeamRect {
                x0: rect.x0 - self.bounds.x0,
                y0: rect.y0 - self.bounds.y0,
                x1: rect.x1 - self.bounds.x0,
                y1: rect.y1 - self.bounds.y0,
            },
        )
    }
}

fn crop(image: &PlanarImage, rect: SeamRect) -> PlanarImage {
    let w = image.width() as usize;
    let plane = |src: &[f32]| -> Vec<f32> {
        (rect.y0..rect.y1)
            .flat_map(|y| {
                let row = y as usize * w;
                src[row + rect.x0 as usize..row + rect.x1 as usize]
                    .iter()
                    .copied()
            })
            .collect()
    };
    let mut validity = ValidityMask::new_filled(rect.width(), rect.height(), false);
    for (x, y) in rect.pixels() {
        if image.validity.get(x, y) {
            validity.set(x - rect.x0, y - rect.y0, true);
        }
    }
    PlanarImage::from_planes(
        rect.width(),
        rect.height(),
        plane(&image.r),
        plane(&image.g),
        plane(&image.b),
        validity,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer_image(w: u32, h: u32, valid: impl Fn(u32, u32) -> bool) -> PlanarImage {
        let n = (w * h) as usize;
        let ramp: Vec<f32> = (0..n).map(|i| i as f32).collect();
        let mut validity = ValidityMask::new_filled(w, h, false);
        for y in 0..h {
            for x in 0..w {
                validity.set(x, y, valid(x, y));
            }
        }
        PlanarImage::from_planes(w, h, ramp.clone(), ramp.clone(), ramp, validity)
    }

    #[test]
    fn a_layer_keeps_its_valid_pixels_and_a_one_pixel_margin() {
        let warped = layer_image(20, 10, |x, y| (5..9).contains(&x) && (3..6).contains(&y));
        let layer = SeamLayer::new(&warped);
        assert_eq!(
            layer.bounds(),
            SeamRect {
                x0: 4,
                y0: 2,
                x1: 10,
                y1: 7
            }
        );
        for y in 0..10 {
            for x in 0..20 {
                assert_eq!(layer.valid(x, y), warped.validity.get(x, y), "({x}, {y})");
            }
        }
        let region = layer.region(layer.bounds());
        assert_eq!(region.r[0], warped.r[2 * 20 + 4]);
        assert_eq!(region.g[region.pixel_count() - 1], warped.g[6 * 20 + 9]);
    }

    #[test]
    fn the_margin_stops_at_the_canvas_edge() {
        let layer = SeamLayer::new(&layer_image(8, 6, |x, _| x < 3));
        assert_eq!(
            layer.bounds(),
            SeamRect {
                x0: 0,
                y0: 0,
                x1: 4,
                y1: 6
            }
        );
    }

    #[test]
    fn a_layer_with_no_valid_pixel_is_empty() {
        let layer = SeamLayer::new(&layer_image(8, 6, |_, _| false));
        assert_eq!(layer.bounds().width(), 0);
        assert!(!layer.valid(0, 0));
        assert_eq!(layer.canvas_width(), 8);
    }
}
