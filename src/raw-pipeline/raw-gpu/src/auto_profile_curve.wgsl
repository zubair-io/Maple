// auto_profile_curve.wgsl — the standalone Auto Profile curve pass. The math
// and the `curve` binding (3) live in `auto_profile_curve_lib.wgsl`,
// concatenated after the generated colour matrices and ahead of this file.

struct CurveMeta {
    count: u32,        // number of RGBA pixels (dims.0 * dims.1)
    identity: u32,     // 1 = matrix is IDENTITY_MATRIX → skip the matmul
    apply_chroma: u32, // 1 = run the Oklab correction block
    _pad0: u32,
};

// NB: the binding is named `params` (not `meta`) — `meta` is a reserved WGSL
// keyword. The Rust-side struct is `Meta`; only the WGSL identifier matters here.
@group(0) @binding(0) var<uniform> params: CurveMeta;
@group(0) @binding(1) var<storage, read> input_buf: array<vec4<f32>>;        // RGBA
@group(0) @binding(2) var<storage, read_write> output_buf: array<vec4<f32>>; // RGBA

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= params.count) {
        return;
    }
    let px = input_buf[i];
    // Alpha passed through untouched (apply_curve has no alpha; the chain carries it).
    output_buf[i] = vec4<f32>(profile_curve_rgb(px.rgb, params.identity, params.apply_chroma), px.a);
}
