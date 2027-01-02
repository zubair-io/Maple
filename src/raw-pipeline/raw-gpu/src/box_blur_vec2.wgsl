// box_blur_vec2.wgsl — separable box blur of a vec2 f32 plane, one axis per
// dispatch (epic #925 P2 wave 3b / #990). The vec2 sibling of `box_blur.wgsl`,
// used by dehaze's GENERAL guided filter to blur its packed (i, p) / (ip, ii)
// mean-planes in half the dispatches.
//
// PARITY-CRITICAL — identical border policy and window math to `box_blur.wgsl`
// (hence to `raw_core::stages::blur::box_blur_channel`): a SHRINKING partial
// average whose window at coordinate `c` spans `[max(0, c-r) ..= min(dim-1, c+r)]`,
// divided by the EXACT in-bounds count — NOT zero-pad, NOT clamp-to-edge. The
// two vec2 lanes accumulate independently, so each lane is bit-for-bit the same
// value a scalar `box_blur.wgsl` over that lane would produce (a vec2 add is two
// independent scalar adds in the same order). H then V, one axis per dispatch.

struct Params {
    width: u32,
    height: u32,
    radius: u32,
    axis: u32,    // 0 = horizontal sweep, 1 = vertical sweep
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> input_buf: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> output_buf: array<vec2<f32>>;

// Pixels of a line one invocation writes. `spatial.rs` sizes the dispatch by it.
const RUN: i32 = 32;

// The pixel at `c` along the swept axis of `line`.
fn index(line: i32, c: i32) -> u32 {
    if (params.axis == 0u) {
        return u32(line) * params.width + u32(c);
    }
    return u32(c) * params.width + u32(line);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    var dim = i32(params.width);
    var lines = params.height;
    if (params.axis == 1u) {
        dim = i32(params.height);
        lines = params.width;
    }
    let runs = u32((dim + RUN - 1) / RUN);
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= lines * runs) {
        return;
    }
    let line = i32(i / runs);
    let first = i32(i % runs) * RUN;
    let end = min(dim, first + RUN);
    let r = i32(params.radius);

    // The window of the run's first pixel, [max(0, c - r) ..= min(dim - 1, c + r)].
    var lo = max(0, first - r);
    var hi = min(dim - 1, first + r);
    var acc: vec2<f32> = vec2<f32>(0.0, 0.0);
    for (var c: i32 = lo; c <= hi; c = c + 1) {
        acc = acc + input_buf[index(line, c)];
    }
    output_buf[index(line, first)] = acc / f32(hi - lo + 1);

    // Then slide it: one sample leaves and one enters, unless at the border,
    // where the window shrinks and the count is its exact length.
    for (var c: i32 = first + 1; c < end; c = c + 1) {
        if (c - r > lo) {
            acc = acc - input_buf[index(line, lo)];
            lo = lo + 1;
        }
        if (c + r < dim) {
            hi = hi + 1;
            acc = acc + input_buf[index(line, hi)];
        }
        output_buf[index(line, c)] = acc / f32(hi - lo + 1);
    }
}
