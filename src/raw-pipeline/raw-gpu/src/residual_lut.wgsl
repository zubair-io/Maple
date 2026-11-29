// residual_lut.wgsl — the standalone residual 3D LUT pass. The tetrahedral
// sample lives in `residual_lut_lib.wgsl`, concatenated ahead of this file.

struct Params {
    count: u32,   // number of RGBA pixels
    size: u32,    // LUT nodes per axis (N); grid is N*N*N*3 floats
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> input_buf: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> output_buf: array<vec4<f32>>;
// The fitted residual grid (N*N*N*3 f32, layout ((b*N+g)*N+r)*3+c). Read-only
// storage (4-byte stride) — a uniform array<f32> would get a 16-byte per-element
// stride and silently misalign. Per-image runtime data, uploaded each pass.
@group(0) @binding(3) var<storage, read> lut: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    // 2-D dispatch index (#1881): encode_simple splits big images into
    // (gx ≤ 65535, gy) workgroup tiles. The 1-D `gid.x` index left every
    // pixel past 65535*64 (row ~1456 of a 2880-wide preview) unwritten in
    // the output ping-pong buffer — a hard tone seam under profile=auto.
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= params.count) {
        return;
    }
    let px = input_buf[i];
    let out = lut_sample(px.rgb, params.size);
    output_buf[i] = vec4<f32>(out, px.a);
}
