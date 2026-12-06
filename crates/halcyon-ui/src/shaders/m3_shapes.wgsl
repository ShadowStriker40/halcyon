// Halcyon Material 3 Morphing Expressive Shapes Shader (WGSL / DX12)
// Evaluates polar signed-distance modulation smoothly morphing between:
//   0 = Clover4, 1 = Squircle, 2 = Flower8, 3 = Starburst10, 4 = Pentagon
// Outputs premultiplied RGBA compatible with DirectComposition swapchains.

struct M3ShapeUniforms {
    screen_size: vec2<f32>,
    center_px: vec2<f32>,
    radius_px: f32,
    shape_a: f32,
    shape_b: f32,
    morph_t: f32,
    rotation_rad: f32,
    border_px: f32,
    _pad0: f32,
    _pad1: f32,
    fill_color: vec4<f32>,
    border_color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: M3ShapeUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) px: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    let uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    out.px = uv * u.screen_size;
    return out;
}

fn eval_m3_polar_radius(theta: f32, shape_id: f32) -> f32 {
    let id = i32(round(shape_id));
    if id == 1 {
        // Squircle (superellipse n = 4)
        let c4 = pow(abs(cos(theta)), 4.0);
        let s4 = pow(abs(sin(theta)), 4.0);
        return 0.88 * pow(max(c4 + s4, 0.0001), -0.25);
    }
    if id == 2 {
        // Flower8 (8 soft petals)
        return 0.82 + 0.14 * cos(8.0 * theta);
    }
    if id == 3 {
        // Starburst10 (10-point expressive burst)
        return 0.78 + 0.16 * abs(cos(5.0 * theta));
    }
    if id == 4 {
        // Rounded Pentagon (5-sided regular polygon smoothed)
        let sector = 1.25663706; // 2*PI / 5
        let half_sec = 0.62831853;
        let a = theta + 1.5707963;
        let wrapped = a - sector * floor(a / sector) - half_sec;
        let poly = 0.80901699 / max(cos(wrapped), 0.35);
        return mix(poly * 0.88, 0.88, 0.18);
    }
    // Default 0: Clover4 (4-leaf scalloped clover)
    return 0.80 + 0.17 * cos(4.0 * theta);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let rel = in.px - u.center_px;
    let r_px = max(u.radius_px, 1.0);
    let p = rel / r_px;
    let theta = atan2(p.y, p.x) + u.rotation_rad;

    let ra = eval_m3_polar_radius(theta, u.shape_a);
    let rb = eval_m3_polar_radius(theta, u.shape_b);
    let target_r = mix(ra, rb, clamp(u.morph_t, 0.0, 1.0));
    let d = (length(p) - target_r) * r_px;

    let aa = 0.85;
    let cov = 1.0 - smoothstep(-aa, aa, d);
    if cov <= 0.002 {
        discard;
    }

    let bw = u.border_px;
    let border_mix = select(0.0, smoothstep(-bw - aa, -bw + aa, d), bw > 0.1);
    let col = mix(u.fill_color, u.border_color, border_mix * u.border_color.a);
    let alpha = cov * col.a;
    if alpha <= 0.002 {
        discard;
    }
    return vec4<f32>(col.rgb * alpha, alpha);
}
