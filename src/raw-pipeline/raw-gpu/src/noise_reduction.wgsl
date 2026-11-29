// Tiled NLM in Oklab space. One workgroup loads an 8×8 output tile plus
// the P=2/S<=3 halo once; each pixel keeps all shift accumulators in registers.
// This removes 48 full-plane accumulator round-trips per chroma channel (#3363).
// Four storage bindings: source plane, Oklab L guide, output, and the exp LUT.
//
// Parity: retain raw-core's dy/dx order, local separable patch SSD, interpolated exp
// weights, DNG profile modulation, shifted-patch validity and max-weight center.
// CPU uses local separable sums; only float summation order differs (<1e-4).

// ── fast_neg_exp: mirrors raw_core::stages::nlm::fast_neg_exp ──────────────────
//
// FAST_EXP_RANGE = 8.0, FAST_EXP_TABLE_SIZE = 512. The table index is
// `t = x · (TABLE_SIZE / RANGE) = x · 64`, `i = floor(t)`, `frac = t - i`. The
// table stores exp(-(i / 64)), rounded once into canonical f32 bits shared by all hosts and the GPU.
// Keep the common-range lookup; positive tails remain meaningful after normalization.
// The table lookup is bit-identical to the CPU; the `exp(-x)` tail uses the GPU's own exp and is
// tolerance-gated, not bit-identical.
const FAST_EXP_RANGE: f32 = 8.0;
const FAST_EXP_INV_STEP: f32 = 512.0 / 8.0; // TABLE_SIZE / RANGE

fn fast_neg_exp(x: f32) -> f32 {
    // x is always >= 0 (it's `ssd · inv_norm`, both non-negative). The `>=` bound
    // mirrors raw-core (so the i+1 endpoint never runs past the table tail).
    if (x >= 104.0) {
        return 0.0; // natural f32 underflow
    }
    if (x >= FAST_EXP_RANGE) {
        return exp(-x);
    }
    let t = x * FAST_EXP_INV_STEP;
    let i = floor(t);
    let frac = t - i;
    let a = nlm_exp[u32(i)];
    let b = nlm_exp[u32(i) + 1u];
    return a + (b - a) * frac;
}

// ── Oklab round-trip (mirrors raw-core::color::oklab; concat'd matrices) ───────
//
// The generated `color_matrices.wgsl` (prepended at compile time) supplies the
// `mul_*` helpers. Identical to vibrance.wgsl's pair — the canonical Oklab
// round-trip every fan-out stage reuses.
fn cbrt_signed(x: f32) -> f32 {
    return sign(x) * pow(abs(x), 1.0 / 3.0);
}

fn rec2020_to_oklab(rgb: vec3<f32>) -> vec3<f32> {
    let srgb = mul_rec2020_to_srgb(rgb);
    let lms = mul_srgb_to_lms(srgb);
    let lms_cube = vec3<f32>(cbrt_signed(lms.x), cbrt_signed(lms.y), cbrt_signed(lms.z));
    return mul_lms_to_lab(lms_cube);
}

fn oklab_to_rec2020(lab: vec3<f32>) -> vec3<f32> {
    let lms_cube = mul_lab_to_lms(lab);
    let lms = lms_cube * lms_cube * lms_cube; // cube — sign-preserving by construction
    let srgb = mul_lms_to_srgb(lms);
    return mul_srgb_to_rec2020(srgb);
}

// ── Plane extraction: RGBA → one Oklab channel ────────────────────────────────
//
// `channel` selects L (0), a (1), or b (2). One kernel serves luma (L) and color
// (a, b) by being dispatched once per needed channel. 2 storage (RGBA in, plane
// out).
struct ExtractParams {
    count: u32,
    channel: u32, // 0 = L, 1 = a, 2 = b
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(0) var<uniform> ex_params: ExtractParams;
@group(0) @binding(1) var<storage, read> ex_src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> ex_plane: array<f32>;

@compute @workgroup_size(64)
fn extract_channel(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= ex_params.count) {
        return;
    }
    let lab = rec2020_to_oklab(ex_src[i].rgb);
    ex_plane[i] = lab[ex_params.channel];
}

// ── Fused tiled plane filter ────────────────────────────────────────────────
struct NlmParams {
    width: u32,
    height: u32,
    p: i32,
    s: i32,
    h: f32,
    dynamic: u32,
    s_coeff: f32,
    o_coeff: f32,
};

@group(0) @binding(0) var<uniform> nlm_params: NlmParams;
@group(0) @binding(1) var<storage, read> nlm_plane: array<f32>;
@group(0) @binding(2) var<storage, read> nlm_l: array<f32>;
@group(0) @binding(3) var<storage, read_write> nlm_out: array<f32>;
@group(0) @binding(4) var<storage, read> nlm_exp: array<f32>;

// Current luma/chroma kernels use P=2, S=2/3. The host checks these ceilings
// before dispatch. An 18×18 tile covers 8×8 outputs plus a five-pixel halo.
var<workgroup> nlm_tile: array<f32, 324>;

// Per-shift squared differences over the 12×12 patch halo, followed by
// 8×12 horizontal five-tap sums. Both remain in workgroup memory.
var<workgroup> nlm_diff: array<f32, 144>;
var<workgroup> nlm_horizontal: array<f32, 96>;

@compute @workgroup_size(8, 8)
fn denoise_plane(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>,
    @builtin(local_invocation_index) lane: u32,
) {
    let width = i32(nlm_params.width);
    let height = i32(nlm_params.height);
    let origin = vec2<i32>(group.xy * 8u) - vec2<i32>(5);
    // Every lane participates, including partial edge tiles. No invocation can
    // return until the shared load and barrier complete. Zero halo values are
    // never sampled: the original and shifted patch must both fit the image.
    for (var i = lane; i < 324u; i += 64u) {
        let at = origin + vec2<i32>(i32(i % 18u), i32(i / 18u));
        var value = 0.0;
        if (at.x >= 0 && at.y >= 0 && at.x < width && at.y < height) {
            value = nlm_plane[u32(at.y * width + at.x)];
        }
        nlm_tile[i] = value;
    }
    workgroupBarrier();

    let position = vec2<i32>(group.xy * 8u + local.xy);
    let x = position.x;
    let y = position.y;
    let valid = x < width && y < height;
    let idx = u32(y * width + x);
    let tx = i32(local.x) + 5;
    let ty = i32(local.y) + 5;
    let center = nlm_tile[u32(ty * 18 + tx)];
    let p = nlm_params.p;
    let s = nlm_params.s;

    var scale = 1.0;
    if (valid && nlm_params.dynamic != 0u) {
        let local_l = clamp(nlm_l[idx], 0.0, 10.0);
        let variance = nlm_params.s_coeff * local_l + nlm_params.o_coeff;
        scale = clamp(sqrt(max(variance, 0.0)) / 0.002366, 0.1, 10.0);
    }
    // Rust rounds ties away from zero; WGSL round uses ties to even. Keep the
    // explicit non-negative rule because this rounding changes shift inclusion.
    let s_f = f32(s) * scale;
    let s_floor = floor(s_f);
    let s_round = select(s_floor, s_floor + 1.0, s_f - s_floor >= 0.5);
    let local_s = clamp(i32(s_round), 1, s);
    let local_h = nlm_params.h * scale;
    let patch_area = f32((2 * p + 1) * (2 * p + 1));
    let inv_norm = 1.0 / (local_h * local_h * patch_area);
    var acc = 0.0;
    var wsum = 0.0;
    var max_w = 0.0;

    // All lanes execute the same shift/barrier sequence, even in partial tiles
    // and when their profile rejects a shift. Only the final accumulation is
    // gated per pixel. dy/dx retain the CPU's addition order.
    for (var dy = -s; dy <= s; dy += 1) {
        for (var dx = -s; dx <= s; dx += 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            // Compute each patch-halo difference once, shared by neighboring
            // outputs. Both source and shifted sample are inside the 18×18 tile.
            for (var i = lane; i < 144u; i += 64u) {
                let qx = i32(i % 12u) + 3;
                let qy = i32(i / 12u) + 3;
                let diff = nlm_tile[u32(qy * 18 + qx)]
                    - nlm_tile[u32((qy + dy) * 18 + qx + dx)];
                nlm_diff[i] = diff * diff;
            }
            workgroupBarrier();
            // Five horizontal taps, then five vertical taps: the same local
            // box sum as raw-core, without a full-frame scratch plane or the
            // rounding drift of an unbounded running/prefix accumulator.
            for (var i = lane; i < 96u; i += 64u) {
                let row = (i / 8u) * 12u + i % 8u;
                var sum = nlm_diff[row];
                sum += nlm_diff[row + 1u];
                sum += nlm_diff[row + 2u];
                sum += nlm_diff[row + 3u];
                sum += nlm_diff[row + 4u];
                nlm_horizontal[i] = sum;
            }
            workgroupBarrier();
            if (valid && x >= p && y >= p && x < width - p && y < height - p
                && x + dx >= p && x + dx < width - p
                && y + dy >= p && y + dy < height - p
                && abs(dx) <= local_s && abs(dy) <= local_s) {
                let row = local.y * 8u + local.x;
                var ssd = nlm_horizontal[row];
                ssd += nlm_horizontal[row + 8u];
                ssd += nlm_horizontal[row + 16u];
                ssd += nlm_horizontal[row + 24u];
                ssd += nlm_horizontal[row + 32u];
                let weight = fast_neg_exp(ssd * inv_norm);
                let shifted = nlm_tile[u32((ty + dy) * 18 + tx + dx)];
                acc += weight * shifted;
                wsum += weight;
                max_w = max(max_w, weight);
            }
            // The next shift's first barrier finishes these horizontal reads
            // before any lane overwrites horizontal sums. No third barrier is
            // needed: its preceding writes touch only the separate diff array.
        }
    }
    // Preserve Buades' center contribution and arithmetic for untouched borders.
    let mw = max(max_w, 1e-12);
    if (valid) {
        nlm_out[idx] = (acc + mw * center) / (wsum + mw);
    }
}

// ── Writeback (luma): RGBA-src + denoised L → RGBA-dst ────────────────────────
//
// Reconstruct each pixel as oklab_to_rec2020([new_L, a, b]) where a, b are
// recomputed from the ORIGINAL src pixel (not stored — recompute avoids two more
// bindings). 3 storage: src (read) + denoised-L (read) + dst (write).
struct WbParams {
    count: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> wbl_params: WbParams;
@group(0) @binding(1) var<storage, read> wbl_src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> wbl_l: array<f32>;
@group(0) @binding(3) var<storage, read_write> wbl_dst: array<vec4<f32>>;

@compute @workgroup_size(64)
fn writeback_luma(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= wbl_params.count) {
        return;
    }
    let src = wbl_src[i];
    let lab = rec2020_to_oklab(src.rgb);
    let out_rgb = oklab_to_rec2020(vec3<f32>(wbl_l[i], lab.y, lab.z));
    wbl_dst[i] = vec4<f32>(out_rgb, src.a);
}

// ── Writeback (color): RGBA-src + denoised a + denoised b → RGBA-dst ──────────
//
// Reconstruct as oklab_to_rec2020([L, new_a, new_b]) where L is recomputed from
// the original src pixel. 4 storage: src (read) + denoised-a (read) +
// denoised-b (read) + dst (write).
@group(0) @binding(0) var<uniform> wbc_params: WbParams;
@group(0) @binding(1) var<storage, read> wbc_src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> wbc_a: array<f32>;
@group(0) @binding(3) var<storage, read> wbc_b: array<f32>;
@group(0) @binding(4) var<storage, read_write> wbc_dst: array<vec4<f32>>;

@compute @workgroup_size(64)
fn writeback_color(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= wbc_params.count) {
        return;
    }
    let src = wbc_src[i];
    let lab = rec2020_to_oklab(src.rgb);
    let out_rgb = oklab_to_rec2020(vec3<f32>(lab.x, wbc_a[i], wbc_b[i]));
    wbc_dst[i] = vec4<f32>(out_rgb, src.a);
}

// ── Half-resolution chroma at native density (#6018) ──────────────────────────
//
// Mirror of raw-core's `noise_reduction_half_res.rs` with the block grid
// of a whole frame, anchored to the upright frame: `offset_x` / `offset_y` are
// the first pixel's parity in that grid.
// `box_down` averages 2×2 blocks of a native plane; after the plane filter
// runs on the half planes, `upsample_residual` rebuilds a native plane as the
// bilinear (0.75 / 0.25) upsample of the denoised half plane plus the native
// plane's finest-scale residual at `residual_weight`, then pulls the result
// `despeckle_strength` of the way into the range of the upsampled denoised
// plane over the pixel's 3×3 neighbourhood (edge-replicated) widened by
// `despeckle_margin`, so an isolated chroma spike does not survive the
// add-back, unless `DESPECKLE_SUPPORT` in-frame neighbours' own add-back lies
// beyond that widened range on the same side (a thin colour line). Non-finite
// samples are left out of the range and the support count, and a non-finite
// value or a range with no finite sample is left alone, as on the CPU.
// Summation order and the tap weights follow the CPU exactly.
struct HalfParams {
    width: u32,
    height: u32,
    half_width: u32,
    half_height: u32,
    residual_weight: f32,
    despeckle_strength: f32,
    despeckle_margin: f32,
    offset_x: u32,
    offset_y: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> bd_params: HalfParams;
@group(0) @binding(1) var<storage, read> bd_plane: array<f32>;
@group(0) @binding(2) var<storage, read_write> bd_out: array<f32>;

@compute @workgroup_size(64)
fn box_down(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= bd_params.half_width * bd_params.half_height) {
        return;
    }
    let bx = i % bd_params.half_width;
    let by = i / bd_params.half_width;
    let x_start = max(2u * bx, bd_params.offset_x) - bd_params.offset_x;
    let y_start = max(2u * by, bd_params.offset_y) - bd_params.offset_y;
    let x_end = min(2u * bx + 2u - bd_params.offset_x, bd_params.width);
    let y_end = min(2u * by + 2u - bd_params.offset_y, bd_params.height);
    var sum = 0.0;
    for (var r = y_start; r < y_end; r = r + 1u) {
        for (var c = x_start; c < x_end; c = c + 1u) {
            sum = sum + bd_plane[r * bd_params.width + c];
        }
    }
    bd_out[i] = sum / f32((x_end - x_start) * (y_end - y_start));
}

fn half_taps(i: u32, blocks: u32, offset: u32) -> vec2<u32> {
    let aligned = i + offset;
    let near = aligned / 2u;
    var far = min(near + 1u, blocks - 1u);
    if (aligned % 2u == 0u) {
        far = select(near - 1u, 0u, near == 0u);
    }
    return vec2<u32>(near, far);
}

@group(0) @binding(0) var<uniform> up_params: HalfParams;
@group(0) @binding(1) var<storage, read> up_native: array<f32>;
@group(0) @binding(2) var<storage, read> up_noisy: array<f32>;
@group(0) @binding(3) var<storage, read> up_denoised: array<f32>;
@group(0) @binding(4) var<storage, read_write> up_out: array<f32>;

fn half_sample_noisy(xt: vec2<u32>, yt: vec2<u32>) -> f32 {
    let s = up_params.half_width;
    return 0.75 * (0.75 * up_noisy[yt.x * s + xt.x] + 0.25 * up_noisy[yt.x * s + xt.y])
        + 0.25 * (0.75 * up_noisy[yt.y * s + xt.x] + 0.25 * up_noisy[yt.y * s + xt.y]);
}

const DESPECKLE_SUPPORT: u32 = 2u;

fn added_back(c: u32, r: u32) -> f32 {
    return half_sample_denoised(c, r) + up_params.residual_weight
        * (up_native[r * up_params.width + c]
            - half_sample_noisy(half_taps(c, up_params.half_width, up_params.offset_x), half_taps(r, up_params.half_height, up_params.offset_y)));
}

fn beyond(v: f32, lo: f32, hi: f32) -> i32 {
    return select(0, 1, v > hi) - select(0, 1, v < lo);
}

fn half_sample_denoised(c: u32, r: u32) -> f32 {
    let xt = half_taps(c, up_params.half_width, up_params.offset_x);
    let yt = half_taps(r, up_params.half_height, up_params.offset_y);
    let s = up_params.half_width;
    return 0.75 * (0.75 * up_denoised[yt.x * s + xt.x] + 0.25 * up_denoised[yt.x * s + xt.y])
        + 0.25 * (0.75 * up_denoised[yt.y * s + xt.x] + 0.25 * up_denoised[yt.y * s + xt.y]);
}

@compute @workgroup_size(64)
fn upsample_residual(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= up_params.width * up_params.height) {
        return;
    }
    let c = i % up_params.width;
    let r = i / up_params.width;
    let value = added_back(c, r);
    let cols = vec3<u32>(select(c - 1u, 0u, c == 0u), c, min(c + 1u, up_params.width - 1u));
    let rows = vec3<u32>(select(r - 1u, 0u, r == 0u), r, min(r + 1u, up_params.height - 1u));
    var lo = 0.0;
    var hi = 0.0;
    var any_finite = false;
    for (var k = 0u; k < 9u; k = k + 1u) {
        let d = half_sample_denoised(cols[k % 3u], rows[k / 3u]);
        if (is_finite_f32(d)) {
            lo = select(d, min(lo, d), any_finite);
            hi = select(d, max(hi, d), any_finite);
            any_finite = true;
        }
    }
    let margin = up_params.despeckle_margin;
    let own = beyond(value, lo - margin, hi + margin);
    var support = 0u;
    for (var k = 0u; k < 9u; k = k + 1u) {
        let nc = i32(c) + i32(k % 3u) - 1;
        let nr = i32(r) + i32(k / 3u) - 1;
        let inside = k != 4u && nc >= 0 && nr >= 0
            && nc < i32(up_params.width) && nr < i32(up_params.height);
        if (own != 0 && inside) {
            let v = added_back(u32(nc), u32(nr));
            if (is_finite_f32(v) && beyond(v, lo - margin, hi + margin) == own) {
                support = support + 1u;
            }
        }
    }
    let clamped = value + up_params.despeckle_strength * (clamp(value, lo - margin, hi + margin) - value);
    let keep = !any_finite || !is_finite_f32(value) || support >= DESPECKLE_SUPPORT;
    up_out[i] = select(clamped, value, keep);
}

// Bit-pattern test: shader compilers may assume NaN and infinity never occur
// and fold float comparisons that would detect them.
fn is_finite_f32(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}
