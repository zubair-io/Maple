//! The per-call geometry every zoom transition resolves against.

use super::geometry::{Insets, Point, Size};
use super::mapping::CanvasMath;
use super::zoom::{MAX_PIXEL_SCALE, MIN_FIT_FRACTION};
use super::zoom_rules::max_zoom;

/// Smallest accepted points→pixels factor; keeps every division finite.
const MIN_DISPLAY_SCALE: f64 = 0.001;

/// Fill never asks for more than this multiple of fit (or `MAX_PIXEL_SCALE`,
/// whichever is larger): only a sliver image has fill ≫ fit.
const MAX_FILL_OVER_FIT: f64 = 8.0;

/// The live viewport (points), the trustworthy image extent (oriented source
/// pixels, `ZERO` until known), the points→real-pixels factor and the insets
/// the host's chrome covers. Built fresh for every transition so the math
/// always sees the current viewport.
///
/// The image is drawn across the whole viewport, but fit, fill, the
/// re-centring "home" position and the pan range all resolve against the
/// VISIBLE area — the viewport minus the insets — so the photo settles
/// centred in what the user can actually see.
///
/// A host whose chrome floats over a photo fitted beneath it (the phone
/// editor, which fits where Preview does, #6613) names the area the chrome
/// actually leaves visible as the pan area. The photo may then be panned and
/// rest anywhere it covers or sits inside that area, at any scale down to the
/// zoom-out floor, as well as at its fitted home.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasZoomContext {
    viewport_points: Size,
    native_image_size: Size,
    display_scale: f64,
    insets: Insets,
    pan_insets: Option<Insets>,
}

impl CanvasZoomContext {
    /// Non-finite or negative sizes become `ZERO`; `display_scale` is raised
    /// to at least `0.001`, and a non-finite one becomes `1`.
    #[must_use]
    pub fn new(viewport_points: Size, native_image_size: Size, display_scale: f64) -> Self {
        Self {
            viewport_points: viewport_points.sanitized_extent(),
            native_image_size: native_image_size.sanitized_extent(),
            display_scale: if display_scale.is_finite() {
                display_scale.max(MIN_DISPLAY_SCALE)
            } else {
                1.0
            },
            insets: Insets::ZERO,
            pan_insets: None,
        }
    }

    /// The same geometry with `insets` of the viewport covered by chrome,
    /// sanitized against the viewport (`Insets::sanitized_within`).
    #[must_use]
    pub fn with_insets(self, insets: Insets) -> Self {
        Self {
            insets: insets.sanitized_within(self.viewport_points),
            ..self
        }
    }

    /// The same geometry with the pan area: `insets` of the viewport the
    /// chrome leaves visible, sanitized like `with_insets`.
    #[must_use]
    pub fn with_pan_insets(self, insets: Insets) -> Self {
        Self {
            pan_insets: Some(insets.sanitized_within(self.viewport_points)),
            ..self
        }
    }

    #[must_use]
    pub fn viewport_points(&self) -> Size {
        self.viewport_points
    }

    #[must_use]
    pub fn native_image_size(&self) -> Size {
        self.native_image_size
    }

    #[must_use]
    pub fn display_scale(&self) -> f64 {
        self.display_scale
    }

    #[must_use]
    pub fn insets(&self) -> Insets {
        self.insets
    }

    /// The pan area's insets, when the host names one apart from the fit
    /// area.
    #[must_use]
    pub fn pan_insets(&self) -> Option<Insets> {
        self.pan_insets
    }

    /// The part of the viewport the chrome leaves uncovered, in points.
    #[must_use]
    pub fn visible_points(&self) -> Size {
        Size::new(
            self.viewport_points.width - self.insets.left - self.insets.right,
            self.viewport_points.height - self.insets.top - self.insets.bottom,
        )
    }

    /// Centre of the visible area, in viewport points.
    #[must_use]
    pub fn visible_centre(&self) -> Point {
        Point::new(
            self.insets.left + self.visible_points().width / 2.0,
            self.insets.top + self.visible_points().height / 2.0,
        )
    }

    /// The pan that centres the image in the visible area: the offset of the
    /// visible centre from the viewport centre. Fit, fill and every
    /// re-centring zoom land here.
    #[must_use]
    pub fn home_pan(&self) -> Size {
        Size::new(
            (self.insets.left - self.insets.right) / 2.0,
            (self.insets.top - self.insets.bottom) / 2.0,
        )
    }

    /// The viewport in real screen pixels — what the render pipeline targets.
    #[must_use]
    pub fn viewport_px(&self) -> Size {
        Size::new(
            self.viewport_points.width * self.display_scale,
            self.viewport_points.height * self.display_scale,
        )
    }

    /// The mapping snapshot at a user-intent scale and pan, over the whole
    /// viewport. Fit (`0`) resolves to the visible-area fit first, so the
    /// snapshot draws the image at the size the zoom model means.
    #[must_use]
    pub fn canvas_math(&self, pixel_scale: f64, pan_offset: Size) -> CanvasMath {
        CanvasMath::new(
            self.viewport_px(),
            self.native_image_size,
            self.effective_scale(pixel_scale),
            pan_offset,
            self.display_scale,
        )
    }

    /// The visible area as a mapping snapshot, for the fit and fill scales.
    fn visible_math(&self) -> CanvasMath {
        let visible = self.visible_points();
        CanvasMath::new(
            Size::new(
                visible.width * self.display_scale,
                visible.height * self.display_scale,
            ),
            self.native_image_size,
            0.0,
            Size::ZERO,
            self.display_scale,
        )
    }

    /// Real pixels per image pixel at which the image fits the visible area;
    /// `1` while the image or viewport is unknown.
    #[must_use]
    pub fn fit_scale(&self) -> f64 {
        self.visible_math().fit_pixel_scale()
    }

    /// The scale at which the image covers the visible area, capped at
    /// `MAX_PIXEL_SCALE` or `MAX_FILL_OVER_FIT ×` fit, whichever is larger: a
    /// sliver image would otherwise ask for an unbounded zoom, while a tiny
    /// image or crop that already fits above `MAX_PIXEL_SCALE` keeps a fill
    /// that really covers the visible area.
    #[must_use]
    pub fn fill_scale(&self) -> f64 {
        let fit = self.fit_scale();
        self.visible_math()
            .fill_pixel_scale()
            .min(MAX_PIXEL_SCALE.max(fit * MAX_FILL_OVER_FIT))
    }

    /// The zoom-in cap: `max_zoom(fit, fill)` — `MAX_PIXEL_SCALE` unless fit
    /// or fill already exceeds it. Never below `min_scale`.
    #[must_use]
    pub fn max_scale(&self) -> f64 {
        max_zoom(self.fit_scale(), self.fill_scale())
    }

    /// True once both the image extent and the viewport are positive, so fit,
    /// fill and the cap describe the real image rather than fallbacks.
    #[must_use]
    pub fn geometry_known(&self) -> bool {
        self.viewport_points.width > 0.0
            && self.viewport_points.height > 0.0
            && self.display_frame_in_points(0.0).is_some()
    }

    /// The zoom-out floor: `fit × MIN_FIT_FRACTION`.
    #[must_use]
    pub fn min_scale(&self) -> f64 {
        self.fit_scale() * MIN_FIT_FRACTION
    }

    /// `pixel_scale` with `0 == fit` resolved (and a non-finite or negative
    /// scale read as fit).
    #[must_use]
    pub fn effective_scale(&self, pixel_scale: f64) -> f64 {
        if pixel_scale.is_finite() && pixel_scale > 0.0 {
            pixel_scale
        } else {
            self.fit_scale()
        }
    }

    /// The image's on-screen frame in points; `None` until the size is known.
    #[must_use]
    pub fn display_frame_in_points(&self, pixel_scale: f64) -> Option<Size> {
        self.canvas_math(pixel_scale, Size::ZERO)
            .display_frame_in_points()
    }

    /// Largest pan per axis (points) away from `home_pan` that keeps the
    /// image covering the visible area: zero on an axis where the image does
    /// not overflow it, so the image stays centred there (the letterbox
    /// axis, and every axis below fit). With a pan area, the farthest the
    /// resting range reaches from home.
    #[must_use]
    pub fn max_pan_offset(&self, pixel_scale: f64) -> Size {
        let range = self.rest_range(pixel_scale);
        let home = self.home_pan();
        Size::new(
            (range.hi.width - home.width).max(home.width - range.lo.width),
            (range.hi.height - home.height).max(home.height - range.lo.height),
        )
    }

    /// The resting pan range: `pan` clamped into `home_pan ± max_pan_offset`
    /// per axis (with a pan area, into its resting range); a NaN component
    /// becomes the home position.
    #[must_use]
    pub fn clamped_pan(&self, pan: Size, pixel_scale: f64) -> Size {
        self.pan_within(pan, self.rest_range(pixel_scale), Size::ZERO)
    }

    /// The live-pinch pan range, which is continuous across fit: per axis the
    /// image either covers the visible area (larger than it) or stays inside
    /// it (smaller), so `home_pan ± |frame − visible| / 2`. At the size where
    /// the two meet the range is the home position from both sides, so a
    /// pinch crossing fit never jumps, and below fit the image may sit
    /// anywhere in the visible area — wherever the fingers put it.
    #[must_use]
    pub fn pinch_clamped_pan(&self, pan: Size, pixel_scale: f64) -> Size {
        self.pan_within(pan, self.pinch_range(pixel_scale), Size::ZERO)
    }

    /// `clamped_pan`, widened toward a drag's `base` pan where that lies
    /// outside the range (the frame an interrupted settle was showing): the
    /// drag starts exactly there and can move the photo back in, never
    /// further out.
    #[must_use]
    pub fn clamped_pan_from(&self, pan: Size, pixel_scale: f64, base: Size) -> Size {
        let excess = difference(base, self.clamped_pan(base, pixel_scale));
        self.pan_within(pan, self.rest_range(pixel_scale), excess)
    }

    /// `pinch_clamped_pan`, widened the same way toward the pinch's start
    /// pan where that lies outside its own range at the start scale.
    #[must_use]
    pub fn pinch_clamped_pan_from(
        &self,
        pan: Size,
        pixel_scale: f64,
        start_pan: Size,
        start_scale: f64,
    ) -> Size {
        let excess = difference(start_pan, self.pinch_clamped_pan(start_pan, start_scale));
        self.pan_within(pan, self.pinch_range(pixel_scale), excess)
    }

    /// Where the image may rest at `pixel_scale`: covering the visible area
    /// on an axis it overflows, centred elsewhere — or, with a pan area,
    /// anywhere it covers or sits inside that area.
    fn rest_range(&self, pixel_scale: f64) -> PanRange {
        if let Some(pan_insets) = self.pan_insets {
            return self.free_range(pan_insets, pixel_scale);
        }
        let overflow = self.visible_overflow(pixel_scale);
        PanRange::around(
            self.home_pan(),
            Size::new(overflow.width.max(0.0), overflow.height.max(0.0)),
        )
    }

    fn pinch_range(&self, pixel_scale: f64) -> PanRange {
        if let Some(pan_insets) = self.pan_insets {
            return self.free_range(pan_insets, pixel_scale);
        }
        let overflow = self.visible_overflow(pixel_scale);
        PanRange::around(
            self.home_pan(),
            Size::new(overflow.width.abs(), overflow.height.abs()),
        )
    }

    /// Per axis the image covers the pan area (larger than it) or sits inside
    /// it (smaller), widened to include the fitted home position.
    fn free_range(&self, pan_insets: Insets, pixel_scale: f64) -> PanRange {
        let home = self.home_pan();
        let Some(frame) = self.display_frame_in_points(pixel_scale) else {
            return PanRange::around(home, Size::ZERO);
        };
        let axis = |extent: f64, viewport: f64, lead: f64, trail: f64, home: f64| {
            let centre = (lead - trail) / 2.0;
            let reach = (extent - (viewport - lead - trail)).abs() / 2.0;
            ((centre - reach).min(home), (centre + reach).max(home))
        };
        let (left, right) = axis(
            frame.width,
            self.viewport_points.width,
            pan_insets.left,
            pan_insets.right,
            home.width,
        );
        let (top, bottom) = axis(
            frame.height,
            self.viewport_points.height,
            pan_insets.top,
            pan_insets.bottom,
            home.height,
        );
        PanRange {
            lo: Size::new(left, top),
            hi: Size::new(right, bottom),
        }
    }

    /// Half of `display frame − visible area` per axis (points), negative
    /// where the image is smaller; zero while the frame is unknown.
    fn visible_overflow(&self, pixel_scale: f64) -> Size {
        let visible = self.visible_points();
        self.display_frame_in_points(pixel_scale)
            .map_or(Size::ZERO, |frame| {
                Size::new(
                    (frame.width - visible.width) / 2.0,
                    (frame.height - visible.height) / 2.0,
                )
            })
    }

    /// `pan` within `range`, the bound on `excess`'s side pushed out by it; a
    /// NaN component becomes the home position.
    fn pan_within(&self, pan: Size, range: PanRange, excess: Size) -> Size {
        let home = self.home_pan();
        Size::new(
            clamp_widened(
                pan.width,
                range.lo.width,
                range.hi.width,
                excess.width,
                home.width,
            ),
            clamp_widened(
                pan.height,
                range.lo.height,
                range.hi.height,
                excess.height,
                home.height,
            ),
        )
    }
}

/// A per-axis pan interval, in the pan offset's own terms.
#[derive(Clone, Copy, Debug)]
struct PanRange {
    lo: Size,
    hi: Size,
}

impl PanRange {
    fn around(centre: Size, reach: Size) -> Self {
        Self {
            lo: Size::new(centre.width - reach.width, centre.height - reach.height),
            hi: Size::new(centre.width + reach.width, centre.height + reach.height),
        }
    }
}

fn difference(a: Size, b: Size) -> Size {
    Size::new(a.width - b.width, a.height - b.height)
}

/// `value` within `lo…hi`, the bound on `excess`'s side pushed out by it; NaN
/// becomes `home`.
fn clamp_widened(value: f64, lo: f64, hi: f64, excess: f64, home: f64) -> f64 {
    if value.is_nan() {
        home
    } else {
        let excess = if excess.is_finite() { excess } else { 0.0 };
        value.max(lo + excess.min(0.0)).min(hi + excess.max(0.0))
    }
}

#[cfg(test)]
#[path = "zoom_pan_area_tests.rs"]
mod pan_area_tests;
