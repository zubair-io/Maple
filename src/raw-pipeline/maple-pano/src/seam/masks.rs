//! Orchestrates the graph-cut seam computation (#1179): builds a cheap
//! downsampled "seam canvas", warps every frame onto it once, runs the
//! n-way label solve ([`super::labels`]), and exposes the result as
//! [`SeamMasks`] — per-frame weight planes the full-resolution composite
//! paths sample from by bilinear upsampling.
//!
//! # Why a separate low-resolution pass
//!
//! The memory-bounded tiled composite (`composite::composite_tiled`)
//! reads one frame's tap rows at a time (#1254, #5554). Content-aware
//! seam finding needs at least two overlapping frames' pixels together,
//! so it can't run inside that per-strip, per-frame streaming loop
//! without breaking the memory bound.
//!
//! The fix both this crate's tiled architecture and the ticket's own
//! scope ("graph-cut seams on downsampled overlaps, <= ~2MP") point at:
//! do the content-aware work **once**, at a resolution cheap enough that
//! holding every frame's warped layer at once is fine, then hand the
//! full-resolution pass a lookup it can sample per pixel instead of
//! per-frame pixel data. [`SeamMasks::weight`] is that lookup — it keeps
//! only `k` seam-canvas-sized planes resident (a few MB total even at
//! `k` = 21), never a full-canvas-sized mask per frame.
//!
//! [`CanvasSpec::downscaled`] builds the seam canvas: same projection and
//! covered angular window as the real canvas, just fewer pixels, so a
//! seam-canvas pixel and a full-canvas pixel differ only by a fixed
//! linear scale — no re-projection needed to map between them (see
//! [`SeamMasks::weight`]).

use crate::camera::Camera;
use crate::canvas::CanvasSpec;
use crate::error::PanoError;
use crate::frame_store::{FrameRows, InMemory};
use crate::gain::FramePhotometry;
use crate::ingest::PlanarImage;
use crate::local_align::LocalCorrection;
use crate::warp::warp_stored_to_canvas;

use super::constraints::{self, SeamConstraint, SeamConstraintError};
use super::labels;
use super::layer::SeamLayer;

/// Total pixel cap for the seam canvas ("downsampled overlaps, <= ~2MP"
/// per the ticket). The cap bounds the *whole* seam canvas, of which any
/// one pairwise overlap is a fraction, so 1MP keeps every real pairwise
/// BK graph well under the ~2MP ticket figure with headroom — measured
/// down from an initial 4MP after a real 6-frame pano_01 overlap's BK
/// solve took minutes; smaller graphs need fewer augmenting paths, which
/// [`crate::seam::pairwise`] bounds per cut.
pub const SEAM_CANVAS_MAX_PX: usize = 1_000_000;

/// Feather radius in seam-canvas pixels applied to the hard label masks
/// before upsampling — the "one blend-band feather" the ticket calls
/// for, so the seam isn't a one-pixel knife edge in the final composite.
pub const FEATHER_RADIUS_PX: u32 = 3;

/// Per-frame graph-cut seam weights, computed once at [`SEAM_CANVAS_MAX_PX`]
/// resolution and sampled (bilinearly) at full-canvas coordinates on
/// demand. See the module doc for why this indirection exists.
pub struct SeamMasks {
    seam_width: u32,
    seam_height: u32,
    /// `masks[i]` is frame `i`'s feathered weight plane, kept only over the
    /// rectangle where it is non-zero (#6057).
    masks: Vec<CroppedPlane>,
    /// Full-canvas-pixel -> seam-canvas-pixel scale (see module doc:
    /// `downscaled` keeps the same angular window, so this is a fixed
    /// ratio, not a reprojection).
    scale_x: f64,
    scale_y: f64,
}

impl SeamMasks {
    /// Frame `i`'s blend weight at full-canvas continuous pixel
    /// `(fx, fy)`. `0.0` for an out-of-range frame index or a position
    /// that maps entirely off the seam canvas.
    pub fn weight(&self, i: usize, fx: f64, fy: f64) -> f32 {
        let Some(plane) = self.masks.get(i) else {
            return 0.0;
        };
        sample_bilinear(
            plane,
            self.seam_width,
            self.seam_height,
            fx * self.scale_x,
            fy * self.scale_y,
        )
    }
}

/// A `w * h` plane stored only over `x0..x0 + width` × `y0..y0 + height`;
/// every pixel outside reads `0.0`, as it did in the dense plane.
struct CroppedPlane {
    x0: usize,
    y0: usize,
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl CroppedPlane {
    fn new(dense: &[f32], w: usize) -> Self {
        let nonzero_rows = dense
            .chunks_exact(w)
            .enumerate()
            .filter(|(_, row)| row.iter().any(|&v| v != 0.0))
            .map(|(y, _)| y);
        let Some((y0, y1)) = nonzero_rows.fold(None, |span: Option<(usize, usize)>, y| {
            Some(span.map_or((y, y + 1), |(a, _)| (a, y + 1)))
        }) else {
            return Self {
                x0: 0,
                y0: 0,
                width: 0,
                height: 0,
                values: Vec::new(),
            };
        };
        let (x0, x1) = dense[y0 * w..y1 * w]
            .chunks_exact(w)
            .filter_map(|row| {
                let first = row.iter().position(|&v| v != 0.0)?;
                let last = row.iter().rposition(|&v| v != 0.0)?;
                Some((first, last + 1))
            })
            .fold((usize::MAX, 0), |(a, b), (c, d)| (a.min(c), b.max(d)));
        let values = (y0..y1)
            .flat_map(|y| dense[y * w + x0..y * w + x1].iter().copied())
            .collect();
        Self {
            x0,
            y0,
            width: x1 - x0,
            height: y1 - y0,
            values,
        }
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        let (cx, cy) = (x.wrapping_sub(self.x0), y.wrapping_sub(self.y0));
        if cx < self.width && cy < self.height {
            self.values[cy * self.width + cx]
        } else {
            0.0
        }
    }
}

/// Bilinear sample of a row-major `w * h` plane at continuous pixel
/// coordinates, clamped to the plane's bounds (no extrapolation past the
/// border — the seam canvas has no validity concept once masks are
/// built, so clamping is the correct "nearest sensible answer").
fn sample_bilinear(plane: &CroppedPlane, w: u32, h: u32, x: f64, y: f64) -> f32 {
    if w == 0 || h == 0 {
        return 0.0;
    }
    let x = (x - 0.5).clamp(0.0, w as f64 - 1.0);
    let y = (y - 0.5).clamp(0.0, h as f64 - 1.0);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w as usize - 1);
    let y1 = (y0 + 1).min(h as usize - 1);
    let tx = (x - x0 as f64) as f32;
    let ty = (y - y0 as f64) as f32;
    let at = |xx: usize, yy: usize| plane.at(xx, yy);
    let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
    let bot = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
    top * (1.0 - ty) + bot * ty
}

/// Shared tail: rasterize the user constraints, run the n-way label solve
/// over already-warped seam-canvas layers, feather, and package as
/// [`SeamMasks`]. `None` when a pairwise cut hit its iteration bound and no
/// constraint forbids the caller's Voronoi fallback.
fn finish(
    layers: Vec<SeamLayer>,
    seam_canvas: &CanvasSpec,
    full_canvas: &CanvasSpec,
    seam_constraints: &[SeamConstraint],
    checkpoint: &mut dyn FnMut() -> Result<(), PanoError>,
) -> Result<Option<SeamMasks>, PanoError> {
    let (sw, sh) = (seam_canvas.width, seam_canvas.height);
    let scale_x = sw as f64 / full_canvas.width as f64;
    let scale_y = sh as f64 / full_canvas.height as f64;
    let pins = constraints::rasterize(seam_constraints, &layers, scale_x, scale_y)?;
    let Some(labels) = labels::compute_labels(&layers, &pins, checkpoint)? else {
        return if seam_constraints.is_empty() {
            Ok(None)
        } else {
            Err(SeamConstraintError::Unsolved.into())
        };
    };
    let mut masks = labels::labels_to_masks(&labels, layers.len());
    labels::feather_masks(&mut masks, sw, sh, FEATHER_RADIUS_PX);
    let masks = masks
        .iter()
        .map(|dense| CroppedPlane::new(dense, sw as usize))
        .collect();
    Ok(Some(SeamMasks {
        seam_width: sw,
        seam_height: sh,
        masks,
        scale_x,
        scale_y,
    }))
}

/// Build [`SeamMasks`] by warping each source frame of `frames` onto the
/// (small) seam canvas from the source rows each canvas strip taps (#5566)
/// — a canvas cheap enough to hold every frame's result at once.
/// `checkpoint` runs before each frame's warp and each pairwise cut, so
/// the caller can cancel between them.
pub fn build_from_rows(
    frames: &dyn FrameRows,
    cameras: &[Camera],
    photometry: &[FramePhotometry],
    local_corrections: &[Option<LocalCorrection>],
    full_canvas: &CanvasSpec,
    seam_constraints: &[SeamConstraint],
    checkpoint: &mut dyn FnMut() -> Result<(), PanoError>,
) -> Result<Option<SeamMasks>, PanoError> {
    let count = frames.frame_count();
    if count != cameras.len() || count != photometry.len() {
        return Err(PanoError::InvalidOptions(format!(
            "seam::masks::build_from_rows: {count} frames, {} cameras, {} photometry",
            cameras.len(),
            photometry.len(),
        )));
    }
    if !local_corrections.is_empty() && local_corrections.len() != count {
        return Err(PanoError::InvalidOptions(format!(
            "seam::masks::build_from_rows: {} local corrections vs {count} frames (pass an empty slice to skip alignment)",
            local_corrections.len(),
        )));
    }
    constraints::validate(seam_constraints, count, full_canvas)?;
    let seam_canvas = full_canvas.downscaled(SEAM_CANVAS_MAX_PX);
    let layers = cameras
        .iter()
        .enumerate()
        .map(|(i, cam)| {
            checkpoint()?;
            let la = local_corrections.get(i).and_then(|o| o.as_ref());
            let gain = photometry.get(i).copied().unwrap_or_default();
            warp_stored_to_canvas(frames, i, cam, &seam_canvas, gain, la)
                .map(|warped| SeamLayer::new(&warped))
        })
        .collect::<Result<Vec<_>, PanoError>>()?;
    finish(
        layers,
        &seam_canvas,
        full_canvas,
        seam_constraints,
        checkpoint,
    )
}

/// [`build_from_rows`] over frames already in memory (tests, and callers
/// that decoded for another purpose and kept the pixels). Mismatched
/// counts are a caller bug here, so they panic.
pub fn build_from_frames(
    frames: &[PlanarImage],
    cameras: &[Camera],
    photometry: &[FramePhotometry],
    local_corrections: &[Option<LocalCorrection>],
    full_canvas: &CanvasSpec,
    seam_constraints: &[SeamConstraint],
) -> Result<Option<SeamMasks>, PanoError> {
    assert_eq!(
        frames.len(),
        cameras.len(),
        "seam::masks::build_from_frames: frame/camera count mismatch"
    );
    assert_eq!(
        frames.len(),
        photometry.len(),
        "seam::masks::build_from_frames: frame/gain count mismatch"
    );
    assert!(
        local_corrections.is_empty() || local_corrections.len() == frames.len(),
        "seam::masks::build_from_frames: {} local corrections vs {} frames (pass an empty slice to skip alignment)",
        local_corrections.len(),
        frames.len()
    );
    build_from_rows(
        &InMemory(frames),
        cameras,
        photometry,
        local_corrections,
        full_canvas,
        seam_constraints,
        &mut || Ok(()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::ValidityMask;
    use crate::math::Vec3;
    use crate::prng::SplitMix64;
    use crate::render::{build_camera_set, CameraSetOptions, Pattern};

    /// A cropped plane samples exactly like the dense plane it came from,
    /// inside its rectangle, outside it, and past the canvas border.
    #[test]
    fn cropped_planes_sample_like_dense_ones() {
        let (w, h) = (23usize, 17usize);
        let mut dense = vec![0.0_f32; w * h];
        for y in 4..11 {
            for x in 6..15 {
                dense[y * w + x] = ((x * 3 + y * 5) % 7) as f32 / 7.0;
            }
        }
        let cropped = CroppedPlane::new(&dense, w);
        assert!(
            cropped.width <= 9 && cropped.height <= 7,
            "cropped to the non-zero block"
        );
        let full = CroppedPlane {
            x0: 0,
            y0: 0,
            width: w,
            height: h,
            values: dense.clone(),
        };
        let empty = CroppedPlane::new(&vec![0.0; w * h], w);
        for yi in -8..(4 * h as i32 + 8) {
            for xi in -8..(4 * w as i32 + 8) {
                let (x, y) = (xi as f64 * 0.25, yi as f64 * 0.25);
                let want = sample_bilinear(&full, w as u32, h as u32, x, y);
                let got = sample_bilinear(&cropped, w as u32, h as u32, x, y);
                assert_eq!(got.to_bits(), want.to_bits(), "({x}, {y})");
                assert_eq!(sample_bilinear(&empty, w as u32, h as u32, x, y), 0.0);
            }
        }
    }

    fn ring_cameras(count: u32) -> Vec<Camera> {
        let opts = CameraSetOptions {
            count,
            pattern: Pattern::Ring { full: false },
            fov_deg: 60.0,
            overlap: 0.4,
            pitch_deg: 0.0,
            jitter_deg: 0.0,
            k1: 0.0,
            k2: 0.0,
            width: 48,
            height: 36,
        };
        build_camera_set(&opts, &mut SplitMix64::new(11))
            .expect("valid ring")
            .iter()
            .map(|c| c.to_camera())
            .collect()
    }

    fn scene(dir: Vec3) -> [f32; 3] {
        let v = (0.5 + 0.3 * (2.0 * dir.x).sin()) as f32;
        [v, v * 0.9, v * 0.8]
    }

    fn frame_from_scene(cam: &Camera) -> PlanarImage {
        let (w, h) = (cam.width, cam.height);
        let n = (w as usize) * (h as usize);
        let (mut r, mut g, mut b) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        for y in 0..h {
            for x in 0..w {
                let d = cam
                    .pixel_to_world_dir(x as f64 + 0.5, y as f64 + 0.5)
                    .expect("invertible");
                let s = scene(d);
                let i = (y * w + x) as usize;
                r[i] = s[0];
                g[i] = s[1];
                b[i] = s[2];
            }
        }
        PlanarImage::from_planes(w, h, r, g, b, ValidityMask::new_filled(w, h, true))
    }

    #[test]
    fn weights_sum_to_roughly_one_where_any_frame_is_covered() {
        let cams = ring_cameras(3);
        let frames: Vec<PlanarImage> = cams.iter().map(frame_from_scene).collect();
        let canvas = crate::canvas::auto_canvas(&cams, &crate::canvas::CanvasOptions::default())
            .expect("canvas");
        let photometry = vec![FramePhotometry::IDENTITY; cams.len()];
        let no_lc: Vec<Option<LocalCorrection>> = vec![None; cams.len()];
        let seam = build_from_frames(&frames, &cams, &photometry, &no_lc, &canvas, &[])
            .expect("seam")
            .expect("solved seam");

        // Sample a grid of full-canvas points. Total weight across frames
        // must never exceed ~1 (feathering only softens a boundary, never
        // creates over-coverage), and well inside a single frame's
        // footprint (away from any seam or validity edge) it should sit
        // close to 1.0 — the un-feathered plateau of that frame's mask.
        let mut max_total_seen = 0.0_f32;
        for y in (0..canvas.height).step_by(5) {
            for x in (0..canvas.width).step_by(5) {
                let total: f32 = (0..cams.len())
                    .map(|i| seam.weight(i, x as f64 + 0.5, y as f64 + 0.5))
                    .sum();
                max_total_seen = max_total_seen.max(total);
                assert!(
                    total <= 1.05,
                    "total weight {total} at ({x},{y}) exceeds partition-of-unity"
                );
            }
        }
        assert!(
            max_total_seen > 0.9,
            "expected at least one sample deep inside a frame's footprint \
             (total weight near 1.0), max seen was {max_total_seen}"
        );
    }

    /// A `local_corrections` slice that is neither empty nor exactly
    /// per-frame must be rejected explicitly, not silently truncated by
    /// `.get(i)` inside the warp loop (which would leave later frames'
    /// alignment corrections quietly dropped). The mismatch is caught
    /// before any frame is read.
    #[test]
    fn build_from_rows_rejects_mismatched_local_corrections() {
        let cams = ring_cameras(2);
        let frames: Vec<PlanarImage> = cams.iter().map(frame_from_scene).collect();
        let photometry = vec![FramePhotometry::IDENTITY; cams.len()];
        let canvas = crate::canvas::auto_canvas(&cams, &crate::canvas::CanvasOptions::default())
            .expect("canvas");
        // One entry for two frames: neither empty nor exactly per-frame.
        let short_lc: Vec<Option<LocalCorrection>> = vec![None];

        let result = build_from_rows(
            &InMemory(&frames),
            &cams,
            &photometry,
            &short_lc,
            &canvas,
            &[],
            &mut || Ok(()),
        );
        assert!(
            result.is_err(),
            "expected a length-mismatch error, got Ok (silently truncated)"
        );
    }

    /// Same contract as [`build_from_rows_rejects_mismatched_local_corrections`]
    /// for the pre-loaded-frames entry point — infallible, so the contract
    /// is a panic instead of a `Result::Err`.
    #[test]
    #[should_panic(expected = "local corrections")]
    fn build_from_frames_rejects_mismatched_local_corrections() {
        let cams = ring_cameras(2);
        let frames: Vec<PlanarImage> = cams.iter().map(frame_from_scene).collect();
        let photometry = vec![FramePhotometry::IDENTITY; cams.len()];
        let canvas = crate::canvas::auto_canvas(&cams, &crate::canvas::CanvasOptions::default())
            .expect("canvas");
        // One entry for two frames: neither empty nor exactly per-frame.
        let short_lc: Vec<Option<LocalCorrection>> = vec![None];

        let _ = build_from_frames(&frames, &cams, &photometry, &short_lc, &canvas, &[]);
    }
}
