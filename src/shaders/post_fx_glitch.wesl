// post_fx_glitch — NULL ROUTE full-screen pass. Author: NULL ROUTE team.
// Purpose: corruption made visible — horizontal glitch blocks, chromatic aberration,
// scanlines, static and a vignette; a brief tint when the player is hurt.
// Pipeline: Bevy FullscreenMaterial, runs in Core3d post-processing before tonemapping
// (HDR input). Budget: desktop GPUs, 4 texture samples per pixel, no loops.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var texture_sampler: sampler;

struct PostFx {
    // x glitch amount, y chromatic aberration, z scanline strength, w time (s)
    a: vec4<f32>,
    // x hurt, y vignette, z static noise, w flicker
    b: vec4<f32>,
}

@group(0) @binding(2) var<uniform> fx: PostFx;

// Corruption colour (sickly magenta), kept in sync with CORRUPTION_RGB in Rust.
const CORRUPT: vec3<f32> = vec3<f32>(1.0, 0.08, 0.55);
// Multiplier applied at the screen edges at full hurt: drains green, keeps red/magenta.
const HURT_TINT: vec3<f32> = vec3<f32>(1.6, 0.35, 0.8);
// Glitch blocks refresh this many times per second.
const GLITCH_RATE: f32 = 12.0;

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(screen_texture));
    let glitch = fx.a.x;
    let t = fx.a.w;
    let tq = floor(t * GLITCH_RATE);
    var uv = in.uv;

    // Horizontal tearing: a few bands slide sideways for a frame or two.
    let band = floor(uv.y * 28.0);
    let h = hash(vec2<f32>(band, tq));
    let tear = step(1.0 - glitch * 0.22, h) * (hash(vec2<f32>(band, tq + 7.0)) - 0.5) * 0.12 * glitch;
    uv.x = uv.x + tear;
    // Whole-frame jolt on strong flicker.
    let jolt = step(1.0 - fx.b.w * 0.04, hash(vec2<f32>(tq, 3.0))) * 0.02;
    uv.y = fract(uv.y + jolt);

    // Chromatic aberration grows toward the screen edges.
    let centre = uv - vec2<f32>(0.5);
    let ca = fx.a.y * (0.4 + dot(centre, centre) * 2.5) + abs(tear) * 0.4;
    let dir = normalize(centre + vec2<f32>(1e-5));
    let r = textureSample(screen_texture, texture_sampler, uv + dir * ca).r;
    let g = textureSample(screen_texture, texture_sampler, uv).g;
    let b = textureSample(screen_texture, texture_sampler, uv - dir * ca).b;
    let a = textureSample(screen_texture, texture_sampler, uv).a;
    var col = vec3<f32>(r, g, b);

    // Scanlines tied to the physical pixel rows.
    let line = 0.5 + 0.5 * sin(in.uv.y * dims.y * 3.14159);
    col = col * (1.0 - fx.a.z * line);

    // Static: magenta-tinted noise in torn bands, faint everywhere at high corruption.
    let n = hash(in.uv * dims + vec2<f32>(tq * 13.0, tq * 7.0));
    let in_tear = step(1e-4, abs(tear));
    col = col + CORRUPT * n * (fx.b.z * 0.25 + in_tear * glitch * 0.6);

    // Vignette, and a hurt tint that only reaches in from the edges. Both multiply, so a
    // near-black frame stays near-black (an additive tint would lift the whole image).
    let v = smoothstep(0.85, 0.25, length(centre * vec2<f32>(dims.x / dims.y, 1.0)));
    let edge = 1.0 - v;
    col = col * mix(vec3<f32>(1.0), HURT_TINT, fx.b.x * edge);
    col = col * mix(1.0, v, fx.b.y);

    return vec4<f32>(col, a);
}
