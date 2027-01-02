//! One RAW's sensor decode, kept while a host opens several sized develops of
//! it (#6551). An editor opening a photo develops it up to four times — each
//! live session's capture and its Auto fit — and on a large sensor every one
//! of them demosaics to the same half-resolution buffer before anything that
//! depends on its size or the edit runs. Under a [`SensorShare`] the first
//! develop keeps that buffer and the rest start from a copy of it.
//!
//! Only the bounded half-resolution Bayer decode is shared: the stages it
//! covers read the RAW and three model fields, which make up the key. Every
//! later stage runs as before, so a shared develop is byte-identical to an
//! unshared one. Outside a guard, or for another RAW, nothing is kept.
//!
//! [`SensorShare::for_edits`] also keeps the whole camera buffer each develop
//! size starts its colour stages from, so a slider tick repeats neither the
//! sensor stages nor the lens correction.

use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};

use crate::{
    error::Result,
    image::{Image, RawImage},
    types::adjustment::{AutoLateralCa, HighlightRecoveryMode, HotPixelSuppressionMode},
    xmp::AdjustmentModel,
};

use super::{develop::CameraReady, RenderQuality};

#[path = "camera_key.rs"]
mod camera_key;
use camera_key::CameraKey;

/// Keeps `raw`'s sensor decode for the sized develops run while it lives. A
/// new guard replaces the last one, which then keeps nothing.
#[must_use = "the decode is shared only while the guard lives"]
pub struct SensorShare {
    generation: u64,
}

impl SensorShare {
    pub fn begin(raw: &RawImage) -> Self {
        Self::start(raw, false)
    }

    /// A share held while the user edits: it also keeps the camera buffers of
    /// the last [`CAMERAS`] develops, each at its develop size.
    pub fn for_edits(raw: &RawImage) -> Self {
        Self::start(raw, true)
    }

    fn start(raw: &RawImage, keeps_cameras: bool) -> Self {
        let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
        *slot() = Some(Shared {
            generation,
            raw: RawIdentity::of(raw),
            decoded: None,
            keeps_cameras,
            cameras: Vec::new(),
        });
        Self { generation }
    }
}

impl Drop for SensorShare {
    fn drop(&mut self) {
        let mut shared = slot();
        if shared.as_ref().map(|s| s.generation) == Some(self.generation) {
            *shared = None;
        }
    }
}

static GENERATION: AtomicU64 = AtomicU64::new(0);
static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn slot() -> std::sync::MutexGuard<'static, Option<Shared>> {
    SHARED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Shared {
    generation: u64,
    raw: RawIdentity,
    decoded: Option<(SensorKey, Arc<Image>)>,
    keeps_cameras: bool,
    cameras: Vec<(CameraKey, Arc<CameraReady>)>,
}

/// An opening develop and its Auto fit can correct the lens differently.
const CAMERAS: usize = 2;

/// A tight crop develops far more than the screen shows; past 4096 x 2732 (134 MB)
/// a develop's buffer is not kept.
const MAX_CAMERA_PIXELS: usize = 4096 * 2732;

/// The guarded RAW, by address: a host keeps it alive while it holds the guard.
#[derive(PartialEq, Eq)]
struct RawIdentity {
    image: usize,
    samples: usize,
    dims: (u32, u32),
}

impl RawIdentity {
    fn of(raw: &RawImage) -> Self {
        Self {
            image: std::ptr::from_ref(raw) as usize,
            samples: raw.raw_data.as_ptr() as usize,
            dims: (raw.width, raw.height),
        }
    }
}

/// The model fields the shared stages read: hot-pixel suppression, lateral
/// CA and sensor highlight recovery.
#[derive(Clone, Copy, PartialEq, Eq)]
struct SensorKey {
    hot_pixel: HotPixelSuppressionMode,
    lateral_ca: AutoLateralCa,
    highlights: HighlightRecoveryMode,
}

/// Whether a sized develop of `raw` at `quality` to `max_long_edge`
/// demosaics to half resolution; the sized decode's own condition.
pub(super) fn demosaics_half(raw: &RawImage, quality: RenderQuality, max_long_edge: u32) -> bool {
    quality != RenderQuality::Preview
        && max_long_edge.saturating_mul(2) <= raw.width.max(raw.height)
}

/// `decode`'s camera buffer, from the share when it already holds one for
/// these inputs; a fresh decode is kept when the share is waiting for one.
/// Only a half-resolution Bayer decode (`demosaic_half`) is shared.
pub(super) fn decoded(
    raw: &RawImage,
    model: &AdjustmentModel,
    demosaic_half: bool,
    decode: impl FnOnce() -> Result<Image>,
) -> Result<Image> {
    if !demosaic_half {
        return decode();
    }
    let key = SensorKey {
        hot_pixel: model.hot_pixel_suppression,
        lateral_ca: model.auto_lateral_ca,
        highlights: model.highlight_recovery,
    };
    let Some((generation, kept)) = kept_decode(raw, &key) else {
        return decode();
    };
    if let Some(image) = kept {
        #[cfg(test)]
        HITS.fetch_add(1, Ordering::Relaxed);
        return Ok(super::stage("sized_sensor_shared", || (*image).clone()));
    }
    let image = decode()?;
    let copy = Arc::new(image.clone());
    if let Some(shared) = slot().as_mut().filter(|s| s.generation == generation) {
        shared.decoded = Some((key, copy));
    }
    Ok(image)
}

/// The guard for `raw`, if one is live, and its decode for `key`. The slot is
/// released before any develop or copy: a 100 MP sensor's buffer is about 300 MB.
fn kept_decode(raw: &RawImage, key: &SensorKey) -> Option<(u64, Option<Arc<Image>>)> {
    let identity = RawIdentity::of(raw);
    let shared = slot();
    let shared = shared.as_ref().filter(|s| s.raw == identity)?;
    let kept = shared
        .decoded
        .as_ref()
        .filter(|(k, _)| k == key)
        .map(|(_, image)| Arc::clone(image));
    Some((shared.generation, kept))
}

/// `develop`'s camera buffer, from a [`SensorShare::for_edits`] share when it
/// holds one for these inputs; a fresh one replaces the least recently used.
pub(super) fn camera(
    raw: &RawImage,
    model: &AdjustmentModel,
    quality: RenderQuality,
    max_long_edge: u32,
    develop: impl FnOnce() -> Result<CameraReady>,
) -> Result<CameraReady> {
    let key = CameraKey::new(model, quality, max_long_edge);
    let Some((generation, kept)) = kept_camera(raw, &key) else {
        return develop();
    };
    if let Some(camera) = kept {
        #[cfg(test)]
        CAMERA_HITS.fetch_add(1, Ordering::Relaxed);
        return Ok(super::stage("sized_camera_shared", || (*camera).clone()));
    }
    let camera = develop()?;
    if camera.camera_rgb.pixels.len() > MAX_CAMERA_PIXELS {
        return Ok(camera);
    }
    let copy = Arc::new(camera.clone());
    if let Some(shared) = slot().as_mut().filter(|s| s.generation == generation) {
        if shared.cameras.len() == CAMERAS {
            shared.cameras.remove(0);
        }
        shared.cameras.push((key, copy));
    }
    Ok(camera)
}

/// The guard keeping camera buffers for `raw`, if one is, and its buffer for
/// `key`. Releases the slot before returning: a develop takes it again.
fn kept_camera(raw: &RawImage, key: &CameraKey) -> Option<(u64, Option<Arc<CameraReady>>)> {
    let identity = RawIdentity::of(raw);
    let mut shared = slot();
    let shared = shared
        .as_mut()
        .filter(|s| s.keeps_cameras && s.raw == identity)?;
    let found = shared.cameras.iter().position(|(k, _)| k == key);
    let kept = found.map(|index| {
        let entry = shared.cameras.remove(index);
        let camera = Arc::clone(&entry.1);
        shared.cameras.push(entry);
        camera
    });
    Some((shared.generation, kept))
}

#[cfg(test)]
static CAMERA_HITS: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
static HITS: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
#[path = "sensor_share_tests.rs"]
mod tests;
