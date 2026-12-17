// gamma_look.wgsl — the live chain's sRGB gamma encode, Auto Profile curve and
// residual LUT plus Richness in one pass. Each look stage is gated by a uniform and
// runs the same library function its standalone pass runs
// (`auto_profile_curve_lib.wgsl`, `residual_lut_lib.wgsl`, concatenated ahead
// of this file), so the image is read and written once instead of up to three
// times.

struct Params {
    count: u32,
    curve_active: u32,
    curve_identity: u32,
    curve_apply_chroma: u32,
    lut_size: u32,           // 0 = absent
    opaque_zero: u32,        // always 0; see `stage_output`
    richness: f32,
    _pad1: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> input_buf: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> output_buf: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> lut: array<f32>;

// The output must be byte-identical to the separate passes, where every stage
// boundary is a store and a load. Metal compiles with fast math, which may
// reassociate or contract arithmetic across an inlined boundary; XOR with a
// zero the compiler cannot see pins each stage's result to its exact f32 bits.
fn stage_output(rgb: vec3<f32>) -> vec3<f32> {
    return bitcast<vec3<f32>>(bitcast<vec3<u32>>(rgb) ^ vec3<u32>(params.opaque_zero));
}

// Match view::encode::gamut_guard_display_encoded_srgb after the look. Skip
// the gamma round trip for in-gamut colours, including the entire Neutral path.
fn guard_encoded_srgb(rgb: vec3<f32>) -> vec3<f32> {
    if (all(rgb >= vec3<f32>(0.0)) && all(rgb <= vec3<f32>(1.0))) {
        return rgb;
    }
    let linear = vec3<f32>(srgb_gamma_inv(rgb.r), srgb_gamma_inv(rgb.g), srgb_gamma_inv(rgb.b));
    let safe = compress_to_unit_cube_display(linear, false);
    return vec3<f32>(srgb_gamma(safe.r), srgb_gamma(safe.g), srgb_gamma(safe.b));
}

// Mirror raw_core::view::richness::apply_pixel on the sRGB proxy. For an
// inverted Color blend, the luma-matched complement is 2*l - rgb. Scale its
// chroma to the cube, then travel toward it (mute) or away (enrich).
fn apply_richness(encoded: vec3<f32>) -> vec3<f32> {
    if (params.richness == 0.0) {
        return encoded;
    }
    let rgb = guard_encoded_srgb(encoded);
    let hi = max(max(rgb.r, rgb.g), rgb.b);
    let lo = min(min(rgb.r, rgb.g), rgb.b);
    let l = dot(RICHNESS_LUMA, rgb);
    if (hi <= l || lo >= l) {
        return rgb;
    }
    var k = 1.0;
    if (2.0 * l < hi) {
        k = l / (hi - l);
    } else if (2.0 * l - lo > 1.0) {
        k = (1.0 - l) / (l - lo);
    }
    var gain = clamp(params.richness, -100.0, 100.0) * (RICHNESS_MAX_BLEND / 100.0) * (1.0 + k);
    if (gain > 0.0) {
        let room = max(min((1.0 - hi) / (hi - l), lo / (l - lo)), 0.0);
        if (gain > 0.5 * room) {
            gain = room * (1.0 - room / (4.0 * gain));
        }
    }
    return rgb + (rgb - vec3<f32>(l)) * gain;
}

// Standalone entry for the canonical chain, which already ran gamma / Auto.
@compute @workgroup_size(64)
fn main_richness(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= params.count) {
        return;
    }
    let px = input_buf[i];
    output_buf[i] = vec4<f32>(apply_richness(px.rgb), px.a);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= params.count) {
        return;
    }
    let px = input_buf[i];
    // Branches, not `select`: `select` evaluates both sides, so an absent stage
    // would still run its math against the one-float placeholder buffer.
    var rgb = stage_output(vec3<f32>(srgb_gamma(px.r), srgb_gamma(px.g), srgb_gamma(px.b)));
    if (params.curve_active == 1u) {
        rgb = stage_output(profile_curve_rgb(rgb, params.curve_identity, params.curve_apply_chroma));
    }
    if (params.lut_size > 0u) {
        rgb = lut_sample(rgb, params.lut_size);
    }
    output_buf[i] = vec4<f32>(apply_richness(stage_output(rgb)), px.a);
}
