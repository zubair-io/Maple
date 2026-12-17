// Shared Portra coefficients are emitted from raw-core into this module.
fn portra_matrix(rows: array<vec3<f32>, 3>, rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(rows[0], rgb), dot(rows[1], rgb), dot(rows[2], rgb));
}

fn portra_hash(value: u32) -> u32 {
    var x = value;
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    return x ^ (x >> 16u);
}

fn portra_site(x: i32, y: i32, channel: u32) -> f32 {
    let bits = portra_hash(portra_hash(bitcast<u32>(x)) ^ (bitcast<u32>(y) * 0x9e3779b9u) ^ channel);
    let sum = (bits & 255u) + ((bits >> 8u) & 255u) + ((bits >> 16u) & 255u) + (bits >> 24u);
    return (f32(sum) - 510.0) * 0.006765875;
}

fn portra_field(position: vec2<f32>, channel: u32) -> f32 {
    let base = vec2<i32>(floor(position));
    let f = fract(position);
    let a = mix(portra_site(base.x, base.y, channel), portra_site(base.x + 1, base.y, channel), f.x);
    let b = mix(portra_site(base.x, base.y + 1, channel), portra_site(base.x + 1, base.y + 1, channel), f.x);
    let inv = 1.0 - f;
    let weights = f * f + inv * inv;
    return mix(a, b, f.y) / sqrt(weights.x * weights.y);
}

fn portra_positive(density: vec3<f32>) -> vec3<f32> {
    var stops: vec3<f32>;
    for (var c = 0u; c < 3u; c++) {
        var low = 0u;
        var high = PORTRA_N - 1u;
        while (high - low > 1u) {
            let mid = (low + high) / 2u;
            if (PORTRA_NEUTRAL[mid][c] < density[c]) {
                low = mid;
            } else {
                high = mid;
            }
        }
        let a = PORTRA_NEUTRAL[low][c];
        let b = PORTRA_NEUTRAL[high][c];
        let t = (density[c] - a) / (b - a);
        stops[c] = PORTRA_STOPS[low] + t * (PORTRA_STOPS[high] - PORTRA_STOPS[low]);
    }
    return portra_matrix(PORTRA_TO_REC2020, 0.18 * exp2(portra_matrix(PORTRA_UNMIX, stops)));
}

fn portra_scene(rgb: vec3<f32>, pixel: vec2<f32>, pitch: f32, gain: f32) -> vec3<f32> {
    let response = portra_matrix(PORTRA_RESPONSE, rgb);
    let log_h = PORTRA_GRAY + log(max(response, vec3<f32>(1e-8)) / 0.18) / log(10.0);
    let position = clamp((log_h - PORTRA_START) / PORTRA_STEP, vec3<f32>(0.0), vec3<f32>(f32(PORTRA_N - 1u)));
    var p: vec3<f32>;
    for (var c = 0u; c < 3u; c++) {
        let lo = min(u32(position[c]), PORTRA_N - 2u);
        let a = PORTRA_COVERAGE[lo][c];
        p[c] = a + (position[c] - f32(lo)) * (PORTRA_COVERAGE[lo + 1u][c] - a);
    }
    let density = portra_matrix(PORTRA_ABSORPTION, p);
    let variance = p * (1.0 - p) / 512.0;
    var expected_density: vec3<f32>;
    for (var c = 0u; c < 3u; c++) {
        let row = PORTRA_ABSORPTION[c];
        expected_density[c] = density[c] - (0.5 * log(10.0)) * dot(row * row, variance);
    }
    let expected = portra_positive(expected_density);
    if (gain == 0.0) {
        return expected;
    }
    let spread = 20.0;
    let xy = (pixel + 0.5) * pitch / max(pitch, spread);
    let ref_pitch = 36000.0 / 2048.0;
    let strength = sqrt(ref_pitch * ref_pitch + 4.0 * spread * spread)
        / sqrt(pitch * pitch + 4.0 * spread * spread);
    let noise = vec3<f32>(portra_field(xy, 0u), portra_field(xy, 1u), portra_field(xy, 2u));
    let developed = sqrt(variance) * noise * (0.14 * strength);
    let sampled = portra_positive(expected_density + portra_matrix(PORTRA_ABSORPTION, developed));
    let luma = PORTRA_LUMA;
    let reference_y = dot(luma, expected);
    let sample_y = dot(luma, sampled);
    let peak = max(max(abs(expected.x), abs(expected.y)), abs(expected.z));
    var same_colour = expected + (sample_y - reference_y) / dot(luma, vec3<f32>(1.0));
    if (reference_y > 1e-4 * peak && sample_y > 0.0) {
        same_colour = expected * (sample_y / reference_y);
    }
    let balanced = same_colour + 0.15 * (sampled - same_colour);
    return expected + gain * (balanced - expected);
}

@group(0) @binding(4) var<storage, read> chart: array<vec4<f32>>;

fn film_record(light: f32, c: u32) -> f32 {
    let t = clamp(32.0 + 4.0 * log2(max(light, 1e-8) / 0.18), 0.0, 64.0);
    let i = min(u32(t), 63u);
    return mix(chart[i+2u][c], chart[i+3u][c], t-f32(i));
}

fn film_scene(rgb: vec3<f32>, pixel: vec2<f32>, pitch: f32, gain: f32) -> vec3<f32> {
    if (arrayLength(&chart) == 1u) {
        return portra_scene(rgb, pixel, pitch, gain);
    }
    let weights = chart[0].xyz;
    let sat = chart[0].w;
    let luma = dot(weights, rgb);
    let sigma = film_record(luma, 3u) * gain;
    var noise = vec3<f32>(0.0);
    if (sigma != 0.0) {
        let spread = chart[1].x;
        let xy = (pixel + 0.5) * pitch / max(pitch, spread);
        let ref_pitch = 36000.0 / 2048.0;
        let scale = sqrt(ref_pitch * ref_pitch + 4.0 * spread * spread)
            / sqrt(pitch * pitch + 4.0 * spread * spread);
        let mono = portra_field(xy, 3u);
        noise = vec3<f32>(mono);
        if (sat != 0.0) {
            noise += 0.15 * vec3<f32>(portra_field(xy, 0u), portra_field(xy, 1u), portra_field(xy, 2u));
        }
        noise = noise * sigma * scale;
    }
    if (sat == 0.0) {
        return vec3<f32>(0.18 * exp2(film_record(luma, 0u) + noise.x));
    }
    let stops = vec3<f32>(film_record(rgb.r, 0u), film_record(rgb.g, 1u), film_record(rgb.b, 2u));
    let pivot = vec3<f32>(dot(weights, stops));
    return 0.18 * exp2(pivot + sat * (stops - pivot) + noise);
}

@compute @workgroup_size(64)
fn main_portra(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>) {
    let i = gid.y * ng.x * 64u + gid.x;
    if (i >= params.count) {
        return;
    }
    let px = input_buf[i];
    let slope = 1.0 + (params.contrast / 100.0) * 0.5;
    let center = vec3<f32>(f32(i % params.width) + 0.5, f32(i / params.width) + 0.5, 1.0);
    let xy = vec2<f32>(dot(params.frame_x.xyz, center), dot(params.frame_y.xyz, center)) - 0.5;
    let simulated = agx_view(film_scene(px.rgb, xy, params.pitch, params.grain_gain), slope);
    var display = simulated;
    if (params.film_strength < 1.0) {
        let baseline = agx_view(px.rgb, slope);
        display = baseline + params.film_strength * (simulated - baseline);
    }
    output_buf[i] = vec4<f32>(display, px.a);
}
