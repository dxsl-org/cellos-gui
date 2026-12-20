// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pipeline creation, reusable instance batching and frame command encoding.

use std::ops::Range;

use crate::device::Gpu;
use crate::instance::{Instance, INSTANCE_BYTES};
use crate::mesh::{create_mesh_pipeline, write_mesh_vertex, MESH_VERTEX_BYTES};
use crate::paint::DataTex;
use lipos::render::Vertex2D;

/// Bound optional textures for a batch (binding 2 = mask, binding 3 = color).
#[derive(Clone)]
pub struct BatchTextures {
    /// Optional `R8Unorm` mask atlas view (`None` = 1×1 dummy).
    pub mask: Option<wgpu::TextureView>,
    /// Optional `Bgra8Unorm` texture view (`None` = 1×1 dummy).
    pub color: Option<wgpu::TextureView>,
    /// Stable cache key to merge consecutive batches using the same views.
    pub key: (u64, u64),
}

impl BatchTextures {
    /// No bound mask or color textures.
    pub fn none() -> Self {
        Self {
            mask: None,
            color: None,
            key: (0, 0),
        }
    }

    /// Bind a single `R8Unorm` mask texture with unique key `id`.
    pub fn mask(id: u64, view: wgpu::TextureView) -> Self {
        Self {
            mask: Some(view),
            color: None,
            key: (id, 0),
        }
    }

    /// Bind a single `Bgra8Unorm` color texture with unique key `id`.
    pub fn color(id: u64, view: wgpu::TextureView) -> Self {
        Self {
            mask: None,
            color: Some(view),
            key: (0, id),
        }
    }

    /// Bind both slot 2 (`mask_tex`) and slot 3 (`color_tex`).
    pub fn both(
        mask_id: u64,
        mask_view: wgpu::TextureView,
        color_id: u64,
        color_view: wgpu::TextureView,
    ) -> Self {
        Self {
            mask: Some(mask_view),
            color: Some(color_view),
            key: (mask_id, color_id),
        }
    }
}

/// A contiguous range of instances sharing one scissor rect, pipeline mode and texture set.
pub struct DrawBatch {
    /// Physical scissor rectangle `(x, y, w, h)`.
    pub scissor: (u32, u32, u32, u32),
    /// When `true`, use the direct-write (`blend: None`) restore pipeline.
    pub replace: bool,
    /// Texture views bound to slots 2 and 3.
    pub textures: BatchTextures,
    /// Instance range in `FrameStream::instance_bytes`.
    pub instances: Range<u32>,
}

/// Recorded operation within a single GPU frame submission.
pub enum FrameOp {
    /// Render pass (`LoadOp::Load`) over a sequence of draw batches.
    Draw(Vec<DrawBatch>),
    /// Hardware indexed 2D triangle mesh draw.
    Mesh {
        /// Physical scissor rectangle `(x, y, w, h)`.
        scissor: (u32, u32, u32, u32),
        /// Bound texture views (`color_tex` holds the mesh texture when present).
        textures: BatchTextures,
        /// Index range into `FrameStream::mesh_indices`.
        indices: Range<u32>,
    },
    /// Texture-to-texture copy between distinct textures (snapshots / scroll).
    CopyTexture {
        /// Source texture.
        src: wgpu::Texture,
        /// Source top-left `(x, y)`.
        src_origin: (u32, u32),
        /// Destination texture.
        dst: wgpu::Texture,
        /// Destination top-left `(x, y)`.
        dst_origin: (u32, u32),
        /// Copy extent `(width, height)`.
        size: (u32, u32),
    },
}

/// Shared pipeline, bind group layout and 1×1 dummy textures for unbound slots.
pub struct PipelineState {
    /// Main instanced ubershader pipeline targeting `Bgra8Unorm` (alpha blended).
    pub pipeline: wgpu::RenderPipeline,
    /// Direct-write (`blend: None`) pipeline for 4-channel snapshot restore.
    pub restore_pipeline: wgpu::RenderPipeline,
    /// Hardware indexed 2D triangle mesh pipeline.
    pub mesh_pipeline: wgpu::RenderPipeline,
    /// Bind group layout for group 0 (screen uniform + data/mask/color textures).
    pub bind_layout: wgpu::BindGroupLayout,
    /// Uniform buffer holding `[surface_w, surface_h, 0.0, 0.0]`.
    pub screen_uniform: wgpu::Buffer,
    /// Reusable instance vertex buffer.
    pub instance_buffer: wgpu::Buffer,
    /// Current capacity of `instance_buffer` in bytes.
    pub instance_capacity: usize,
    /// Reusable mesh vertex buffer.
    pub mesh_vertex_buffer: wgpu::Buffer,
    /// Current capacity of `mesh_vertex_buffer` in bytes.
    pub mesh_vertex_capacity: usize,
    /// Reusable mesh index buffer (`u32`).
    pub mesh_index_buffer: wgpu::Buffer,
    /// Current capacity of `mesh_index_buffer` in bytes.
    pub mesh_index_capacity: usize,
    /// Dummy 1×1 `R8Unorm` mask texture.
    pub dummy_mask_view: wgpu::TextureView,
    /// Dummy 1×1 `Bgra8Unorm` color texture.
    pub dummy_color_view: wgpu::TextureView,
    /// Parameter `Rgba32Float` data texture.
    pub data_tex: DataTex,
    /// Default bind group (`data_tex` + dummy mask + dummy color).
    pub default_bind_group: wgpu::BindGroup,
}

impl PipelineState {
    /// Create the ubershader pipeline and initial reusable GPU resources.
    pub fn new(gpu: &Gpu) -> Self {
        let shader = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("lipos-wgpu ubershader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
            });
        let info = pollster::block_on(shader.get_compilation_info());
        for msg in &info.messages {
            eprintln!("lipos-wgpu shader {:?}: {}", msg.message_type, msg.message);
        }

        let bind_layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("lipos-wgpu bind layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    texture_entry(1),
                    texture_entry(2),
                    texture_entry(3),
                ],
            });

        let pipeline_layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("lipos-wgpu pipeline layout"),
                bind_group_layouts: &[Some(&bind_layout)],
                ..Default::default()
            });

        let pipeline = make_ubershader_pipeline(
            &gpu.device,
            &pipeline_layout,
            &shader,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            "lipos-wgpu ubershader",
        );
        let restore_pipeline = make_ubershader_pipeline(
            &gpu.device,
            &pipeline_layout,
            &shader,
            None,
            "lipos-wgpu restore",
        );
        let mesh_pipeline = create_mesh_pipeline(gpu, &bind_layout);

        let screen_uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lipos-wgpu screen uniform"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let initial_cap = 1024 * INSTANCE_BYTES;
        let instance_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lipos-wgpu instances"),
            size: initial_cap as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mesh_v_cap = 1024 * MESH_VERTEX_BYTES;
        let mesh_vertex_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lipos-wgpu mesh vertices"),
            size: mesh_v_cap as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mesh_i_cap = 3072 * 4;
        let mesh_index_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lipos-wgpu mesh indices"),
            size: mesh_i_cap as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let dummy_mask_view = dummy_texture(gpu, wgpu::TextureFormat::R8Unorm, "dummy mask");
        let dummy_color_view = dummy_texture(gpu, wgpu::TextureFormat::Bgra8Unorm, "dummy color");
        let data_tex = DataTex::new(gpu);

        let default_bind_group = make_bind_group(
            &gpu.device,
            &bind_layout,
            &screen_uniform,
            data_tex.view(),
            &dummy_mask_view,
            &dummy_color_view,
        );

        Self {
            pipeline,
            restore_pipeline,
            mesh_pipeline,
            bind_layout,
            screen_uniform,
            instance_buffer,
            instance_capacity: initial_cap,
            mesh_vertex_buffer,
            mesh_vertex_capacity: mesh_v_cap,
            mesh_index_buffer,
            mesh_index_capacity: mesh_i_cap,
            dummy_mask_view,
            dummy_color_view,
            data_tex,
            default_bind_group,
        }
    }

    /// Update the screen-size uniform buffer for `(width, height)`.
    pub fn write_screen_size(&self, queue: &wgpu::Queue, width: u32, height: u32) {
        let mut bytes = [0u8; 16];
        bytes[0..4].copy_from_slice(&(width.max(1) as f32).to_ne_bytes());
        bytes[4..8].copy_from_slice(&(height.max(1) as f32).to_ne_bytes());
        queue.write_buffer(&self.screen_uniform, 0, &bytes);
    }

    /// Ensure `instance_buffer` can hold `needed_bytes`.
    pub fn ensure_instance_capacity(&mut self, device: &wgpu::Device, needed_bytes: usize) {
        if needed_bytes <= self.instance_capacity {
            return;
        }
        let cap = needed_bytes.next_power_of_two().max(1024 * INSTANCE_BYTES);
        self.instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lipos-wgpu instances"),
            size: cap as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.instance_capacity = cap;
    }

    /// Ensure mesh vertex and index buffers can hold `v_bytes` and `i_bytes`.
    pub fn ensure_mesh_capacity(&mut self, device: &wgpu::Device, v_bytes: usize, i_bytes: usize) {
        if v_bytes > self.mesh_vertex_capacity {
            let cap = v_bytes.next_power_of_two().max(1024 * MESH_VERTEX_BYTES);
            self.mesh_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lipos-wgpu mesh vertices"),
                size: cap as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.mesh_vertex_capacity = cap;
        }
        if i_bytes > self.mesh_index_capacity {
            let cap = i_bytes.next_power_of_two().max(3072 * 4);
            self.mesh_index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lipos-wgpu mesh indices"),
                size: cap as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.mesh_index_capacity = cap;
        }
    }

    /// Upload `data_tex` and refresh `default_bind_group` if it resized.
    pub fn upload_data_tex(&mut self, gpu: &Gpu) {
        if self.data_tex.upload(gpu) {
            self.default_bind_group = make_bind_group(
                &gpu.device,
                &self.bind_layout,
                &self.screen_uniform,
                self.data_tex.view(),
                &self.dummy_mask_view,
                &self.dummy_color_view,
            );
        }
    }

    /// Build a bind group for `textures` using the current `data_tex`.
    pub fn bind_group_for(
        &self,
        device: &wgpu::Device,
        textures: &BatchTextures,
    ) -> wgpu::BindGroup {
        make_bind_group(
            device,
            &self.bind_layout,
            &self.screen_uniform,
            self.data_tex.view(),
            textures.mask.as_ref().unwrap_or(&self.dummy_mask_view),
            textures.color.as_ref().unwrap_or(&self.dummy_color_view),
        )
    }
}

/// Bind group constructor for group 0.
pub fn make_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    screen_uniform: &wgpu::Buffer,
    data_view: &wgpu::TextureView,
    mask_view: &wgpu::TextureView,
    color_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: screen_uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(data_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(mask_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(color_view),
            },
        ],
    })
}

fn make_ubershader_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    blend: Option<wgpu::BlendState>,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(Instance::layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Bgra8Unorm,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn dummy_texture(gpu: &Gpu, format: wgpu::TextureFormat, label: &str) -> wgpu::TextureView {
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    tex.create_view(&Default::default())
}

/// Per-frame recorded stream of instances and operations.
pub struct FrameStream {
    /// Serialized instance bytes for the current submission.
    pub instance_bytes: Vec<u8>,
    /// Number of recorded instances.
    pub instance_count: u32,
    /// Serialized mesh vertex bytes for the current submission.
    pub mesh_vertex_bytes: Vec<u8>,
    /// Number of recorded mesh vertices.
    pub mesh_vertex_count: u32,
    /// Serialized mesh `u32` index bytes for the current submission.
    pub mesh_index_bytes: Vec<u8>,
    /// Number of recorded mesh indices.
    pub mesh_index_count: u32,
    /// Ordered frame operations.
    pub ops: Vec<FrameOp>,
    /// Batches accumulated in the current render pass.
    current_batches: Vec<DrawBatch>,
}

impl FrameStream {
    /// Create an empty stream.
    pub fn new() -> Self {
        Self {
            instance_bytes: Vec::with_capacity(4096),
            instance_count: 0,
            mesh_vertex_bytes: Vec::new(),
            mesh_vertex_count: 0,
            mesh_index_bytes: Vec::new(),
            mesh_index_count: 0,
            ops: Vec::new(),
            current_batches: Vec::new(),
        }
    }

    /// Clear recorded commands for the next submission.
    pub fn clear(&mut self) {
        self.instance_bytes.clear();
        self.instance_count = 0;
        self.mesh_vertex_bytes.clear();
        self.mesh_vertex_count = 0;
        self.mesh_index_bytes.clear();
        self.mesh_index_count = 0;
        self.ops.clear();
        self.current_batches.clear();
    }

    /// Push one alpha-blended instance under `scissor` and `textures`.
    pub fn push(&mut self, scissor: (u32, u32, u32, u32), textures: BatchTextures, inst: Instance) {
        self.push_with_mode(scissor, false, textures, inst);
    }

    /// Push one direct-write (`blend: None`) restore instance.
    pub fn push_replace(
        &mut self,
        scissor: (u32, u32, u32, u32),
        textures: BatchTextures,
        inst: Instance,
    ) {
        self.push_with_mode(scissor, true, textures, inst);
    }

    fn push_with_mode(
        &mut self,
        scissor: (u32, u32, u32, u32),
        replace: bool,
        textures: BatchTextures,
        inst: Instance,
    ) {
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let idx = self.instance_count;
        inst.write_bytes(&mut self.instance_bytes);
        self.instance_count += 1;

        if let Some(last) = self.current_batches.last_mut() {
            if last.scissor == scissor
                && last.replace == replace
                && last.textures.key == textures.key
                && last.instances.end == idx
            {
                last.instances.end = idx + 1;
                return;
            }
        }
        self.current_batches.push(DrawBatch {
            scissor,
            replace,
            textures,
            instances: idx..idx + 1,
        });
    }

    /// Record a validated indexed 2D triangle mesh draw in exact call order.
    pub fn push_mesh(
        &mut self,
        scissor: (u32, u32, u32, u32),
        textures: BatchTextures,
        tex_info: [u32; 4],
        vertices: &[Vertex2D],
        indices: &[u32],
    ) {
        if scissor.2 == 0 || scissor.3 == 0 || vertices.is_empty() || indices.len() < 3 {
            return;
        }
        let base_vertex = self.mesh_vertex_count;
        let start_index = self.mesh_index_count;
        let mut pushed_tris = 0u32;
        for &tri in indices.as_chunks::<3>().0 {
            let (Some(&v0), Some(&v1), Some(&v2)) = (
                vertices.get(tri[0] as usize),
                vertices.get(tri[1] as usize),
                vertices.get(tri[2] as usize),
            ) else {
                continue;
            };
            if ![v0.pos.x, v0.pos.y, v1.pos.x, v1.pos.y, v2.pos.x, v2.pos.y]
                .iter()
                .all(|v| v.is_finite())
            {
                continue;
            }
            for idx in tri {
                let shifted = base_vertex + idx;
                self.mesh_index_bytes
                    .extend_from_slice(&shifted.to_ne_bytes());
            }
            pushed_tris += 1;
        }
        if pushed_tris == 0 {
            return;
        }
        for v in vertices {
            write_mesh_vertex(v, tex_info, &mut self.mesh_vertex_bytes);
        }
        self.mesh_vertex_count += vertices.len() as u32;
        self.mesh_index_count += pushed_tris * 3;
        self.finish_draw_pass();
        self.ops.push(FrameOp::Mesh {
            scissor,
            textures,
            indices: start_index..self.mesh_index_count,
        });
    }

    /// Record a texture-to-texture copy between two distinct textures,
    /// splitting any active render pass so ordering is preserved.
    pub fn push_copy(
        &mut self,
        src: wgpu::Texture,
        src_origin: (u32, u32),
        dst: wgpu::Texture,
        dst_origin: (u32, u32),
        size: (u32, u32),
    ) {
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        self.finish_draw_pass();
        self.ops.push(FrameOp::CopyTexture {
            src,
            src_origin,
            dst,
            dst_origin,
            size,
        });
    }

    /// Close any open draw batch list into `ops`.
    pub fn finish_draw_pass(&mut self) {
        if !self.current_batches.is_empty() {
            let batches = std::mem::take(&mut self.current_batches);
            self.ops.push(FrameOp::Draw(batches));
        }
    }

    /// Encode and submit all recorded operations targeting `target_view`,
    /// preserving existing pixels (`LoadOp::Load`).
    pub fn submit(
        &mut self,
        gpu: &Gpu,
        pipeline: &mut PipelineState,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        self.submit_cleared(gpu, pipeline, target_view, width, height, false);
    }

    /// Encode and submit all recorded operations targeting `target_view`,
    /// clearing `target_view` to transparent on the first pass (or before the
    /// first copy / when empty) if `clear_first` is `true`.
    #[allow(clippy::too_many_arguments)]
    pub fn submit_cleared(
        &mut self,
        gpu: &Gpu,
        pipeline: &mut PipelineState,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        clear_first: bool,
    ) {
        self.finish_draw_pass();
        if self.ops.is_empty() && !clear_first {
            pipeline.data_tex.clear();
            return;
        }
        if !self.ops.is_empty() {
            pipeline.write_screen_size(&gpu.queue, width, height);
            pipeline.upload_data_tex(gpu);
            if !self.instance_bytes.is_empty() {
                pipeline.ensure_instance_capacity(&gpu.device, self.instance_bytes.len());
                gpu.queue
                    .write_buffer(&pipeline.instance_buffer, 0, &self.instance_bytes);
            }
            if !self.mesh_vertex_bytes.is_empty() && !self.mesh_index_bytes.is_empty() {
                pipeline.ensure_mesh_capacity(
                    &gpu.device,
                    self.mesh_vertex_bytes.len(),
                    self.mesh_index_bytes.len(),
                );
                gpu.queue
                    .write_buffer(&pipeline.mesh_vertex_buffer, 0, &self.mesh_vertex_bytes);
                gpu.queue
                    .write_buffer(&pipeline.mesh_index_buffer, 0, &self.mesh_index_bytes);
            }
        }

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("lipos-wgpu frame"),
            });
        let mut needs_clear = clear_first;

        for op in &self.ops {
            match op {
                FrameOp::CopyTexture {
                    src,
                    src_origin,
                    dst,
                    dst_origin,
                    size,
                } => {
                    if std::mem::take(&mut needs_clear) {
                        clear_pass(&mut encoder, target_view);
                    }
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: src,
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: src_origin.0,
                                y: src_origin.1,
                                z: 0,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: dst,
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: dst_origin.0,
                                y: dst_origin.1,
                                z: 0,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: size.0,
                            height: size.1,
                            depth_or_array_layers: 1,
                        },
                    );
                }
                FrameOp::Mesh {
                    scissor,
                    textures,
                    indices,
                } => {
                    let (sx, sy, sw, sh) = *scissor;
                    if sw == 0 || sh == 0 || indices.is_empty() {
                        continue;
                    }
                    let load = if std::mem::take(&mut needs_clear) {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    } else {
                        wgpu::LoadOp::Load
                    };
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("lipos-wgpu mesh pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_pipeline(&pipeline.mesh_pipeline);
                    pass.set_vertex_buffer(0, pipeline.mesh_vertex_buffer.slice(..));
                    pass.set_index_buffer(
                        pipeline.mesh_index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    if textures.key == (0, 0) {
                        pass.set_bind_group(0, &pipeline.default_bind_group, &[]);
                    } else {
                        let bg = pipeline.bind_group_for(&gpu.device, textures);
                        pass.set_bind_group(0, &bg, &[]);
                    }
                    pass.set_scissor_rect(sx, sy, sw, sh);
                    pass.draw_indexed(indices.clone(), 0, 0..1);
                }
                FrameOp::Draw(batches) => {
                    let load = if std::mem::take(&mut needs_clear) {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    } else {
                        wgpu::LoadOp::Load
                    };
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("lipos-wgpu pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    let mut active_replace: Option<bool> = None;
                    pass.set_vertex_buffer(0, pipeline.instance_buffer.slice(..));
                    for batch in batches {
                        let (sx, sy, sw, sh) = batch.scissor;
                        if sw == 0 || sh == 0 {
                            continue;
                        }
                        if active_replace != Some(batch.replace) {
                            pass.set_pipeline(if batch.replace {
                                &pipeline.restore_pipeline
                            } else {
                                &pipeline.pipeline
                            });
                            active_replace = Some(batch.replace);
                        }
                        if batch.textures.key == (0, 0) {
                            pass.set_bind_group(0, &pipeline.default_bind_group, &[]);
                        } else {
                            let bg = pipeline.bind_group_for(&gpu.device, &batch.textures);
                            pass.set_bind_group(0, &bg, &[]);
                        }
                        pass.set_scissor_rect(sx, sy, sw, sh);
                        pass.draw(0..6, batch.instances.clone());
                    }
                }
            }
        }

        if needs_clear {
            clear_pass(&mut encoder, target_view);
        }

        gpu.queue.submit([encoder.finish()]);
        pipeline.data_tex.clear();
        self.clear();
    }
}

fn clear_pass(encoder: &mut wgpu::CommandEncoder, target_view: &wgpu::TextureView) {
    let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("lipos-wgpu target clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}
