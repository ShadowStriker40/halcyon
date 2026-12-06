// Halcyon Optional Bad Apple Luminance Material Mask Shader (WGSL)
// Projects a video mask with aspect-ratio preservation through shell material alpha
// while preserving native backdrop blur and elevation shadows.

struct BadAppleUniforms {
    video_ratio: f32,
    screen_ratio: f32,
    opacity: f32,
    invert_mask: f32,
};

@group(0) @binding(0)
var<uniform> ba: BadAppleUniforms;
@group(0) @binding(1)
var shell_tex: texture_2d<f32>;
@group(0) @binding(2)
var mask_tex: texture_2d<f32>;
@group(0) @binding(3)
var linear_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(pos[idx], 0.0, 1.0);
    out.uv = vec2<f32>((pos[idx].x + 1.0) * 0.5, (1.0 - pos[idx].y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let src = textureSampleLevel(shell_tex, linear_sampler, in.uv, 0.0);
    var scale = vec2<f32>(1.0, 1.0);
    if ba.screen_ratio > ba.video_ratio {
        scale.x = ba.screen_ratio / max(ba.video_ratio, 0.001);
    } else {
        scale.y = ba.video_ratio / max(ba.screen_ratio, 0.001);
    }

    let uv = (in.uv - vec2<f32>(0.5)) * scale + vec2<f32>(0.5);
    let in_bounds = uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0;
    let sample_uv = select(vec2<f32>(0.01, 0.01), uv, in_bounds);
    let luma = textureSampleLevel(mask_tex, linear_sampler, sample_uv, 0.0).r;

    let mask_alpha = select(1.0 - luma, luma, ba.invert_mask > 0.5);
    return src * mask_alpha * ba.opacity;
}
