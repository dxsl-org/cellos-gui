// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tầng 2 graphics suite: zero-copy `GpuViewport` custom WGSL passes,
//! external `wgpu::Texture` compositing, CPU fallback verification, and
//! 4K (`3840×2160`) / 8K (`7680×4320`) stress benchmarks (dense tables,
//! vector charts, and 2D game sprites + meshes).

use std::rc::Rc;
use std::time::Instant;

use lipos::layout::{Point, Rect};
use lipos::math::Affine;
use lipos::render::{
    Bitmap, Color, FillRule, LineCap, Paint, Path, Radii, Renderer, Sprite, StrokeStyle, Vertex2D,
};
use lipos::testing::Harness;
use lipos::text::FontId;
use lipos::widgets::{Drawing, Image};
use lipos_wgpu::{wgpu, CustomPassCtx, Gpu, GpuRenderer, GpuViewport};

fn headless_gpu() -> Option<Rc<Gpu>> {
    match Gpu::headless() {
        Ok(g) => Some(Rc::new(g)),
        Err(reason) => {
            if std::env::var("LIPOS_REQUIRE_GPU").is_ok_and(|v| v == "1") {
                panic!("LIPOS_REQUIRE_GPU=1 but no GPU adapter: {reason}");
            }
            eprintln!("skipping GPU graphics test ({reason})");
            None
        }
    }
}

const PROCEDURAL_WGSL: &str = r"
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let u = clamp(pos.x / 160.0, 0.0, 1.0);
    let v = clamp(pos.y / 120.0, 0.0, 1.0);
    return vec4<f32>(u, 0.25 + 0.5 * v, 1.0 - u, 1.0);
}
";

#[test]
fn zero_copy_gpu_viewport_renders_custom_shader_and_falls_back_on_cpu() {
    let Some(gpu) = headless_gpu() else {
        return;
    };
    let vp = GpuViewport::new(160, 120);

    // Register a distinct CPU fallback color (solid teal: B=180, G=160, R=30).
    vp.set_cpu_fallback(|bgra, _| {
        for px in bgra.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[180, 160, 30, 255]);
        }
    });

    // Register a custom WGSL GPU shader pass (blue-to-red gradient).
    let mut cached_pipeline: Option<wgpu::RenderPipeline> = None;
    vp.set_gpu_painter(move |ctx: &mut CustomPassCtx<'_>| {
        let pipe = cached_pipeline.get_or_insert_with(|| {
            let module = ctx
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("procedural viewport"),
                    source: wgpu::ShaderSource::Wgsl(PROCEDURAL_WGSL.into()),
                });
            let layout = ctx
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: None,
                    bind_group_layouts: &[],
                    ..Default::default()
                });
            ctx.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("procedural viewport"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: ctx.format,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("procedural viewport pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: ctx.target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipe);
        pass.draw(0..3, 0..1);
    });

    // 1. CPU Harness renders the fallback buffer cleanly.
    let mut cpu_ui = Harness::new(Image::texture(vp.texture()), (160, 120));
    let cpu_px = cpu_ui.frame();
    let mid = (60 * 160 + 80) * 4;
    assert_eq!(
        &cpu_px[mid..mid + 4],
        &[180, 160, 30, 255],
        "CPU renderer must show CPU fallback"
    );

    // 2. GPU Harness runs the custom WGSL shader zero-copy inside a rounded clip
    //    with a Lipos HUD badge painted on top.
    let tex_for_gpu = vp.texture();
    let gpu_renderer = GpuRenderer::new(gpu, (200, 160));
    let mut gpu_ui = Harness::with_renderer(
        Drawing::new(move |cx, bounds| {
            let fonts = cx.font.fonts();
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(16, 18, 24));
            let vp_rect = Rect::new(20.0, 20.0, 160.0, 120.0);
            c.push_clip(vp_rect, Radii::all(12.0));
            c.draw_bitmap(vp_rect, &tex_for_gpu.snapshot());
            c.pop_clip();
            // HUD badge overlaid on top of the custom GPU viewport.
            c.fill_round_rect(
                Rect::new(28.0, 28.0, 72.0, 24.0),
                Radii::all(6.0),
                &Paint::Solid(Color::rgba(10, 12, 18, 210)),
            );
            let run = fonts.shape("HUD 60fps", FontId::UI_SEMIBOLD, 12.0);
            c.draw_text_run(Point::new(34.0, 33.0), &run, Color::WHITE, fonts);
        }),
        gpu_renderer,
        1.0,
        GpuRenderer::read_bgra,
    );
    let gpu_px = gpu_ui.frame();
    // Sample left and right inside viewport (below HUD badge): procedural shader
    // shifts from high-blue/low-red on the left to low-blue/high-red on the right.
    let left_i = (100 * 200 + 35) * 4;
    let right_i = (100 * 200 + 165) * 4;
    let (lb, lr) = (gpu_px[left_i], gpu_px[left_i + 2]);
    let (rb, rr) = (gpu_px[right_i], gpu_px[right_i + 2]);
    assert!(
        lb > 180 && lr < 60 && rr > 180 && rb < 60,
        "GPU viewport must show custom WGSL gradient, got left=({lb},{lr}) right=({rb},{rr})"
    );
}

#[test]
fn gpu_viewport_survives_cross_device_recreation_reentrancy_and_cpu_fallback() {
    let Some(gpu_a) = headless_gpu() else {
        return;
    };
    let Some(gpu_b) = headless_gpu() else {
        return;
    };
    assert_ne!(gpu_a.id(), gpu_b.id());

    let vp = GpuViewport::new(48, 48);
    let vp_in_gpu = vp.clone();
    vp.set_gpu_painter(move |ctx| {
        // Re-entrant queries inside GPU painter must not double-borrow RefCell.
        assert_eq!(vp_in_gpu.size(), ctx.size);
        let _ = vp_in_gpu.id();
        let _ = vp_in_gpu.texture();
        let _pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("solid green viewport"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: ctx.target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 1.0,
                        b: 0.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
    });

    let vp_in_cpu = vp.clone();
    vp.set_cpu_fallback(move |bgra, size| {
        // Re-entrant queries inside CPU fallback must not double-borrow RefCell.
        assert_eq!(vp_in_cpu.size(), size);
        let _ = vp_in_cpu.id();
        for px in bgra.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[240, 120, 40, 255]);
        }
    });

    // 1. Render on device A.
    let mut r_a = GpuRenderer::new(Rc::clone(&gpu_a), (48, 48));
    let snap = vp.texture().snapshot();
    r_a.render(None, &mut |c| {
        c.draw_bitmap(Rect::new(0.0, 0.0, 48.0, 48.0), &snap);
    });
    assert!(!gpu_a.has_failed());
    let px_a = r_a.read_bgra();
    assert_eq!(&px_a[(24 * 48 + 24) * 4..][..4], &[0, 255, 0, 255]);

    // 2. Render the same viewport on a distinct device B (must reallocate for gpu_b).
    let mut r_b = GpuRenderer::new(Rc::clone(&gpu_b), (48, 48));
    r_b.render(None, &mut |c| {
        c.draw_bitmap(Rect::new(0.0, 0.0, 48.0, 48.0), &snap);
    });
    assert!(
        !gpu_b.has_failed(),
        "cross-device GpuViewport draw must not trigger validation error"
    );
    let px_b = r_b.read_bgra();
    assert_eq!(&px_b[(24 * 48 + 24) * 4..][..4], &[0, 255, 0, 255]);

    // 3. Simulate runtime GPU loss + CPU fallback + resize/redraw on CPU.
    gpu_b.mark_failed();
    lipos_wgpu::viewport::notify_cpu_fallback();
    vp.resize(64, 64);
    vp.request_redraw();
    let mut cpu_ui = Harness::new(Image::texture(vp.texture()), (64, 64));
    let cpu_px = cpu_ui.frame();
    assert_eq!(
        &cpu_px[(32 * 64 + 32) * 4..][..4],
        &[240, 120, 40, 255],
        "CPU fallback must stay active across resize and redraw after GPU failure"
    );
}

#[test]
fn external_wgpu_texture_composites_zero_copy() {
    let Some(gpu) = headless_gpu() else {
        return;
    };
    let mut renderer = GpuRenderer::new(Rc::clone(&gpu), (64, 64));
    let placeholder = Bitmap::from_bgra(16, 16, vec![0u8; 16 * 16 * 4]).unwrap();

    // Create an external texture directly on the GPU filled with bright magenta (B=255, G=0, R=255, A=255).
    let ext_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("external game texture"),
        size: wgpu::Extent3d {
            width: 16,
            height: 16,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let magenta: Vec<u8> = (0..16 * 16).flat_map(|_| [255u8, 0, 255, 255]).collect();
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &ext_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &magenta,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * 4),
            rows_per_image: Some(16),
        },
        wgpu::Extent3d {
            width: 16,
            height: 16,
            depth_or_array_layers: 1,
        },
    );

    renderer.register_external_texture(placeholder.id(), ext_tex);
    renderer.render(None, &mut |c| {
        c.fill_rect(Rect::new(0.0, 0.0, 64.0, 64.0), Color::rgb(10, 10, 10));
        c.draw_bitmap(Rect::new(8.0, 8.0, 32.0, 32.0), &placeholder);
    });
    let px = renderer.read_bgra();
    let idx = (20 * 64 + 20) * 4;
    assert_eq!(&px[idx..idx + 4], &[255, 0, 255, 255]);
    renderer.unregister_external_texture(placeholder.id());
}

fn draw_stress_scene(c: &mut dyn lipos::render::Canvas, fonts: &lipos::text::Fonts, bmp: &Bitmap) {
    let (w, h) = (c.width() as f32, c.height() as f32);
    c.fill_rect(Rect::new(0.0, 0.0, w, h), Color::rgb(14, 17, 24));

    // 1. Dense multi-column table (left half).
    let rows = 36usize;
    let cols = 8usize;
    let cell_w = (w * 0.46) / cols as f32;
    let cell_h = (h * 0.46) / rows as f32;
    let sample_run = fonts.shape("12,480.50", FontId::MONO, (cell_h * 0.55).clamp(11.0, 22.0));
    for r in 0..rows {
        let y = 24.0 + r as f32 * cell_h;
        let bg = if r % 2 == 0 {
            Color::rgb(22, 27, 38)
        } else {
            Color::rgb(28, 34, 46)
        };
        c.fill_rect(Rect::new(24.0, y, w * 0.46, cell_h - 1.0), bg);
        for col in 0..cols {
            let x = 28.0 + col as f32 * cell_w;
            c.draw_text_run(
                Point::new(x, y + 2.0),
                &sample_run,
                Color::rgb(220, 230, 245),
                fonts,
            );
        }
    }

    // 2. Smooth multi-series cubic Bezier vector chart (top-right).
    let chart_x = w * 0.52;
    let chart_w = w * 0.44;
    let chart_h = h * 0.44;
    let mut area = Path::builder();
    area.move_to(Point::new(chart_x, 24.0 + chart_h));
    let pts = 24usize;
    for i in 0..=pts {
        let t = i as f32 / pts as f32;
        let x = chart_x + t * chart_w;
        let y = 24.0 + chart_h * (0.5 + 0.32 * (t * 14.0).sin() * (t * 3.0).cos());
        if i == 0 {
            area.line_to(Point::new(x, y));
        } else {
            let prev_t = (i - 1) as f32 / pts as f32;
            let px = chart_x + prev_t * chart_w;
            let mid_x = 0.5 * (px + x);
            area.cubic_to(
                Point::new(mid_x, y - 30.0),
                Point::new(mid_x, y + 30.0),
                Point::new(x, y),
            );
        }
    }
    area.line_to(Point::new(chart_x + chart_w, 24.0 + chart_h))
        .close();
    let area_path = area.build();
    c.fill_path(
        &area_path,
        FillRule::NonZero,
        &Paint::linear(
            0.0,
            [
                Color::rgba(40, 120, 255, 30),
                Color::rgba(50, 220, 190, 210),
            ],
        ),
    );
    c.stroke_path(
        &area_path,
        &StrokeStyle::new(3.0).with_cap(LineCap::Round),
        &Paint::Solid(Color::rgb(120, 255, 220)),
    );

    // 3. 2D game panel (bottom): Gouraud mesh + 2,048 rotated/tinted sprites + HUD.
    let gy = h * 0.52;
    let gh = h * 0.44;
    let mesh_verts = [
        Vertex2D::colored(Point::new(24.0, gy), Color::rgb(24, 34, 68)),
        Vertex2D::colored(Point::new(w - 24.0, gy), Color::rgb(48, 22, 74)),
        Vertex2D::colored(Point::new(w - 24.0, gy + gh), Color::rgb(16, 48, 56)),
        Vertex2D::colored(Point::new(24.0, gy + gh), Color::rgb(12, 20, 32)),
    ];
    c.draw_mesh(&mesh_verts, &[0, 1, 2, 0, 2, 3], None);

    let mut sprites = Vec::with_capacity(2048);
    for i in 0..2048usize {
        let fx = (i % 64) as f32 / 64.0;
        let fy = (i / 64) as f32 / 32.0;
        let x = 36.0 + fx * (w - 96.0);
        let y = gy + 12.0 + fy * (gh - 48.0);
        let angle = (i as f32 * 13.7) % 360.0;
        sprites.push(
            Sprite::new(Rect::new(x, y, 22.0, 22.0))
                .transform(Affine::rotate(angle).about(Point::new(x + 11.0, y + 11.0)))
                .tint(Color::rgba(
                    120 + (i % 135) as u8,
                    140 + ((i * 7) % 115) as u8,
                    255 - (i % 120) as u8,
                    210,
                )),
        );
    }
    c.draw_sprites(bmp, &sprites);

    // Translucent HUD overlay.
    c.fill_round_rect(
        Rect::new(40.0, gy + 20.0, 280.0, 48.0),
        Radii::all(10.0),
        &Paint::Solid(Color::rgba(10, 14, 22, 215)),
    );
    let hud = fonts.shape("2048 Sprites + Mesh + Paths", FontId::UI_SEMIBOLD, 18.0);
    c.draw_text_run(Point::new(56.0, gy + 32.0), &hud, Color::WHITE, fonts);
}

#[test]
fn graphics_stress_scene_renders_at_4k_and_8k() {
    let Some(gpu) = headless_gpu() else {
        return;
    };
    let fonts = lipos::text::Fonts::new();
    let sprite_bmp = Bitmap::from_bgra(
        16,
        16,
        (0..16 * 16)
            .flat_map(|i| {
                let x = (i % 16) as u8;
                let y = (i / 16) as u8;
                [x * 16, y * 16, 220, 255]
            })
            .collect(),
    )
    .unwrap();

    // 4K (3840x2160) always tested.
    let mut r4k = GpuRenderer::new(Rc::clone(&gpu), (3840, 2160));
    let t0 = Instant::now();
    r4k.render(None, &mut |c| draw_stress_scene(c, &fonts, &sprite_bmp));
    assert!(r4k.take_rendered());
    let dt4k = t0.elapsed();
    assert!(!gpu.has_failed(), "4K frame must not trigger GPU errors");
    eprintln!("lipos-wgpu 4K (3840x2160) stress frame submitted in {dt4k:?}");
    drop(r4k);

    // 8K (7680x4320) tested whenever the adapter supports >= 7680 px textures.
    let max_dim = gpu.max_texture_dimension_2d();
    if max_dim >= 7680 {
        let mut r8k = GpuRenderer::new(Rc::clone(&gpu), (7680, 4320));
        let t1 = Instant::now();
        r8k.render(None, &mut |c| draw_stress_scene(c, &fonts, &sprite_bmp));
        assert!(r8k.take_rendered());
        let dt8k = t1.elapsed();
        assert!(!gpu.has_failed(), "8K frame must not trigger GPU errors");
        eprintln!(
            "lipos-wgpu 8K (7680x4320) stress frame submitted in {dt8k:?} (max_texture_dimension_2d={max_dim})"
        );
    }
}
