//! Instanced GPU UI primitive batching (`UiInstanceRaw` + `UiDrawList`) matching `ui_primitives.wgsl`.

use bytemuck::{Pod, Zeroable};

/// Screen dimensions uniform bound at `@group(0) @binding(0)` in `ui_primitives.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct UiScreenUniforms {
    pub screen_size: [f32; 2],
    pub _pad: [f32; 2],
}

/// 80-byte (`5 * vec4<f32>`) instanced draw primitive for `ui_primitives.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
pub struct UiInstanceRaw {
    /// `(x, y, width, height)` in window pixels.
    pub rect_xywh: [f32; 4],
    /// Atlas UV `(u0, v0, u1, v1)` for mode 2, or ring `(start_rad, sweep_rad, thickness_px, 0.0)` for mode 1.
    pub uv_xywh: [f32; 4],
    /// Primary fill or text/icon tint RGBA `[0.0..=1.0]`.
    pub fill_color: [f32; 4],
    /// Border RGBA (mode 0) or inactive ring track RGBA (mode 1).
    pub border_color: [f32; 4],
    /// `(corner_radius_px, border_width_px, mode, shadow_blur_px)`.
    pub params: [f32; 4],
}

impl UiInstanceRaw {
    /// Vertex buffer layout description for instanced drawing in `wgpu 27`.
    #[must_use]
    pub const fn vertex_buffer_layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

/// Ergonomic per-frame draw list collecting batched SDF pills, rings, dividers, and atlas quads.
#[derive(Debug, Clone, Default)]
pub struct UiDrawList {
    instances: Vec<UiInstanceRaw>,
}

impl UiDrawList {
    /// Creates an empty draw list with pre-allocated capacity.
    #[must_use]
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            instances: Vec::with_capacity(cap),
        }
    }

    /// Clears all queued primitives while retaining backing memory.
    pub fn clear(&mut self) {
        self.instances.clear();
    }

    /// Returns queued instances as a slice ready for `queue.write_buffer`.
    #[must_use]
    pub fn as_slice(&self) -> &[UiInstanceRaw] {
        &self.instances
    }

    /// Returns total instance count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    /// Returns `true` when no instances are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Pushes an anti-aliased SDF rounded rectangle / pill.
    #[allow(clippy::too_many_arguments)]
    pub fn push_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill_color: [f32; 4],
        border_width: f32,
        border_color: [f32; 4],
        shadow_blur: f32,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.instances.push(UiInstanceRaw {
            rect_xywh: [x, y, w, h],
            uv_xywh: [0.0; 4],
            fill_color,
            border_color,
            params: [radius, border_width, 0.0, shadow_blur],
        });
    }

    /// Pushes an anti-aliased circular progress ring / telemetry arc gauge (`progress` in `0.0..=1.0`).
    #[allow(clippy::too_many_arguments)]
    pub fn push_ring_gauge(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        thickness: f32,
        progress: f32,
        active_color: [f32; 4],
        track_color: [f32; 4],
    ) {
        if size <= 1.0 {
            return;
        }
        let sweep = progress.clamp(0.0, 1.0) * std::f32::consts::TAU;
        self.instances.push(UiInstanceRaw {
            rect_xywh: [x, y, size, size],
            uv_xywh: [0.0, sweep, thickness, 0.0],
            fill_color: active_color,
            border_color: track_color,
            params: [0.0, 0.0, 1.0, 0.0],
        });
    }

    /// Pushes a textured `R8Unorm` glyph or uniform-stroke vector icon quad from `GlyphAtlas`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_atlas_quad(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv_rect: [f32; 4],
        tint: [f32; 4],
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.instances.push(UiInstanceRaw {
            rect_xywh: [x, y, w, h],
            uv_xywh: uv_rect,
            fill_color: tint,
            border_color: [0.0; 4],
            params: [0.0, 0.0, 2.0, 0.0],
        });
    }
}
