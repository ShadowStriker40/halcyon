// Halcyon Instanced SDF UI Primitives, Ring Gauges & R8Unorm Glyph/Icon Atlas Shader (WGSL / DX12)
// Outputs premultiplied RGBA compatible with Windows 11 DirectComposition swapchains.

struct UiScreenUniforms {
    screen_size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> screen: UiScreenUniforms;
@group(0) @binding(1)
var atlas_tex: texture_2d<f32>;
@group(0) @binding(2)
var atlas_sampler: sampler;
@group(0) @binding(3)
var sprite_tex: texture_2d<f32>;

struct InstanceIn {
    @location(0) rect_xywh: vec4<f32>,
    @location(1) uv_xywh: vec4<f32>,
    @location(2) fill_color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    // x = corner_radius_px, y = border_width_px, z = mode (0=rect, 1=ring, 2=glyph_atlas, 3=rgba_sprite, 4=m3_shape), w = shadow_blur_px
    @location(4) params: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) fill_color: vec4<f32>,
    @location(4) border_color: vec4<f32>,
    @location(5) params: vec4<f32>,
    @location(6) ring_data: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let c = corners[vid];
    let shadow_pad = select(0.0, inst.params.w * 2.0, inst.params.z < 0.5 && inst.params.w > 0.1);
    let origin = inst.rect_xywh.xy - vec2<f32>(shadow_pad);
    let size = inst.rect_xywh.zw + vec2<f32>(shadow_pad * 2.0);
    let px = origin + c * size;

    let ndc_x = (px.x / max(screen.screen_size.x, 1.0)) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y / max(screen.screen_size.y, 1.0)) * 2.0;

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.half_size = inst.rect_xywh.zw * 0.5;
    out.local_px = px - (inst.rect_xywh.xy + out.half_size);
    out.uv = mix(inst.uv_xywh.xy, inst.uv_xywh.zw, c);
    out.fill_color = inst.fill_color;
    out.border_color = inst.border_color;
    out.params = inst.params;
    out.ring_data = inst.uv_xywh;
    return out;
}

fn sd_rounded_rect(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

fn eval_m3_polar_radius(theta: f32, shape_id: f32) -> f32 {
    let id = i32(round(shape_id));
    if id == 1 {
        let c4 = pow(abs(cos(theta)), 4.0);
        let s4 = pow(abs(sin(theta)), 4.0);
        return 0.88 * pow(max(c4 + s4, 0.0001), -0.25);
    }
    if id == 2 {
        return 0.82 + 0.14 * cos(8.0 * theta);
    }
    if id == 3 {
        return 0.78 + 0.16 * abs(cos(5.0 * theta));
    }
    if id == 4 {
        let sector = 1.25663706;
        let half_sec = 0.62831853;
        let a = theta + 1.5707963;
        let wrapped = a - sector * floor(a / sector) - half_sec;
        let poly = 0.80901699 / max(cos(wrapped), 0.35);
        return mix(poly * 0.88, 0.88, 0.18);
    }
    return 0.80 + 0.17 * cos(4.0 * theta);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let mode = in.params.z;

    // Mode 4: Material 3 morphing expressive polar shape (Clover4, Squircle, Flower8, Starburst10, Pentagon).
    if mode > 3.5 {
        let r_px = max(min(in.half_size.x, in.half_size.y), 1.0);
        let p = in.local_px / r_px;
        let theta = atan2(p.y, p.x) + in.ring_data.w;
        let ra = eval_m3_polar_radius(theta, in.ring_data.x);
        let rb = eval_m3_polar_radius(theta, in.ring_data.y);
        let target_r = mix(ra, rb, clamp(in.ring_data.z, 0.0, 1.0));
        let d = (length(p) - target_r) * r_px;
        let aa = 0.85;
        let cov = 1.0 - smoothstep(-aa, aa, d);
        if cov <= 0.002 {
            discard;
        }
        let bw = in.params.y;
        let border_mix = select(0.0, smoothstep(-bw - aa, -bw + aa, d), bw > 0.05);
        let col = mix(in.fill_color, in.border_color, border_mix * in.border_color.a);
        let alpha = cov * col.a;
        if alpha <= 0.002 {
            discard;
        }
        return vec4<f32>(col.rgb * alpha, alpha);
    }

    // Mode 3: Full-color RGBA8 native app icon or game sprite quad from SpriteAtlas.
    if mode > 2.5 {
        let texel = textureSampleLevel(sprite_tex, atlas_sampler, in.uv, 0.0);
        let alpha = texel.a * in.fill_color.a;
        if alpha <= 0.002 {
            discard;
        }
        let rgb = texel.rgb * in.fill_color.rgb;
        return vec4<f32>(rgb * alpha, alpha);
    }

    // Mode 2: R8Unorm glyph or uniform-stroke vector icon quad from GlyphAtlas.
    if mode > 1.5 {
        let cov = textureSampleLevel(atlas_tex, atlas_sampler, in.uv, 0.0).r;
        let alpha = cov * in.fill_color.a;
        if alpha <= 0.002 {
            discard;
        }
        return vec4<f32>(in.fill_color.rgb * alpha, alpha);
    }

    // Mode 1: Circular progress ring / telemetry arc gauge.
    if mode > 0.5 {
        let radius = min(in.half_size.x, in.half_size.y) - in.ring_data.z * 0.5 - 1.0;
        let thickness = max(in.ring_data.z, 1.5);
        let dist_ring = abs(length(in.local_px) - radius) - thickness * 0.5;
        let aa = 0.75;
        let ring_cov = 1.0 - smoothstep(-aa, aa, dist_ring);
        if ring_cov <= 0.002 {
            discard;
        }

        // Angle clockwise from 12 o'clock (-Y axis), normalized to [0, 2*PI).
        var angle = atan2(in.local_px.x, -in.local_px.y);
        if angle < 0.0 {
            angle = angle + 6.283185307;
        }
        let sweep = clamp(in.ring_data.y, 0.0, 6.283185307);
        let in_arc = select(0.0, 1.0, angle <= sweep);

        let track_col = in.border_color;
        let active_col = in.fill_color;
        let col = mix(track_col, active_col, in_arc);
        let alpha = ring_cov * col.a;
        if alpha <= 0.002 {
            discard;
        }
        return vec4<f32>(col.rgb * alpha, alpha);
    }

    // Mode 0: Anti-aliased SDF rounded rect / pill with optional border & soft analytic shadow.
    let d = sd_rounded_rect(in.local_px, in.half_size, in.params.x);
    let aa = 0.75;
    let fill_cov = 1.0 - smoothstep(-aa, aa, d);

    var out_rgb = vec3<f32>(0.0);
    var out_a: f32 = 0.0;

    if in.params.w > 0.1 && d > -aa {
        let shadow_alpha = exp(-max(d, 0.0) * 1.4 / in.params.w) * 0.32 * in.fill_color.a;
        out_a = shadow_alpha;
    }

    if fill_cov > 0.001 {
        let bw = in.params.y;
        let border_mix = select(0.0, smoothstep(-bw - aa, -bw + aa, d), bw > 0.05);
        let col = mix(in.fill_color, in.border_color, border_mix * in.border_color.a);
        let fg_a = fill_cov * col.a;
        out_rgb = col.rgb * fg_a + out_rgb * (1.0 - fg_a);
        out_a = fg_a + out_a * (1.0 - fg_a);
    }

    if out_a <= 0.002 {
        discard;
    }
    return vec4<f32>(out_rgb, out_a);
}
