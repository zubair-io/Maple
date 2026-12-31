//! Local adjustments — the GPU vector-mask rasterizer (#1698).
//!
//! Ports `raw_core::stages::local_adjustments::apply` (and the mask evaluator
//! under it) to WGSL. Until this landed, `local_adjustments` was the only
//! scene-linear stage with no GPU implementation at all, which mattered more
//! than a missing kernel usually does: the wgpu chain has been the shipping
//! default on Apple and on WebGPU browsers since #925, so a linear or radial
//! mask contributed nothing to the live canvas and only appeared once the
//! debounced CPU refine pass finished.
//!
//! Three pieces, the per-stage template:
//!
//! 1. [`LocalAdjustmentsPass`] — the GPU-resident [`Pass`]. It carries the
//!    layer stack in the flat wire `raw_core::types::local_adjustment::flat`
//!    defines, which is simultaneously the WGSL `array<Layer>` storage layout,
//!    so no re-packing happens between the FFI boundary and the bind group.
//!    A `Mask::Bitmap` layer (#3271) additionally resolves against
//!    [`GpuMaskRaster`]s into a second storage buffer — the concatenated
//!    "mask plane" — since a raster's pixels cannot ride the fixed-stride
//!    layer record itself.
//! 2. [`local_adjustments_are_active`] — the inclusion predicate, single-sourced
//!    here so `build_live_split` and its stage-mask bit cannot disagree about
//!    whether the pass was pushed.
//! 3. The headless parity test (`local_adjustments/tests.rs`) — the GPU output
//!    against the REAL `raw_core::stages::local_adjustments::apply` via the
//!    test-only dev-dep, so there is no transcribed CPU twin that could drift.
//!
//! ## Window awareness, and what parity is claimed over
//!
//! The kernel derives each invocation's absolute pixel coordinate from the
//! buffer index plus a tile origin, like `vignette.wgsl`, and normalizes with
//! host-hoisted `1 / (dim - 1)` factors anchored to the FULL image. The live
//! chain renders whole frames, so `encode` passes origin `(0, 0)`. Parity is
//! claimed for that fit-zoom path only: `raw_core::pipeline::tile` REJECTS a
//! render whose model carries active local adjustments outright
//! (`pipeline/tile/mod.rs`), because a padded crop cannot reproduce
//! full-image-normalized mask coordinates without offset plumbing this ticket
//! does not add. The uniform already carries the origin, so the kernel is ready
//! for that path when it opens; nothing today drives it.

use crate::chain::Pass;
use crate::context::GpuContext;
use crate::spatial::{encode_simple, pool_data_storage};

#[path = "local_adjustments/flat.rs"]
mod flat;
#[allow(dead_code)]
#[path = "generated/local_mask_wire.rs"]
mod wire;
pub use flat::logical_layers;
/// Flat stride and mask discriminants generated from raw-core.
pub use wire::{KIND_BITMAP, KIND_GROUP, LAYER_FLAT_LEN};

/// Index of the presence-bitmask slot within a layer record. A layer whose mask
/// is zero sets no controls, and both the Rust stage and the kernel skip it.
const PRESENT_SLOT: usize = 8;

/// Index of the `kind` slot within a layer record.
const KIND_SLOT: usize = 6;

/// Presence bits for the six SPATIAL controls (#3407), mirrored from
/// `raw_core::types::local_adjustment::flat`. This kernel does not apply
/// them — `crate::local_spatial` does — but the inclusion predicates below
/// have to tell a spatial-only layer apart from a point layer.
pub const PRESENT_SPATIAL_MASK: u32 = 0b111111 << 11;

/// Largest mask-plane length whose every offset is still an exact `f32`
/// (`2^24`; the flat record carries the plane offset as a float).
pub const MAX_PLANE_TEXELS: usize = 1 << 24;

/// One registered bitmap-mask raster, in the shape [`LocalAdjustmentsPass`]
/// needs to build its mask-plane buffer.
///
/// Deliberately NOT `raw_core::types::local_adjustment::MaskRaster`: this
/// crate takes `raw-core` only as a dev-dependency (see `Cargo.toml` — the
/// two crates would otherwise form a build cycle through raw-core's `gpu`
/// feature), so its real, non-test API cannot name that type. Every host
/// (raw-ffi, raw-wasm) already resolves an `Arc<raw_core::types::MaskRaster>`
/// from its own registry and borrows the three fields this stage actually
/// samples into this shape — the same boundary `local_adjustments: Vec<f32>`
/// already crosses instead of carrying `Vec<LocalAdjustment>` directly.
pub struct GpuMaskRaster {
    /// Matches the `raster_id` a `Mask::Bitmap` flat record carries in slot 2.
    pub id: u32,
    pub width: u32,
    pub height: u32,
    /// Row-major, `width * height` entries, each `0.0..=1.0`.
    pub data: Vec<f32>,
}

/// Whether the stage does anything for this flat layer stack — the predicate
/// that decides pass inclusion.
///
/// This mirrors `raw_core::stages::local_adjustments::apply_with_scope`'s
/// guards: the whole-stage `layers.is_empty()` early return, the per-layer
/// `layer.adjustments.is_empty()` skip, and (#3272) the scope-target
/// exception — an in-range `scope_layer` keeps the pass included even when
/// EVERY layer is control-less, because the scope pass still wants that
/// layer's weight written to alpha. `scope_layer` uses the same `-1` = "no
/// target" convention as [`crate::ScopeRequest`].
pub fn local_adjustments_are_active(layers_flat: &[f32], scope_layer: i32) -> bool {
    let layer_count = logical_layers(layers_flat).count() as i32;
    if scope_layer >= 0 && scope_layer < layer_count {
        return true;
    }
    logical_layers(layers_flat).any(|layer| layer[PRESENT_SLOT] != 0.0)
}

/// The presence bitmask a layer record carries, as a `u32`. `as u32` on a
/// float saturates rather than wrapping in Rust, and the encoder only ever
/// writes an exact small integer here, so a corrupt slot reads as "nothing
/// present" — the same convention `raw_core`'s decoder uses.
pub fn layer_present_bits(layer: &[f32]) -> u32 {
    layer[PRESENT_SLOT] as u32
}

/// `true` when some layer sets one of the six SPATIAL controls (#3407).
/// The live-chain builder asks this to decide between the ONE-DISPATCH form
/// (every layer's point ops fused in registers, the shape every model
/// without spatial controls keeps) and the SPLIT form, which runs one pass
/// per layer so a layer's spatial group can be interleaved in the right
/// place.
pub fn local_adjustments_need_spatial(layers_flat: &[f32]) -> bool {
    logical_layers(layers_flat).any(|layer| layer_present_bits(layer) & PRESENT_SPATIAL_MASK != 0)
}

/// `repr(C)` params uniform shared with `local_adjustments.wgsl`. 48 bytes
/// (12 x 4, a multiple of the 16-byte uniform-struct requirement).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    count: u32,
    layer_count: u32,
    buf_width: u32,
    origin_x: u32,
    origin_y: u32,
    /// The scope-target layer index (#3272), or `-1` for none — see
    /// [`crate::ScopeRequest`]. Was `_pad0`; same 32 bytes overall.
    scope_layer: i32,
    inv_w: f32,
    inv_h: f32,
    /// EXIF tag (1..=8) mapping the buffer onto the upright frame masks are
    /// authored in (#4426); 1 when the buffer is already upright.
    orientation: u32,
    /// The whole frame's extent in the buffer's own framing, which the kernel
    /// flips coordinates within. `encode` only ever renders whole frames
    /// (origin 0), so this is the buffer's size.
    frame_w: u32,
    frame_h: u32,
    _pad: u32,
}

/// Normalized-coordinate denominator for one axis, reproducing the Rust
/// stage's rule exactly: `1 / (dim - 1)` so the first pixel maps to 0.0 and the
/// last to 1.0 (mask endpoints sit on image corners), and 0.0 for the
/// degenerate single-pixel axis where the denominator is undefined.
#[inline]
fn inv_extent(dim: u32) -> f32 {
    if dim > 1 {
        1.0 / (dim as f32 - 1.0)
    } else {
        0.0
    }
}

/// A GPU-resident local-adjustments stage. Carries the layer stack in the flat
/// wire, always a whole number of records — see [`LocalAdjustmentsPass::new`].
///
/// The whole stack runs in ONE dispatch: the kernel loops layers in registers
/// per pixel rather than making a full-image pass per layer, which is exactly
/// equivalent because both the mask weight and the apply are purely local.
/// That keeps the stage at four storage buffers (src, dst, layers, mask
/// plane) — AT the four-per-stage `downlevel_defaults()` ceiling — with no
/// per-layer scratch and no ping-pong.
pub struct LocalAdjustmentsPass {
    /// Flat layer records; see `raw_core::types::local_adjustment::flat`.
    /// Invariant: length is an exact multiple of [`LAYER_FLAT_LEN`], enforced
    /// by [`LocalAdjustmentsPass::new`], which is the only way to build one.
    /// A `KIND_BITMAP` record's slots 0/1/2 are rewritten here from
    /// `width, height, raster_id` to `width, height, plane_offset` — the
    /// CPU wire keeps the id; the GPU copy needs the plane's own addressing.
    layers_flat: Vec<f32>,
    /// Every referenced raster's pixels, concatenated once per resolved
    /// bitmap record (a raster shared by two layers is appended once). Never
    /// empty — a stack with no bitmap layers still needs a bound buffer, so
    /// an unused plane is `vec![0.0]`.
    plane: Vec<f32>,
    /// The scope-target layer index (#3272), or `-1` for none. Set via
    /// [`Self::with_scope_layer`] — `new` always leaves it at `-1`.
    scope_layer: i32,
    /// EXIF tag of the buffer's framing; see [`Self::with_orientation`].
    orientation: u32,
    window: Option<crate::FrameWindow>,
}

impl LocalAdjustmentsPass {
    /// Build the pass from a flat layer wire, dropping a trailing partial
    /// record, and resolve every `KIND_BITMAP` record's raster against
    /// `rasters` into a single concatenated plane buffer.
    ///
    /// The wire reaches this crate as a raw `(ptr, len)` pair across the FFI /
    /// WASM boundary, so a truncated buffer is a host bug this crate cannot
    /// rule out. `flat::layers_from_flat` documents the contract — "a trailing
    /// partial layer is dropped rather than rejected" — and both it and
    /// [`local_adjustments_are_active`] honour it via `chunks_exact`. Matching
    /// them here keeps the GPU path degrading to the valid prefix, the way the
    /// CPU path already does, instead of panicking the live render thread on a
    /// length that renders fine everywhere else.
    ///
    /// A bitmap record whose `raster_id` has no match in `rasters` (not yet
    /// registered, or released between resolve and encode) is left resolved
    /// to weight 0 — never a silent fallback to a global correction — by
    /// rewriting its plane-offset slot to `-1.0`; see `sample_raster` in
    /// `local_adjustments.wgsl`.
    pub fn new(layers_flat: &[f32], rasters: &[GpuMaskRaster]) -> Self {
        let whole: usize = logical_layers(layers_flat).map(<[f32]>::len).sum();
        let mut layers_flat = layers_flat[..whole].to_vec();
        let mut plane: Vec<f32> = Vec::new();
        // `raster_id -> plane offset` for rasters already appended: two
        // layers sharing one raster (the epic's own "same person, two
        // ranges" case) must not upload its pixels twice (#3282 review).
        let mut placed: Vec<(u32, usize)> = Vec::new();
        for slot in layers_flat.chunks_exact_mut(LAYER_FLAT_LEN) {
            if slot[KIND_SLOT] == KIND_GROUP && !slot[1].is_finite() {
                slot[1] = 0.0;
            }
            if !flat::is_bitmap_record(slot[KIND_SLOT]) {
                continue;
            }
            let raster_id = slot[2] as u32;
            let Some(raster) = rasters.iter().find(|r| r.id == raster_id) else {
                slot[2] = -1.0;
                continue;
            };
            let offset = match placed.iter().find(|(id, _)| *id == raster_id) {
                Some((_, offset)) => *offset,
                None => {
                    let offset = plane.len();
                    // Offsets travel as f32 (slot 2 of the 32-float record):
                    // a plane that would push this raster's offset past
                    // 2^24 texels is no longer exactly addressable, so the
                    // layer is left unresolved (weight 0) rather than
                    // sampling from a rounded offset.
                    if offset + raster.data.len() > MAX_PLANE_TEXELS {
                        slot[2] = -1.0;
                        continue;
                    }
                    plane.extend_from_slice(&raster.data);
                    placed.push((raster_id, offset));
                    offset
                }
            };
            slot[0] = raster.width as f32;
            slot[1] = raster.height as f32;
            slot[2] = offset as f32;
        }
        if plane.is_empty() {
            plane.push(0.0);
        }
        Self {
            layers_flat,
            plane,
            scope_layer: -1,
            orientation: 1,
            window: None,
        }
    }

    /// Evaluate masks for a SENSOR-framed buffer whose upright form is
    /// EXIF `orientation` (#4426) — the Web and Linux prefixes, which orient
    /// only at present time. `new` assumes an upright buffer (tag 1).
    pub fn with_orientation(mut self, orientation: u32) -> Self {
        self.orientation = orientation;
        self
    }

    /// Evaluate masks for a buffer cut out of a larger frame.
    pub fn with_window(mut self, window: Option<crate::FrameWindow>) -> Self {
        self.window = window;
        self
    }

    /// Record `layer`'s per-pixel weight (mask × range) into the output
    /// alpha lane instead of the upload's untouched 1.0 (#3272). `layer` is
    /// an index into the layer stack passed to [`Self::new`]; out-of-range
    /// silently behaves as "no target" (matches
    /// `raw_core::stages::local_adjustments::apply_with_scope`'s tolerance
    /// for an index that doesn't name a real layer).
    pub fn with_scope_layer(mut self, layer: i32) -> Self {
        self.scope_layer = layer;
        self
    }
}

impl Pass for LocalAdjustmentsPass {
    fn encode(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Buffer,
        dst: &wgpu::Buffer,
        dims: (u32, u32),
    ) {
        debug_assert_eq!(
            self.layers_flat.len() % LAYER_FLAT_LEN,
            0,
            "constructor invariant: `new` truncates to whole records"
        );
        assert!(
            !self.layers_flat.is_empty(),
            "LocalAdjustmentsPass encoded with an empty layer stack; the chain \
             builder must omit the pass instead (local_adjustments_are_active)"
        );
        let (width, height) = dims;
        let pixel_count = width * height;
        let window = crate::FrameWindow::resolve(self.window, dims);
        let (upright_w, upright_h) = if (5..=8).contains(&self.orientation) {
            (window.frame.1, window.frame.0)
        } else {
            window.frame
        };

        let params = Params {
            count: pixel_count,
            layer_count: (self.layers_flat.len() / LAYER_FLAT_LEN) as u32,
            buf_width: width,
            origin_x: window.origin.0,
            origin_y: window.origin.1,
            scope_layer: self.scope_layer,
            inv_w: inv_extent(upright_w),
            inv_h: inv_extent(upright_h),
            orientation: self.orientation,
            frame_w: window.frame.0,
            frame_h: window.frame.1,
            _pad: 0,
        };
        // The layer stack rides a READ-ONLY STORAGE buffer, not a uniform: a
        // uniform `array` would get a 16-byte per-element stride and silently
        // misalign the record, the same trap the residual-LUT grid dodges.
        // Pooled, so a same-signature re-render reuses the buffer and only
        // rewrites its contents — the slider-drag case, where the mask geometry
        // changes every tick but its byte length does not.
        let layers = pool_data_storage(
            ctx,
            bytemuck::cast_slice(&self.layers_flat),
            "local-adjustment-layers",
        );
        // The mask plane's BYTES are rewritten every call, same as `layers` —
        // during a slider drag the referenced raster's pixels are unchanged,
        // but only its VALUE changed, and there is no cheaper "still the same
        // raster" signal available at this layer than re-uploading it. Pooled
        // by byte length, so the buffer OBJECT survives across ticks while a
        // bitmap mask is active; see `live_chain.rs`'s `chain_signature` for
        // why the pass itself is rebuilt whenever that length changes.
        let plane = pool_data_storage(
            ctx,
            bytemuck::cast_slice(&self.plane),
            "local-adjustment-mask-plane",
        );

        // Pooled 5-binding dispatch: params @0, src @1, dst @2, layers @3,
        // mask plane @4 — AT the four-storage-buffer `downlevel_defaults()`
        // ceiling (#925).
        encode_simple(
            ctx,
            encoder,
            ctx.local_adjustments_pipeline(),
            bytemuck::bytes_of(&params),
            &[src, dst, layers.as_ref(), plane.as_ref()],
            pixel_count,
            "local-adjustments",
        );
    }
}

// Parity tests live in a sibling file to keep this module under the 600-LOC
// budget. Native test builds only — the headless GPU harness has no wasm path.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "local_adjustments/tests.rs"]
mod tests;

// Bitmap / Everywhere mask parity tests (#3271) — split out of `tests.rs`
// for the same 600-LOC reason; see that file's own header for the visibility
// contract this split relies on.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "local_adjustments/tests_bitmap.rs"]
mod tests_bitmap;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "local_adjustments/tests_group.rs"]
mod tests_group;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "local_adjustments/tests_orientation.rs"]
mod tests_orientation;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "local_adjustments/tests_gamut_knee.rs"]
mod tests_gamut_knee;

// The slider-tick timing harness — `#[ignore]`d, not a gate. Sibling file for
// the same file-budget reason as `tests.rs`.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "local_adjustments/bench.rs"]
mod bench;
