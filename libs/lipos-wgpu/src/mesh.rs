// SPDX-License-Identifier: MIT OR Apache-2.0
//! Hardware indexed 2D triangle mesh pipeline (`draw_mesh`) reusing
//! `PipelineState`'s group-0 bind layout.

use lipos::render::Vertex2D;

use crate::device::Gpu;
use crate::instance::Instance;

/// Byte size of one serialized GPU mesh vertex (`pos: vec2, uv: vec2, color: vec4, tex_info: vec4<u32>`).
pub const MESH_VERTEX_BYTES: usize = 48;

const MESH_SHADER: &str = r"
struct ScreenUniform {
    size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> screen: ScreenUniform;
@group(0) @binding(1) var data_tex: texture_2d<f32>;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;
@group(0) @binding(3) var color_tex: texture_2d<f32>;

struct MeshIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tex_info: vec4<u32>,
}

struct MeshOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) tex_info: vec4<u32>,
}

@vertex
fn vs_mesh(v_in: MeshIn) -> MeshOut {
    let ndc = vec2<f32>(
        (v_in.pos.x / screen.size.x) * 2.0 - 1.0,
        1.0 - (v_in.pos.y / screen.size.y) * 2.0,
    );
    var out: MeshOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = v_in.uv;
    out.color = v_in.color;
    out.tex_info = v_in.tex_info;
    return out;
}

fn sample_bilinear(u_in: f32, v_in: f32, bw: i32, bh: i32) -> vec4<f32> {
    let u = clamp(u_in, -1.0, f32(bw));
    let v = clamp(v_in, -1.0, f32(bh));
    let x0 = i32(floor(u));
    let y0 = i32(floor(v));
    let fx = u32(clamp(u - f32(x0), 0.0, 1.0) * 256.0 + 0.5);
    let fy = u32(clamp(v - f32(y0), 0.0, 1.0) * 256.0 + 0.5);
    let ix0 = clamp(x0, 0, bw - 1);
    let ix1 = clamp(x0 + 1, 0, bw - 1);
    let iy0 = clamp(y0, 0, bh - 1);
    let iy1 = clamp(y0 + 1, 0, bh - 1);

    let a = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix0, iy0), 0) * 255.0));
    let b = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix1, iy0), 0) * 255.0));
    let c = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix0, iy1), 0) * 255.0));
    let d = vec4<u32>(round(textureLoad(color_tex, vec2<i32>(ix1, iy1), 0) * 255.0));

    let top = a * (256u - fx) + b * fx;
    let bot = c * (256u - fx) + d * fx;
    let px = (top * (256u - fy) + bot * fy + vec4<u32>(32768u)) >> vec4<u32>(16u);
    return vec4<f32>(min(px, vec4<u32>(255u))) / 255.0;
}

@fragment
fn fs_mesh(v_in: MeshOut) -> @location(0) vec4<f32> {
    var col = v_in.color;
    if v_in.tex_info.x != 0u {
        let bw = i32(v_in.tex_info.y);
        let bh = i32(v_in.tex_info.z);
        let u = v_in.uv.x * f32(bw) - 0.5;
        let v = v_in.uv.y * f32(bh) - 0.5;
        let tex = sample_bilinear(u, v, bw, bh);
        col = tex * col;
    }
    if col.a <= 0.0 {
        discard;
    }
    return col;
}
";

/// Build the hardware triangle mesh render pipeline sharing `bind_layout`.
pub fn create_mesh_pipeline(
    gpu: &Gpu,
    bind_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lipos-wgpu mesh shader"),
            source: wgpu::ShaderSource::Wgsl(MESH_SHADER.into()),
        });
    let info = pollster::block_on(shader.get_compilation_info());
    for msg in &info.messages {
        eprintln!(
            "lipos-wgpu mesh shader {:?}: {}",
            msg.message_type, msg.message
        );
    }

    let layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lipos-wgpu mesh pipeline layout"),
            bind_group_layouts: &[Some(bind_layout)],
            ..Default::default()
        });

    const ATTRS: [wgpu::VertexAttribute; 4] = [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x2,
            offset: 0,
            shader_location: 0,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x2,
            offset: 8,
            shader_location: 1,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 16,
            shader_location: 2,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Uint32x4,
            offset: 32,
            shader_location: 3,
        },
    ];

    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lipos-wgpu mesh pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mesh"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: MESH_VERTEX_BYTES as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &ATTRS,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_mesh"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
}

/// Serialize one [`Vertex2D`] with `tex_info` (`[has_tex, bw, bh, 0]`) into `out`.
pub fn write_mesh_vertex(v: &Vertex2D, tex_info: [u32; 4], out: &mut Vec<u8>) {
    out.extend_from_slice(&v.pos.x.to_ne_bytes());
    out.extend_from_slice(&v.pos.y.to_ne_bytes());
    out.extend_from_slice(&v.uv.x.to_ne_bytes());
    out.extend_from_slice(&v.uv.y.to_ne_bytes());
    for c in Instance::rgba(v.color) {
        out.extend_from_slice(&c.to_ne_bytes());
    }
    for u in tex_info {
        out.extend_from_slice(&u.to_ne_bytes());
    }
}
