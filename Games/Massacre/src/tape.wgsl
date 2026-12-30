struct Tape {
    time: f32,
    vhs: f32,
    grain: f32,
    padding: f32,
}

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> tape: Tape;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(xy * 2. - 1., 0., 1.);
}

fn random(p: vec3<f32>) -> f32 {
    let a = fract(p * vec3(0.1031, 0.1030, 0.0973));
    let b = a + dot(a, a.yzx + 33.33);
    return fract((b.x + b.y) * b.z);
}

fn sample_rgb(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(frame, linear_sampler, uv, 0.).rgb;
}

fn luma(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3(0.299, 0.587, 0.114));
}

@fragment
fn fs(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(frame));
    let uv = pixel.xy / size;
    let field = floor(tape.time * 30.);
    let line = floor(pixel.y);
    let jitter = random(vec3(line, field, 8.)) - 0.5;
    let grain = random(vec3(floor(pixel.xy), field)) - 0.5;
    var rgb = sample_rgb(uv);
    if tape.vhs > 0. {
        // A rolling tracking error bends a narrow group of lines together.
        let phase = fract(uv.y - tape.time * 0.113 + 0.24);
        let band = 1. - smoothstep(0., 0.034, abs(phase - 0.5));
        let shift = 0.25 * sin(uv.y * 19. + tape.time * 3.) + jitter * 0.62
                  + band * (1.7 + jitter * 3.);
        let pos = uv + vec2(shift * tape.vhs / size.x, 0.);
        let center = sample_rgb(pos);
        // Chroma trails behind the sharper luminance signal.
        let dx = vec2(1. / size.x, 0.);
        let bleed = 0.55 * sample_rgb(pos - 1.6 * dx)
                  + 0.30 * sample_rgb(pos - 3.8 * dx)
                  + 0.15 * sample_rgb(pos + 0.9 * dx);
        let chroma = bleed - vec3(luma(bleed));
        let scan = select(0.92, 1., (u32(line) & 1u) == 0u);
        let edge = uv * 2. - 1.;
        let falloff = 1. - 0.105 * dot(edge, edge);
        let signal = (vec3(luma(center)) + 0.89 * chroma) * scan * falloff;
        rgb = mix(rgb, signal + vec3(0.012 + jitter * 0.016 + band * grain * 0.11), tape.vhs);
    }
    let shadow = 1. - smoothstep(0.1, 0.85, luma(rgb));
    rgb += vec3(grain * tape.grain * (0.07 + 0.065 * shadow));
    return vec4(rgb, 1.);
}
