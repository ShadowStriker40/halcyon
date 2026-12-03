// Halcyon Liquid Quartz Frame & Extruding Drawer SDF Compositor (WGSL / DX12)
// Implements true circular-arc smooth minimum (smin), flush-outer smooth maximum
// (smax_sharp_a), border sink pockets, fwidth anti-aliasing, specular hairline,
// and subtle monochromatic optical noise.

struct LiquidRectUniform {
    // xy = center (px), zw = half_size (px)
    center_half: vec4<f32>,
    // tr, br, bl, tl corner radii (px)
    radii: vec4<f32>,
    // x = wave_amp, y = wave_phase, z = exclude_mask_bits, w = reserved
    motion_props: vec4<f32>,
};

struct LiquidFrameUniforms {
    screen_size: vec2<f32>,
    smooth_factor: f32,
    rect_count: u32,
    // Smoked-quartz surface tint RGBA
    surface_color: vec4<f32>,
    // Top-inner specular light hairline RGBA
    specular_color: vec4<f32>,
    // left, right, top, bottom frame thickness (px)
    frame_borders: vec4<f32>,
    // x = inner_radius, y = frame_enabled (>0.5), z = noise_intensity, w = backdrop_blur_mix (0..1)
    frame_params: vec4<f32>,
    rects: array<LiquidRectUniform, 16>,
};

@group(0) @binding(0)
var<uniform> u: LiquidFrameUniforms;
@group(0) @binding(1)
var backdrop_tex: texture_2d<f32>;
@group(0) @binding(2)
var backdrop_sampler: sampler;

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    return vec4<f32>(pos[idx], 0.0, 1.0);
}

fn sd_box(p: vec2<f32>, half_size: vec2<f32>) -> f32 {
    let d = abs(p) - half_size;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}

fn sd_rounded_box4(p: vec2<f32>, half_size: vec2<f32>, r4: vec4<f32>) -> f32 {
    // r4 = (top_right, bottom_right, bottom_left, top_left)
    let rx = select(r4.wz, r4.xy, p.x > 0.0);
    let r = select(rx.x, rx.y, p.y > 0.0);
    let q = abs(p) - half_size + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

// True circular-arc smooth minimum: deviates strictly inside a < k && b < k.
fn smin_circular(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.001 {
        return min(a, b);
    }
    return max(k, min(a, b)) - length(max(vec2<f32>(k) - vec2<f32>(a, b), vec2<f32>(0.0)));
}

// Circular smooth max preserving sharp outer boundary at a = 0.
fn smax_sharp_a(a: f32, b: f32, k: f32) -> f32 {
    let sm = min(-k, max(a, b)) + length(max(vec2<f32>(a, b) + vec2<f32>(k), vec2<f32>(0.0)));
    let blend = (sm - max(a, b)) * smoothstep(0.0, k * 0.5, -a);
    return max(a, b) + blend;
}

fn hash_noise(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453) - 0.5;
}

@fragment
fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = frag_coord.xy;
    let k = u.smooth_factor;
    let count = min(u.rect_count, 16u);

    var merged_sdf: f32 = 1e6;
    for (var i: u32 = 0u; i < count; i = i + 1u) {
        let r = u.rects[i];
        let p = pixel - r.center_half.xy;
        let wave = sin(p.x * 0.045 + r.motion_props.y) * r.motion_props.x;
        let d_rect = sd_rounded_box4(p + vec2<f32>(0.0, wave), r.center_half.zw, r.radii);
        merged_sdf = smin_circular(merged_sdf, d_rect, k);
    }

    if u.frame_params.y > 0.5 {
        let bl = u.frame_borders.x;
        let br = u.frame_borders.y;
        let bt = u.frame_borders.z;
        let bb = u.frame_borders.w;

        let outer_half = u.screen_size * 0.5;
        let d_outer = sd_box(pixel - outer_half, outer_half) - 1.0;

        let inner_min = vec2<f32>(bl, bt);
        let inner_max = max(u.screen_size - vec2<f32>(br, bb), inner_min + vec2<f32>(2.0));
        let inner_center = (inner_min + inner_max) * 0.5;
        let inner_half = (inner_max - inner_min) * 0.5;

        // Border sink pocket onset: half the circular smin gap-closing distance.
        let pre_off = k * (2.0 - sqrt(2.0)) * 0.5;
        var sink_val: f32 = 0.0;
        let lat_span = k * 2.0;

        for (var i: u32 = 0u; i < count; i = i + 1u) {
            let r = u.rects[i];
            let ctr = r.center_half.xy;
            let sh = r.center_half.zw;

            let top_pen = clamp(inner_min.y - (ctr.y + sh.y) - pre_off, 0.0, bt);
            let bot_pen = clamp((ctr.y - sh.y) - inner_max.y - pre_off, 0.0, bb);
            let left_pen = clamp(inner_min.x - (ctr.x + sh.x) - pre_off, 0.0, bl);
            let right_pen = clamp((ctr.x - sh.x) - inner_max.x - pre_off, 0.0, br);

            let h_lat = max(abs(pixel.x - ctr.x) - sh.x, 0.0);
            let v_lat = max(abs(pixel.y - ctr.y) - sh.y, 0.0);

            let top_zone = 1.0 - smoothstep(inner_min.y, inner_min.y + k, pixel.y);
            let bot_zone = smoothstep(inner_max.y - k, inner_max.y, pixel.y);
            let left_zone = 1.0 - smoothstep(inner_min.x, inner_min.x + k, pixel.x);
            let right_zone = smoothstep(inner_max.x - k, inner_max.x, pixel.x);

            let sink = max(
                max(top_pen * smoothstep(lat_span, 0.0, h_lat) * top_zone,
                    bot_pen * smoothstep(lat_span, 0.0, h_lat) * bot_zone),
                max(left_pen * smoothstep(lat_span, 0.0, v_lat) * left_zone,
                    right_pen * smoothstep(lat_span, 0.0, v_lat) * right_zone)
            );
            sink_val = max(sink_val, sink);
        }

        let inner_r = u.frame_params.x;
        let d_inner = sd_rounded_box4(pixel - inner_center, inner_half, vec4<f32>(inner_r)) - sink_val;
        let min_thick = min(min(bt, bb), min(bl, br));
        let k_frame = clamp(min(k, min_thick - 1.0), 1.0, max(k, 1.0));
        let d_frame = smax_sharp_a(d_outer, -d_inner, k_frame);
        merged_sdf = smin_circular(merged_sdf, d_frame, k);
    }

    let fw = max(fwidth(merged_sdf), 0.75);
    let coverage = 1.0 - smoothstep(-fw, fw, merged_sdf);
    if coverage <= 0.001 {
        discard;
    }

    // Sample Dual-Kawase blurred backdrop when blur passes are active (0.0 in LowEnd/Gaming mode).
    let uv = clamp(pixel / max(u.screen_size, vec2<f32>(1.0)), vec2<f32>(0.0), vec2<f32>(1.0));
    let blur_rgb = textureSampleLevel(backdrop_tex, backdrop_sampler, uv, 0.0).rgb;
    let blur_mix = clamp(u.frame_params.w, 0.0, 0.85);

    // Subtle 1px inner specular rim + monochromatic optical noise for smoked-quartz tactility.
    let rim = (1.0 - smoothstep(0.0, 1.5, abs(merged_sdf + 0.75))) * u.specular_color.a;
    let grain = hash_noise(pixel) * u.frame_params.z;
    let tinted = mix(u.surface_color.rgb, blur_rgb, blur_mix);
    let base_rgb = clamp(tinted + vec3<f32>(grain), vec3<f32>(0.0), vec3<f32>(1.0));
    let rgb = mix(base_rgb, u.specular_color.rgb, rim);
    let alpha = coverage * u.surface_color.a;

    // Premultiplied alpha output for Windows 11 DirectComposition swapchain.
    return vec4<f32>(rgb * alpha, alpha);
}
