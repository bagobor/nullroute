// mat_env_surface — NULL ROUTE world surfaces (walls, floor, ceiling, racks, stacks).
// Author: NULL ROUTE team. Purpose: near-black panels with emissive data traces, the scan
// pulse wavefront and corruption tears. Extends StandardMaterial (forward pipeline), so
// muzzle flashes and the scan light still light the surface; fog comes from Bevy's
// post-lighting step.
// Budget: desktop GPUs (Metal/Vulkan/DX12), no texture samples, ~60 ALU ops per pixel.
// The branch on surface kind is uniform per draw (one material per kind), so it does not
// diverge within a warp. No shader-def variants beyond Bevy's own PREPASS_PIPELINE.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

/// Emission of a torn block between flecks (fraction of the magenta colour).
const TEAR_FLOOR: f32 = 0.06;
/// Peak emission of a static fleck.
const TEAR_FLECK_GAIN: f32 = 3.0;
/// Higher = fewer, smaller flecks.
const TEAR_FLECK_SHARPNESS: f32 = 6.0;

struct SurfaceParams {
    // rgb accent (linear), w = trace intensity
    accent: vec4<f32>,
    // xyz scan origin, w = wavefront radius
    scan: vec4<f32>,
    // x strength, y age, z ceiling height, w surface kind (0 wall, 1 floor, 2 ceiling, 3 rack, 4 stack)
    scan2: vec4<f32>,
    // x tear, y flicker, z glitch, w time
    corrupt: vec4<f32>,
    // rgb corruption colour, w = reduce-effects (1 = calm)
    magenta: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> surf: SurfaceParams;

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}

// Anti-aliased thin line at every integer of x.
fn grid_line(x: f32, width: f32) -> f32 {
    let d = abs(fract(x - 0.5) - 0.5);
    let aa = max(fwidth(x), 1e-4);
    return 1.0 - smoothstep(width, width + aa * 1.5, d);
}

// Anti-aliased horizontal band of half-width w centred on c.
fn band(y: f32, c: f32, w: f32) -> f32 {
    let aa = max(fwidth(y), 1e-4);
    return 1.0 - smoothstep(w, w + aa * 1.5, abs(y - c));
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    let wp = in.world_position.xyz;
    let n = normalize(in.world_normal);
    let t = surf.corrupt.w;
    let kind = i32(surf.scan2.w + 0.5);
    let ceil_h = surf.scan2.z;
    let calm = surf.magenta.w;
    // Coordinate running along a wall face.
    let along = select(wp.x, wp.z, abs(n.x) > 0.5);

    var trace = 0.0;   // accent emission
    var white = 0.0;   // white emission (LEDs, wavefront)
    var edges = 0.0;   // structural lines, revealed strongly by the scan

    if (kind == 0) {
        // Wall: panel seams every cell, trims near floor and ceiling, a dim mid seam.
        let seams = grid_line(along / 2.0, 0.006);
        let low = band(wp.y, 0.32, 0.018);
        let high = band(wp.y, ceil_h - 0.32, 0.018);
        let mid = band(wp.y, 1.45, 0.006);
        let lane = floor(along / 2.0) + floor(wp.y);
        // Data packets crawling along the low trim, one lane at a time.
        let pkt = fract(along * 0.045 - t * (0.12 + hash2(vec2<f32>(lane, 3.0)) * 0.1) + hash2(vec2<f32>(lane, 7.0)));
        let spike = smoothstep(0.965, 1.0, pkt);
        edges = seams * 0.6 + mid * 0.4 + low + high;
        trace = low * (0.22 + spike * 4.0) + high * 0.12 + seams * 0.05;
    } else if (kind == 1) {
        // Floor: cell grid plus sparse circuit runs with travelling pulses.
        let g = max(grid_line(wp.x / 2.0, 0.004), grid_line(wp.z / 2.0, 0.004));
        let row = floor(wp.z / 2.0);
        let run_on = step(0.72, hash2(vec2<f32>(row, 11.0)));
        let run = band(fract(wp.z / 2.0), 0.5, 0.008) * run_on;
        let pkt = smoothstep(0.97, 1.0, fract(wp.x * 0.03 - t * 0.2 + hash2(vec2<f32>(row, 5.0))));
        edges = g;
        trace = g * 0.035 + run * (0.1 + pkt * 3.0);
    } else if (kind == 2) {
        // Ceiling: dim cell grid and a light strip over every third row.
        let g = max(grid_line(wp.x / 2.0, 0.004), grid_line(wp.z / 2.0, 0.004));
        let strip = band(fract(wp.x / 2.0), 0.5, 0.02) * step(0.6, hash2(vec2<f32>(floor(wp.z / 2.0), 2.0)));
        edges = g;
        trace = g * 0.02 + strip * 0.35;
    } else if (kind == 3) {
        // Rack: glowing rim just under the top edge, slot lines on the sides. The rim is
        // masked to the vertical faces: the flat top sits at the same height and would
        // otherwise glow as one solid slab (and blow out under the scan).
        let side = 1.0 - abs(n.y);
        let top = band(wp.y, 1.08, 0.02) * side;
        let slots = grid_line(wp.y * 4.0, 0.02) * step(wp.y, 1.0) * step(0.1, wp.y);
        edges = top + slots * side;
        trace = top * 0.8 + slots * side * 0.08;
    } else {
        // Server stack: a field of blinking status LEDs.
        let side = 1.0 - abs(n.y);
        let cell = vec2<f32>(floor(along * 5.0), floor(wp.y * 7.0));
        let local = vec2<f32>(fract(along * 5.0), fract(wp.y * 7.0));
        let led_shape = (1.0 - smoothstep(0.08, 0.16, abs(local.x - 0.5))) * (1.0 - smoothstep(0.08, 0.2, abs(local.y - 0.5)));
        let rate = 0.5 + hash2(cell) * 3.0;
        let on = step(0.62, hash2(cell + vec2<f32>(floor(t * rate), 0.0)));
        let is_white = step(0.9, hash2(cell + vec2<f32>(4.0, 9.0)));
        let u = grid_line(along / 2.0, 0.01);
        edges = u + band(wp.y, 0.1, 0.02);
        trace = led_shape * on * (1.0 - is_white) * 1.6 * side + u * 0.1;
        white = led_shape * on * is_white * 1.2 * side;
    }

    // Scan pulse: a bright wavefront plus a lingering reveal of edges inside it.
    let strength = surf.scan2.x;
    let d = distance(wp, surf.scan.xyz);
    let r = surf.scan.w;
    let front = exp(-pow((d - r) / 0.55, 2.0)) * strength;
    let inside = step(d, r) * strength * clamp(1.0 - d / 26.0, 0.0, 1.0);
    trace = trace * (1.0 + inside * 2.0) + edges * inside * 0.9;
    white = white + front * (0.6 + edges * 3.0);

    // Corruption: torn blocks of magenta static, chunks that drop to wireframe.
    let tear = surf.corrupt.x * (1.0 - calm * 0.7);
    let flick = surf.corrupt.y * (1.0 - calm);
    let tq = floor(t * 7.0);
    let block = floor(wp * vec3<f32>(1.3, 3.5, 1.3));
    let torn = step(1.0 - tear * 0.16, hash3(block + vec3<f32>(tq * 0.37, 0.0, 0.0)));
    let stat = hash3(floor(wp * 38.0) + vec3<f32>(tq));
    let chunk = floor(wp.xz / 12.0);
    let blink = step(hash2(chunk + vec2<f32>(floor(t * 2.5), 1.0)), flick * 0.12);

    let accent = surf.accent.rgb * surf.accent.w;
    var emissive = accent * trace + vec3<f32>(white) * mix(vec3<f32>(1.0), surf.accent.rgb, 0.35) * surf.accent.w;
    // Torn blocks go dark, shot through with sparse bright flecks: a hole in the wall,
    // not a lamp.
    let fleck = pow(stat, TEAR_FLECK_SHARPNESS) * TEAR_FLECK_GAIN;
    emissive = mix(emissive, surf.magenta.rgb * (TEAR_FLOOR + fleck), torn);
    emissive = mix(emissive, accent * edges * 1.5, blink);
    // alpha 0: emission is display-referred and not scaled by camera exposure.
    pbr_input.material.emissive = vec4<f32>(pbr_input.material.emissive.rgb + emissive, 0.0);
    pbr_input.material.base_color = vec4<f32>(
        pbr_input.material.base_color.rgb * (1.0 - torn) * (1.0 - blink),
        pbr_input.material.base_color.a
    );

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr_input);
} @else {
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
}
    return out;
}
