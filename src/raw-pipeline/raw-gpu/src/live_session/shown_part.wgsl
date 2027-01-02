// Cuts the shown part out of the chain's final buffer: the pixels of a cropped
// photo without the margin the filters read, straightened if the crop is.
struct Params {
    dst_width: u32,
    dst_height: u32,
    src_width: u32,
    src_height: u32,
    // Shown -> buffer homography in centred, half-extent-normalized space.
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> dst: array<vec4<f32>>;

fn at(x: i32, y: i32) -> vec4<f32> {
    let cx = u32(clamp(x, 0, i32(params.src_width) - 1));
    let cy = u32(clamp(y, 0, i32(params.src_height) - 1));
    return src[cy * params.src_width + cx];
}

// The sampler of `present_chain.wgsl`: black beyond the photo, clamped taps at
// its border.
fn sample(sx: f32, sy: f32) -> vec4<f32> {
    let x = i32(floor(sx));
    let y = i32(floor(sy));
    if (x + 1 < 0 || y + 1 < 0 || x >= i32(params.src_width) || y >= i32(params.src_height)) {
        return vec4<f32>(0.0);
    }
    let fx = sx - floor(sx);
    let fy = sy - floor(sy);
    return mix(
        mix(at(x, y), at(x + 1, y), fx),
        mix(at(x, y + 1), at(x + 1, y + 1), fx),
        fy,
    );
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= params.dst_width || id.y >= params.dst_height) {
        return;
    }
    let n = vec3<f32>(
        (f32(id.x) + 0.5) / (f32(params.dst_width) * 0.5) - 1.0,
        (f32(id.y) + 0.5) / (f32(params.dst_height) * 0.5) - 1.0,
        1.0,
    );
    let w = dot(params.row2.xyz, n);
    let sx = (dot(params.row0.xyz, n) / w + 1.0) * (f32(params.src_width) * 0.5) - 0.5;
    let sy = (dot(params.row1.xyz, n) / w + 1.0) * (f32(params.src_height) * 0.5) - 0.5;
    dst[id.y * params.dst_width + id.x] = sample(sx, sy);
}
