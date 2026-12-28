struct Scene {
    part: vec4<f32>,
    spot: vec4<f32>,
    window: vec4<f32>,
    mode: vec4<f32>,
    haze: vec4<f32>,
}

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
}

struct Flake {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) look: vec4<f32>,
    @location(2) @interpolate(flat) tint: vec4<f32>,
}

@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var picture: texture_2d<f32>;
@group(0) @binding(3) var blue: texture_2d<f32>;
@group(0) @binding(4) var red: texture_2d<f32>;
@group(0) @binding(5) var water: texture_2d<f32>;
@group(0) @binding(6) var gas: texture_2d<f32>;
@group(0) @binding(7) var drawings: texture_2d<f32>;

const DRAWN: f32 = 10.0;
const CELLS: vec2<f32> = vec2<f32>(6.0, 5.0);
const CELL: f32 = 128.0;

@vertex
fn corner(@builtin(vertex_index) index: u32) -> Corner {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Corner;
    out.position = vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    out.at = at;
    return out;
}

@vertex
fn piece(@builtin(vertex_index) index: u32, @location(0) place: vec4<f32>) -> Corner {
    let at = place.xy + place.zw * vec2<f32>(f32(index & 1u), f32(index >> 1u));
    var out: Corner;
    out.position = vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    out.at = at;
    return out;
}

fn to_linear(colour: vec3<f32>) -> vec3<f32> {
    let low = colour / 12.92;
    let high = pow((colour + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, colour <= vec3<f32>(0.04045));
}

struct Taps {
    share: vec4<f32>,
    low: vec2<f32>,
    high: vec2<f32>,
}

fn taps(at: vec2<f32>, size: vec2<f32>) -> Taps {
    let cell = at * size - 0.5;
    let base = floor(cell);
    let f = cell - base;
    let r = 1.0 - f;
    let w0 = r * r * r / 6.0;
    let w1 = (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0;
    let w3 = f * f * f / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let g0 = w0 + w1;
    let g1 = w2 + w3;
    var out: Taps;
    out.share = vec4<f32>(g0.x * g0.y, g1.x * g0.y, g0.x * g1.y, g1.x * g1.y);
    out.low = (base - 0.5 + w1 / g0) / size;
    out.high = (base + 1.5 + w3 / g1) / size;
    return out;
}

fn height(at: vec2<f32>, size: vec2<f32>) -> f32 {
    let t = taps(at, size);
    let a = textureSampleLevel(water, smooth_sampler, t.low, 0.0).r;
    let b = textureSampleLevel(water, smooth_sampler, vec2<f32>(t.high.x, t.low.y), 0.0).r;
    let c = textureSampleLevel(water, smooth_sampler, vec2<f32>(t.low.x, t.high.y), 0.0).r;
    let d = textureSampleLevel(water, smooth_sampler, t.high, 0.0).r;
    return dot(t.share, vec4<f32>(a, b, c, d));
}

fn cloud(at: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    let t = taps(at, size);
    let a = textureSampleLevel(gas, smooth_sampler, t.low, 0.0);
    let b = textureSampleLevel(gas, smooth_sampler, vec2<f32>(t.high.x, t.low.y), 0.0);
    let c = textureSampleLevel(gas, smooth_sampler, vec2<f32>(t.low.x, t.high.y), 0.0);
    let d = textureSampleLevel(gas, smooth_sampler, t.high, 0.0);
    return a * t.share.x + b * t.share.y + c * t.share.z + d * t.share.w;
}

fn inside_corners(at: vec2<f32>) -> f32 {
    let size = scene.window.xy;
    let radius = scene.window.z;
    let middle = size / 2.0;
    let outside = abs(at * size - middle) - middle + radius;
    let edge = (length(max(outside, vec2<f32>(0.0))) - radius) * scene.mode.w;
    return select(1.0, clamp(0.5 - edge, 0.0, 1.0), radius > 0.0);
}

fn film(at: vec2<f32>) -> vec3<f32> {
    let y = (textureSampleLevel(picture, smooth_sampler, at, 0.0).r * 255.0 - 16.0) / 219.0;
    let b = (textureSampleLevel(blue, smooth_sampler, at, 0.0).r * 255.0 - 128.0) / 224.0;
    let r = (textureSampleLevel(red, smooth_sampler, at, 0.0).r * 255.0 - 128.0) / 224.0;
    return clamp(
        vec3<f32>(y + 1.5748 * r, y - 0.187324 * b - 0.468124 * r, y + 1.8556 * b),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
}

@fragment
fn pixel(in: Corner) -> @location(0) vec4<f32> {
    var slope = vec2<f32>(0.0);
    if scene.mode.z > 0.0 {
        let size = vec2<f32>(textureDimensions(water));
        let at = scene.spot.xy + in.at * scene.spot.zw;
        let cell = 1.0 / size;
        slope = vec2<f32>(
            height(at + vec2<f32>(cell.x, 0.0), size) - height(at - vec2<f32>(cell.x, 0.0), size),
            height(at + vec2<f32>(0.0, cell.y), size) - height(at - vec2<f32>(0.0, cell.y), size),
        ) * scene.mode.z;
    }
    let bend = slope * 90.0 / scene.window.xy;
    let inside = clamp(in.at + bend, vec2<f32>(0.0), vec2<f32>(1.0));
    let at = scene.part.xy + inside * scene.part.zw;
    var colour: vec3<f32>;
    if scene.mode.x > 0.5 {
        colour = film(at);
    } else {
        colour = textureSampleLevel(picture, smooth_sampler, at, 0.0).rgb;
    }
    let light = dot(slope, vec2<f32>(-0.55, -0.83));
    let shine = light * 0.55 + pow(max(light * 2.2, 0.0), 3.0) * 0.8;
    colour = clamp(colour * (1.0 + shine * 0.9) + vec3<f32>(0.75, 0.9, 1.0) * max(shine, 0.0) * 0.22, vec3<f32>(0.0), vec3<f32>(1.0));
    if scene.mode.y > 0.5 {
        colour = to_linear(colour);
    }
    let opacity = scene.window.w * inside_corners(in.at);
    return vec4<f32>(colour * opacity, opacity);
}

@fragment
fn haze(in: Corner) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(gas));
    let seen = cloud(scene.haze.xy + in.at * scene.haze.zw, size);
    let grain = fract(sin(dot(in.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.547) - 0.5;
    let cover = clamp(seen.a, 0.0, 1.0);
    if cover < 0.002 {
        discard;
    }
    var colour = clamp(seen.rgb / cover + grain / 128.0, vec3<f32>(0.0), vec3<f32>(1.0));
    if scene.mode.y > 0.5 {
        colour = to_linear(colour);
    }
    let alpha = clamp(cover + grain / 200.0, 0.0, 1.0) * scene.window.w * inside_corners(in.at);
    return vec4<f32>(colour * alpha, alpha);
}

@vertex
fn flake(
    @builtin(vertex_index) index: u32,
    @location(0) place: vec4<f32>,
    @location(1) look: vec4<f32>,
    @location(2) tint: vec4<f32>,
) -> Flake {
    let at = vec2<f32>(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    var wide = tint.w;
    var soft = look.w;
    if look.z > DRAWN - 0.5 {
        let turned = cos(look.x);
        wide = wide * max(abs(turned), 0.16) * select(-1.0, 1.0, turned >= 0.0);
        soft = clamp(log2(CELL / max(place.z * 2.0 * scene.mode.w, 1.0)) + look.w * 0.6, 0.0, 4.0);
    }
    let flat_spot = at * vec2<f32>(wide, 1.0) * place.z;
    let c = cos(place.w);
    let s = sin(place.w);
    let spot = place.xy + vec2<f32>(c * flat_spot.x - s * flat_spot.y, s * flat_spot.x + c * flat_spot.y);
    let on_screen = spot / scene.window.xy;
    var out: Flake;
    out.position = vec4<f32>(on_screen.x * 2.0 - 1.0, 1.0 - on_screen.y * 2.0, 0.0, 1.0);
    out.at = at;
    out.look = vec4<f32>(look.xyz, soft);
    out.tint = tint;
    return out;
}

@fragment
fn speck(in: Flake) -> @location(0) vec4<f32> {
    let p = in.at;
    let shape = in.look.z;
    var colour = in.tint.rgb;
    var alpha = 0.0;
    var solid = 1.0;
    if shape > DRAWN - 0.5 {
        let number = round(shape - DRAWN);
        let row = floor(number / CELLS.x);
        let corner = vec2<f32>(number - row * CELLS.x, row);
        let seen = textureSampleLevel(drawings, smooth_sampler, (corner + p * 0.5 + 0.5) / CELLS, in.look.w);
        alpha = seen.a;
        let light = 0.91 + 0.13 * cos(in.look.x + p.x * 0.7);
        colour = seen.rgb / max(seen.a, 0.004) * colour * light;
    } else if shape < 2.5 {
        alpha = smoothstep(1.0, 0.15 + 0.5 * (1.0 - in.look.w), length(p));
    } else if shape < 3.5 {
        alpha = smoothstep(1.0, 0.2, abs(p.x)) * smoothstep(-1.0, 0.7, p.y) * smoothstep(1.0, 0.9, p.y);
    } else {
        let far = length(p);
        let fade = max(1.0 - far, 0.0);
        alpha = fade * fade * 0.55 + smoothstep(0.20, 0.06, far);
        colour = mix(colour, vec3<f32>(1.0, 1.0, 0.92), smoothstep(0.22, 0.0, far));
        solid = 0.0;
    }
    alpha = clamp(alpha, 0.0, 1.0) * in.look.y * scene.window.w;
    colour = clamp(colour, vec3<f32>(0.0), vec3<f32>(1.0));
    if scene.mode.y > 0.5 {
        colour = to_linear(colour);
    }
    return vec4<f32>(colour * alpha, alpha * solid);
}
