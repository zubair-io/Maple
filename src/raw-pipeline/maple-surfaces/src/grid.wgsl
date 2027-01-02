struct Globals {
    viewport: vec2<f32>,
    ring: f32,
    unused: f32,
    placeholder: vec4<f32>,
    failed: vec4<f32>,
    selection: vec4<f32>,
    background: vec4<f32>,
}

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
@group(0) @binding(3) var wholes: texture_2d_array<f32>;
@group(0) @binding(4) var marks: texture_2d_array<f32>;
@group(0) @binding(5) var labels: texture_2d_array<f32>;

struct Tile {
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) layer: u32,
    @location(3) kind: u32,
    @location(4) selected: u32,
    @location(5) radius: f32,
    // Alpha, opacity and margin: see TileInstance.
    @location(6) blend: vec3<f32>,
    @location(7) turned: u32,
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
    @location(7) @interpolate(flat) blend: vec3<f32>,
    @location(8) @interpolate(flat) bounds: vec4<f32>,
    // Where a pixel that covers several texels looks for them.
    @location(9) @interpolate(flat) spread: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) vertex: u32, tile: Tile) -> Varyings {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vertex];
    let place = corner * (tile.rect.zw + vec2<f32>(max(tile.blend.z, 0.0)));
    let pixel = tile.rect.xy + place;
    var out: Varyings;
    out.position = vec4<f32>(
        pixel.x / globals.viewport.x * 2.0 - 1.0,
        1.0 - pixel.y / globals.viewport.y * 2.0,
        0.0,
        1.0,
    );
    out.local = place;
    out.size = tile.rect.zw;
    let upright = max(tile.rect.zw, vec2<f32>(0.001));
    let is_turned = tile.turned == 1u;
    let size = select(upright, upright.yx, is_turned);
    out.uv = mix(tile.uv.xy, tile.uv.zw, select(place, place.yx, is_turned) / size);
    out.bounds = tile.uv;
    var texture = vec2<f32>(textureDimensions(atlas));
    if tile.kind == KIND_WHOLE {
        texture = vec2<f32>(textureDimensions(wholes));
    } else if tile.kind == KIND_MARK {
        texture = vec2<f32>(textureDimensions(marks));
    } else if tile.kind == KIND_LABEL {
        texture = vec2<f32>(textureDimensions(labels));
    }
    let per_pixel = (tile.uv.zw - tile.uv.xy) / size;
    let per_side = per_pixel * texture;
    let texels = max(per_side.x, per_side.y);
    out.spread = select(vec2<f32>(0.0), per_pixel * 0.25, texels > 1.3);
    out.layer = tile.layer;
    out.kind = tile.kind;
    out.selected = tile.selected;
    out.radius = tile.radius;
    out.blend = tile.blend;
    return out;
}

fn rounded_box(point: vec2<f32>, half: vec2<f32>, radius: f32) -> f32 {
    let q = abs(point) - half + vec2<f32>(radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn picture(in: Varyings, offset: vec2<f32>) -> vec4<f32> {
    let uv = clamp(in.uv + offset, in.bounds.xy, in.bounds.zw);
    if in.kind == KIND_WHOLE {
        return textureSampleLevel(wholes, atlas_sampler, uv, i32(in.layer), 0.0);
    }
    if in.kind == KIND_MARK {
        return textureSampleLevel(marks, atlas_sampler, uv, 0, 0.0);
    }
    if in.kind == KIND_LABEL {
        return textureSampleLevel(labels, atlas_sampler, uv, i32(in.layer), 0.0);
    }
    return textureSampleLevel(atlas, atlas_sampler, uv, i32(in.layer), 0.0);
}

// Four looks where the photo is drawn smaller than it is stored, so it does
// not shimmer while it changes size.
fn sampled(in: Varyings) -> vec4<f32> {
    if in.spread.x == 0.0 {
        return picture(in, vec2<f32>(0.0));
    }
    let across = vec2<f32>(in.spread.x, 0.0);
    let down = vec2<f32>(0.0, in.spread.y);
    let sum = picture(in, across + down) + picture(in, across - down)
        + picture(in, down - across) + picture(in, -across - down);
    return sum * 0.25;
}

@fragment
fn fs(in: Varyings) -> @location(0) vec4<f32> {
    let alpha = in.blend.x;
    let ground = globals.background.rgb;
    if in.kind == KIND_GROUND {
        return vec4<f32>(ground * alpha, alpha);
    }
    if in.kind == KIND_MARK || in.kind == KIND_LABEL {
        return sampled(in) * in.blend.y * alpha;
    }
    let half = in.size * 0.5;
    let distance = rounded_box(in.local - half, half, in.radius);
    var coverage = clamp(0.5 - distance, 0.0, 1.0) * in.blend.y;
    var colour = globals.placeholder.rgb;
    if in.kind == KIND_IMAGE || in.kind == KIND_WHOLE {
        colour = sampled(in).rgb;
    } else if in.kind == KIND_FAILED {
        colour = globals.failed.rgb;
    } else if in.kind == KIND_FRAME {
        colour = globals.selection.rgb;
        coverage *= clamp(distance + globals.ring + 0.5, 0.0, 1.0);
    }
    if in.selected == 1u && distance > -globals.ring {
        colour = globals.selection.rgb;
    }
    if in.blend.z >= 0.0 {
        return vec4<f32>(mix(ground, colour, coverage) * alpha, alpha);
    }
    return vec4<f32>(colour * coverage * alpha, coverage * alpha);
}
