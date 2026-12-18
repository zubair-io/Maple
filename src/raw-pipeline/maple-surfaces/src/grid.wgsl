struct Globals {
    viewport: vec2<f32>,
    ring: f32,
    unused: f32,
    placeholder: vec4<f32>,
    failed: vec4<f32>,
    selection: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct Tile {
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) layer: u32,
    @location(3) kind: u32,
    @location(4) selected: u32,
    @location(5) radius: f32,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) layer: u32,
    @location(4) @interpolate(flat) kind: u32,
    @location(5) @interpolate(flat) selected: u32,
    @location(6) @interpolate(flat) radius: f32,
}

@vertex
fn vs(@builtin(vertex_index) vertex: u32, tile: Tile) -> Varyings {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vertex];
    let pixel = tile.rect.xy + corner * tile.rect.zw;
    var out: Varyings;
    out.position = vec4<f32>(
        pixel.x / globals.viewport.x * 2.0 - 1.0,
        1.0 - pixel.y / globals.viewport.y * 2.0,
        0.0,
        1.0,
    );
    out.local = corner * tile.rect.zw;
    out.size = tile.rect.zw;
    out.uv = mix(tile.uv.xy, tile.uv.zw, corner);
    out.layer = tile.layer;
    out.kind = tile.kind;
    out.selected = tile.selected;
    out.radius = tile.radius;
    return out;
}

fn rounded_box(point: vec2<f32>, half: vec2<f32>, radius: f32) -> f32 {
    let q = abs(point) - half + vec2<f32>(radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

@fragment
fn fs(in: Varyings) -> @location(0) vec4<f32> {
    let half = in.size * 0.5;
    let distance = rounded_box(in.local - half, half, in.radius);
    let coverage = clamp(0.5 - distance, 0.0, 1.0);
    let sampled = textureSampleLevel(atlas, atlas_sampler, in.uv, i32(in.layer), 0.0);
    var colour = globals.placeholder;
    if in.kind == 0u {
        colour = vec4<f32>(sampled.rgb, 1.0);
    } else if in.kind == 2u {
        colour = globals.failed;
    }
    if in.selected == 1u && distance > -globals.ring {
        colour = globals.selection;
    }
    return vec4<f32>(colour.rgb * coverage, coverage);
}
