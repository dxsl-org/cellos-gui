// SPDX-License-Identifier: MIT OR Apache-2.0
//! Full GPU graphics showcase (Tầng 1 + Tầng 2):
//! - Smooth cubic Bezier vector charts (`fill_path` / `stroke_path`),
//! - Animated 2D sprites (`draw_sprites`) & Gouraud triangle mesh (`draw_mesh`),
//! - Zero-copy custom WGSL shader viewport (`lipos_wgpu::GpuViewport`) with Lipos
//!   HUD controls overlaid on top.
//!
//! `cargo run --release --manifest-path gui/libs/lipos-winit/Cargo.toml
//!   --features gpu --example gpu_showcase [-- --smoke]`

use std::time::Instant;

use lipos::layout::{Point, Rect};
use lipos::math::Affine;
use lipos::prelude::*;
use lipos::render::{
    Bitmap, Color, FillRule, LineCap, Paint, Path, Radii, Sprite, StrokeStyle, Vertex2D,
};
use lipos::text::FontId;
use lipos::widgets::Drawing;
use lipos_wgpu::{wgpu, CustomPassCtx, GpuViewport};
use lipos_winit::{Backend, Window};

const VIEWPORT_WGSL: &str = r"
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let u = pos.x / 360.0;
    let v = pos.y / 240.0;
    let wave = 0.5 + 0.5 * sin(u * 12.0 + v * 6.0);
    return vec4<f32>(0.15 + 0.7 * u, 0.2 + 0.6 * wave, 0.85 - 0.5 * v, 1.0);
}
";

fn make_sprite_bitmap() -> Bitmap {
    let mut px = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let d = (dx * dx + dy * dy).sqrt();
            let a = if d < 6.5 { 255 } else { 0 };
            px.extend_from_slice(&[240, (y * 15) as u8, (x * 15) as u8, a]);
        }
    }
    Bitmap::from_bgra(16, 16, px).expect("sized")
}

fn main() {
    let smoke = std::env::args().any(|a| a == "--smoke");
    let vp = GpuViewport::new(360, 240);
    vp.set_cpu_fallback(|bgra, (w, h)| {
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                bgra[i] = 160;
                bgra[i + 1] = ((y * 255) / h.max(1)) as u8;
                bgra[i + 2] = ((x * 255) / w.max(1)) as u8;
                bgra[i + 3] = 255;
            }
        }
    });
    let mut cached_pipe: Option<wgpu::RenderPipeline> = None;
    vp.set_gpu_painter(move |ctx: &mut CustomPassCtx<'_>| {
        let pipe = cached_pipe.get_or_insert_with(|| {
            let module = ctx
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("gpu_showcase viewport"),
                    source: wgpu::ShaderSource::Wgsl(VIEWPORT_WGSL.into()),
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
                    label: Some("gpu_showcase viewport"),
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
            label: Some("gpu_showcase viewport pass"),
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

    if smoke {
        let Ok(renderer) = lipos_wgpu::GpuRenderer::headless((800, 560)) else {
            eprintln!("gpu_showcase --smoke: no GPU adapter; skipping");
            return;
        };
        let tex = vp.texture();
        let sprite = make_sprite_bitmap();
        let mut ui = lipos::testing::Harness::with_renderer(
            build_scene(tex, sprite, Signal::new(0.0f32)),
            renderer,
            1.0,
            lipos_wgpu::GpuRenderer::read_bgra,
        );
        let px = ui.frame();
        assert_eq!(px.len(), 800 * 560 * 4);
        eprintln!("gpu_showcase --smoke: OK");
        return;
    }

    let phase = Signal::new(0.0f32);
    let tex = vp.texture();
    let sprite = make_sprite_bitmap();
    let start = Instant::now();
    let p_tick = phase.clone();
    let vp_tick = vp.clone();

    let result = Window::new("Lipos GPU Graphics Showcase", (960, 620))
        .backend(Backend::Gpu)
        .run(move || {
            lipos::column![
                Timer::new(16).on_triggered(move || {
                    p_tick.set(start.elapsed().as_secs_f32());
                    vp_tick.request_redraw();
                }),
                build_scene(tex, sprite, phase),
            ]
        });
    if let Err(err) = result {
        eprintln!("gpu_showcase: {err}");
    }
}

fn build_scene(vp_tex: lipos::render::Texture, sprite_bmp: Bitmap, phase: Signal<f32>) -> Drawing {
    let phase_read = phase.clone();
    Drawing::new(move |cx, bounds| {
        let t = *phase_read.get();
        let fonts = cx.font.fonts();
        let c = &mut *cx.canvas;
        c.fill_rect(bounds, Color::rgb(16, 19, 27));

        // 1. Custom zero-copy GPU Viewport in top-left card.
        let vp_rect = Rect::new(20.0, 20.0, 360.0, 240.0);
        c.push_clip(vp_rect, Radii::all(12.0));
        c.draw_bitmap(vp_rect, &vp_tex.snapshot());
        c.pop_clip();
        let label = fonts.shape(
            "Custom WGSL GpuViewport (Zero-Copy)",
            FontId::UI_SEMIBOLD,
            13.0,
        );
        c.draw_text_run(Point::new(32.0, 32.0), &label, Color::WHITE, fonts);

        // 2. Vector Bezier chart in top-right card.
        let mut area = Path::builder();
        let cx0 = 400.0;
        let cw = (bounds.w - 420.0).max(120.0);
        area.move_to(Point::new(cx0, 260.0))
            .line_to(Point::new(cx0, 140.0 + 30.0 * t.sin()))
            .cubic_to(
                Point::new(cx0 + cw * 0.33, 50.0),
                Point::new(cx0 + cw * 0.66, 230.0),
                Point::new(cx0 + cw, 90.0 + 25.0 * t.cos()),
            )
            .line_to(Point::new(cx0 + cw, 260.0))
            .close();
        let p = area.build();
        c.fill_path(
            &p,
            FillRule::NonZero,
            &Paint::linear(
                0.0,
                [Color::rgba(30, 90, 240, 40), Color::rgba(50, 220, 190, 220)],
            ),
        );
        c.stroke_path(
            &p,
            &StrokeStyle::new(3.0).with_cap(LineCap::Round),
            &Paint::Solid(Color::rgb(140, 255, 225)),
        );

        // 3. Gouraud mesh + batch rotated sprites on bottom half.
        let by = 280.0;
        let bh = (bounds.h - 300.0).max(100.0);
        let verts = [
            Vertex2D::colored(Point::new(20.0, by), Color::rgb(26, 36, 70)),
            Vertex2D::colored(Point::new(bounds.w - 20.0, by), Color::rgb(64, 24, 72)),
            Vertex2D::colored(Point::new(bounds.w - 20.0, by + bh), Color::rgb(18, 56, 62)),
            Vertex2D::colored(Point::new(20.0, by + bh), Color::rgb(14, 22, 34)),
        ];
        c.draw_mesh(&verts, &[0, 1, 2, 0, 2, 3], None);

        let sprites: Vec<Sprite> = (0..256)
            .map(|i| {
                let fx = (i % 32) as f32 / 32.0;
                let fy = (i / 32) as f32 / 8.0;
                let x = 36.0 + fx * (bounds.w - 88.0);
                let y = by + 16.0 + fy * (bh - 48.0);
                let deg = t * 90.0 + (i as f32 * 17.0);
                Sprite::new(Rect::new(x, y, 20.0, 20.0))
                    .transform(Affine::rotate(deg).about(Point::new(x + 10.0, y + 10.0)))
                    .tint(Color::rgba(255, 160 + (i % 95) as u8, 220, 210))
            })
            .collect();
        c.draw_sprites(&sprite_bmp, &sprites);
    })
    .redraw(&phase)
}
