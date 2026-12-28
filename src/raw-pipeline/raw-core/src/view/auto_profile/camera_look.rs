//! Measured camera looks for bodies whose RAWs carry no embedded preview.
//!
//! Auto matches each photo to the preview inside its RAW. A body that never
//! writes one leaves nothing to match, so its photos rendered as Neutral:
//! flat, and with the scene anchor lifting every night and flash shot to
//! mid-gray. For a body listed here Auto applies a fixed tail instead, measured
//! once from RAW+JPEG pairs of that body. As with a per-photo fit, the tail owns
//! brightness: auto-exposure is off and the camera's own exposure stands.
//!
//! Every host asks [`auto_applies`] / [`auto_applies_from_bytes`] before the
//! develop, so the auto-exposure mode and the tail cannot disagree.

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::OnceLock;

use rawler::decoders::RawDecodeParams;
use rawler::rawsource::RawSource;

use super::bake::DEFAULT_LUT_SIZE;
use super::curve::ProfileCurve;
use super::lut::ColorLut;
use super::{preview_presence, toe, AutoFitOutcome};
use crate::image::RawImage;

/// Rec.709 luma weights, applied to sRGB-encoded values as the look was fitted.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// One body's rendering, relative to the AE-off Neutral display buffer.
struct CameraLook {
    make: &'static str,
    model: &'static str,
    /// Encoded output at evenly spaced encoded inputs, one per LUT node.
    tone: [f32; DEFAULT_LUT_SIZE],
    /// Distance from luma after the tone curve, relative to before.
    saturation: f32,
    /// The look baked once; every render shares it, as a fitted photo shares
    /// its cached LUT.
    baked: OnceLock<ColorLut>,
}

/// Panasonic DMC-LX2, fitted on 59 RAW+JPEG pairs and checked on 13 others:
/// mean ΔE76 against the camera JPEG 22.9 → 5.7 on the held-out photos.
#[rustfmt::skip]
const LX2_TONE: [f32; DEFAULT_LUT_SIZE] = [
    0.0000, 0.0542, 0.1038, 0.1485, 0.1900, 0.2292, 0.2665, 0.3031,
    0.3400, 0.3773, 0.4144, 0.4518, 0.4900, 0.5295, 0.5700, 0.6105,
    0.6500, 0.6884, 0.7263, 0.7635, 0.8000, 0.8388, 0.8789, 0.9146,
    0.9400, 0.9574, 0.9721, 0.9833, 0.9900, 0.9939, 0.9971, 0.9992,
    1.0000,
];

static LOOKS: [CameraLook; 1] = [CameraLook {
    make: "Panasonic",
    model: "DMC-LX2",
    tone: LX2_TONE,
    saturation: 1.24,
    baked: OnceLock::new(),
}];

impl CameraLook {
    fn for_body(make: &str, model: &str) -> Option<&'static Self> {
        LOOKS.iter().find(|look| {
            look.make.eq_ignore_ascii_case(make.trim())
                && look.model.eq_ignore_ascii_case(model.trim())
        })
    }

    fn lut(&self) -> &ColorLut {
        self.baked.get_or_init(|| self.bake())
    }

    fn bake(&self) -> ColorLut {
        let mut lut = ColorLut::identity(DEFAULT_LUT_SIZE);
        let last = (DEFAULT_LUT_SIZE - 1) as f32;
        for node in lut.data.chunks_exact_mut(3) {
            let toned = [node[0], node[1], node[2]].map(|v| self.tone[(v * last).round() as usize]);
            let luma: f32 = toned.iter().zip(LUMA).map(|(v, weight)| v * weight).sum();
            for (out, v) in node.iter_mut().zip(toned) {
                *out = (luma + (v - luma) * self.saturation).clamp(0.0, 1.0);
            }
        }
        toe::soften_black_toe(&mut lut);
        lut
    }
}

/// The Auto artifacts for a RAW whose fit ended in `outcome`: the body's
/// measured look when the RAW has no preview and the body has one. The identity
/// curve is the marker a finished Auto 2.0 fit stores beside its LUT.
pub(crate) fn artifacts(
    raw: &RawImage,
    outcome: Option<AutoFitOutcome>,
) -> Option<(ProfileCurve, ColorLut)> {
    if outcome != Some(AutoFitOutcome::NoPreview) {
        return None;
    }
    let look = CameraLook::for_body(&raw.camera_make, &raw.camera_model)?;
    Some((ProfileCurve::identity(), look.lut().clone()))
}

/// Whether Auto renders the RAW at `path` with a tail of its own: fitted to
/// the embedded preview, or the body's measured look when there is none.
pub fn auto_applies(path: &Path) -> bool {
    preview_presence::has_preview(path)
        || RawSource::new(path).is_ok_and(|source| body_has_look(&source))
}

/// Bytes mirror of [`auto_applies`].
pub fn auto_applies_from_bytes(bytes: &[u8], ext: &str) -> bool {
    preview_presence::has_preview_from_bytes(bytes, ext)
        || body_has_look(
            &RawSource::new_from_borrowed_slice(bytes).with_path(format!("rawfile.{ext}")),
        )
}

/// Reads the header only. rawler can panic on a malformed file, which here
/// means the body is unknown.
fn body_has_look(source: &RawSource<'_>) -> bool {
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        let metadata = rawler::get_decoder(source)
            .ok()?
            .raw_metadata(source, &RawDecodeParams::default())
            .ok()?;
        CameraLook::for_body(&metadata.make, &metadata.model)
    }))
    .is_ok_and(|look| look.is_some())
}

#[cfg(test)]
#[path = "camera_look_tests.rs"]
mod tests;
