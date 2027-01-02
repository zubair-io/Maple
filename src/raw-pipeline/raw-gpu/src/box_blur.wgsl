// box_blur.wgsl — separable box blur of a SCALAR f32 plane, one axis per
// dispatch (epic #925 P2 wave 3b / #990). THE reusable spatial primitive the
// guided-filter stages (clarity / texture) and the P3 spatial filters build on.
//
// PARITY-CRITICAL — mirrors `raw_core::stages::blur::box_blur_channel` EXACTLY.
// raw-core runs a serial running accumulator whose window at column `x` (the
// horizontal sweep) spans `[max(0, x - r) ..= min(w - 1, x + r)]` and divides by
// the EXACT count of in-bounds samples in that span. This is a SHRINKING partial
// average at the borders — NOT zero-pad, NOT clamp-to-edge. The vertical sweep is
// the same with `(y, h)` substituted for `(x, w)`. raw-core does H then V (two
// `box_blur_channel`-internal sweeps); we expose ONE axis per dispatch so the
// caller chains H then V (the V dispatch reads the H output).
//
// Each invocation sums one window fresh and slides it along a short run, so a
// pixel costs a few samples whatever the radius: the tone mask's radius grows
// with the developed frame, and a cropped photo's is large (#6936). Restarting
// every run keeps the accumulator's rounding to a run's length; summation order
// is the only difference from raw-core — a ~1e-6..1e-5 effect, well under the
// 1e-4 parity gate.

struct Params {
    width: u32,
    height: u32,
    radius: u32,
    axis: u32,    // 0 = horizontal sweep, 1 = vertical sweep
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> input_buf: array<f32>;
@group(0) @binding(2) var<storage, read_write> output_buf: array<f32>;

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
    var acc: f32 = 0.0;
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
