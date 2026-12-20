// SPDX-License-Identifier: MIT OR Apache-2.0
//! Per-call CPU-vs-GPU parity tests for `lipos-wgpu`.

#[path = "common/parity.rs"]
mod parity;

use lipos::layout::{Point, Rect};
use lipos::math::Affine;
use lipos::render::{
    Bitmap, BoxShadow, BufferTarget, Color, FillRule, GradientStop, LayerStyle, LineCap, LineJoin,
    LinearGradient, Paint, Path, RadialGradient, Radii, Renderer, Sprite, StrokeStyle,
    TargetRenderer, Texture, Vertex2D,
};
use lipos::text::FontId;
use lipos::widgets::{Drawing, Image};

#[test]
fn opaque_and_translucent_rect_grids_match_cpu() {
    parity::assert_widget_parity("rect_grids", (160, 120), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(28, 32, 42));
            for row in 0..4 {
                for col in 0..5 {
                    let r = Rect::new(8.0 + col as f32 * 28.0, 8.0 + row as f32 * 24.0, 22.0, 18.0);
                    let color = Color::rgba(
                        40 + col as u8 * 45,
                        60 + row as u8 * 50,
                        200 - col as u8 * 30,
                        if (row + col) % 2 == 0 { 255 } else { 150 },
                    );
                    c.fill_rect(r, color);
                }
            }
        })
    });
}

#[test]
fn opaque_rects_are_exact_zero_diff() {
    parity::assert_widget_parity("opaque_rects_exact", (120, 80), 0, 0, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(12, 34, 56));
            c.fill_rect(Rect::new(10.0, 10.0, 40.0, 25.0), Color::rgb(220, 80, 40));
            c.fill_rect(Rect::new(45.0, 20.0, 50.0, 40.0), Color::rgb(40, 190, 110));
        })
    });
}

#[test]
fn wu_lines_all_octants_and_clipped_endpoints_match_cpu() {
    parity::assert_widget_parity("wu_lines", (160, 140), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(18, 20, 26));
            let center = Point::new(80.0, 70.0);
            let endpoints = [
                (150.0, 70.0),
                (10.0, 70.0),
                (80.0, 10.0),
                (80.0, 130.0),
                (140.0, 20.0),
                (145.3, 45.7),
                (110.2, 128.4),
                (22.6, 115.1),
                (18.4, 24.9),
                (55.1, 12.3),
                (-30.0, 20.0),
                (210.0, 175.0),
            ];
            for (i, (ex, ey)) in endpoints.into_iter().enumerate() {
                let col = if i % 2 == 0 {
                    Color::rgb(240, 210, 80)
                } else {
                    Color::rgba(90, 200, 255, 190)
                };
                c.draw_line(center, Point::new(ex, ey), col);
            }
        })
    });
}

#[test]
fn nested_square_clips_and_overflow_depth_match_cpu() {
    parity::assert_widget_parity("square_clips", (160, 120), 0, 0, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(20, 20, 24));
            c.push_clip(Rect::new(10.0, 10.0, 120.0, 90.0), Radii::ZERO);
            c.fill_rect(bounds, Color::rgb(50, 80, 140));
            c.push_clip(Rect::new(30.0, 25.0, 80.0, 60.0), Radii::ZERO);
            c.fill_rect(bounds, Color::rgb(180, 70, 90));
            // Push past CLIP_STACK_DEPTH (32); extra pushes and pops must absorb.
            for _ in 0..40 {
                c.push_clip(Rect::new(50.0, 40.0, 20.0, 20.0), Radii::ZERO);
            }
            c.fill_rect(bounds, Color::rgb(90, 210, 130));
            for _ in 0..40 {
                c.pop_clip();
            }
            c.fill_rect(Rect::new(35.0, 30.0, 12.0, 12.0), Color::rgb(255, 255, 255));
            c.pop_clip();
            c.pop_clip();
        })
    });
}

#[test]
fn partial_damage_preserves_untouched_pixels_and_resize_clears() {
    let size = (120, 90);
    let Some(mut gpu) = parity::headless_or_skip(size) else {
        return;
    };
    let mut cpu = TargetRenderer::new(BufferTarget::new(size.0, size.1));

    let draw_first = |c: &mut dyn lipos::render::Canvas| {
        c.fill_rect(Rect::new(0.0, 0.0, 120.0, 90.0), Color::rgb(30, 40, 50));
        c.fill_rect(Rect::new(10.0, 10.0, 40.0, 40.0), Color::rgb(220, 60, 60));
    };
    cpu.render(None, &mut |c| draw_first(c));
    gpu.render(None, &mut |c| draw_first(c));
    assert!(gpu.take_rendered());
    assert!(!gpu.take_rendered());

    // Partial damage touches only the right half; left red box must remain intact.
    let damage = Rect::new(60.0, 0.0, 60.0, 90.0);
    let draw_second = |c: &mut dyn lipos::render::Canvas| {
        c.push_clip(damage, Radii::ZERO);
        c.fill_rect(Rect::new(0.0, 0.0, 120.0, 90.0), Color::rgb(60, 180, 90));
        c.pop_clip();
    };
    cpu.render(Some(damage), &mut |c| draw_second(c));
    gpu.render(Some(damage), &mut |c| draw_second(c));
    assert!(gpu.take_rendered());

    parity::assert_parity(
        "partial_damage",
        cpu.target().pixels(),
        &gpu.read_bgra(),
        size,
        0,
        0,
        0,
    );

    // Resize updates dimensions and renders cleanly.
    assert!(gpu.resize(80, 60));
    assert!(!gpu.resize(80, 60));
    assert_eq!(gpu.size(), (80, 60));
    gpu.render(None, &mut |c| {
        c.fill_rect(Rect::new(0.0, 0.0, 80.0, 60.0), Color::rgb(10, 20, 30));
    });
    let px = gpu.read_bgra();
    assert_eq!(px.len(), 80 * 60 * 4);
    assert_eq!(&px[0..4], &[30, 20, 10, 255]);
}

#[test]
fn rounded_rects_strokes_and_gradients_match_cpu() {
    parity::assert_widget_parity("rrects_gradients", (240, 180), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(22, 24, 30));

            // Solid, uneven radii, pill (radii >= half).
            c.fill_round_rect(
                Rect::new(10.0, 10.0, 60.0, 40.0),
                Radii {
                    top_left: 2.0,
                    top_right: 12.0,
                    bottom_right: 20.0,
                    bottom_left: 6.0,
                },
                &Paint::Solid(Color::rgba(220, 90, 60, 210)),
            );
            c.fill_round_rect(
                Rect::new(80.0, 10.0, 70.0, 28.0),
                Radii::all(40.0),
                &Paint::Solid(Color::rgb(50, 170, 230)),
            );

            // Multi-stop linear gradients at several angles.
            let lin1 = Paint::Linear(LinearGradient {
                angle: 37.0,
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Color::rgb(240, 60, 120),
                    },
                    GradientStop {
                        offset: 0.45,
                        color: Color::rgba(255, 220, 40, 200),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Color::rgb(40, 120, 250),
                    },
                ],
            });
            c.fill_round_rect(Rect::new(10.0, 60.0, 100.0, 50.0), Radii::all(12.0), &lin1);

            // Off-center radial gradient.
            let rad = Paint::Radial(RadialGradient {
                center: Point::new(0.3, 0.35),
                radius: 0.9,
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Color::rgb(255, 255, 220),
                    },
                    GradientStop {
                        offset: 0.6,
                        color: Color::rgba(80, 210, 140, 220),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Color::rgb(20, 40, 90),
                    },
                ],
            });
            c.fill_round_rect(Rect::new(120.0, 60.0, 105.0, 55.0), Radii::all(16.0), &rad);

            // Strokes at widths 1.0, 1.5, 3.0, 8.0 with solid and gradient paints.
            c.stroke_round_rect(
                Rect::new(10.0, 125.0, 48.0, 40.0),
                Radii::all(8.0),
                1.0,
                &Paint::Solid(Color::rgb(240, 240, 240)),
            );
            c.stroke_round_rect(
                Rect::new(66.0, 125.0, 48.0, 40.0),
                Radii::all(10.0),
                1.5,
                &lin1,
            );
            c.stroke_round_rect(
                Rect::new(122.0, 125.0, 48.0, 40.0),
                Radii::all(14.0),
                3.0,
                &rad,
            );
            c.stroke_round_rect(
                Rect::new(178.0, 125.0, 50.0, 40.0),
                Radii::all(16.0),
                8.0,
                &Paint::Solid(Color::rgba(255, 180, 40, 180)),
            );
        })
    });
}

#[test]
fn wide_lines_and_drop_shadows_match_cpu() {
    parity::assert_widget_parity("wide_lines_shadows", (220, 160), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(235, 238, 244));

            // Hard shadow (blur = 0).
            let r1 = Rect::new(20.0, 20.0, 60.0, 38.0);
            c.draw_shadow(
                r1,
                Radii::all(8.0),
                &BoxShadow {
                    color: Color::rgba(0, 0, 0, 110),
                    blur: 0.0,
                    offset_x: 5.0,
                    offset_y: 6.0,
                },
            );
            c.fill_round_rect(
                r1,
                Radii::all(8.0),
                &Paint::Solid(Color::rgba(255, 255, 255, 200)),
            );

            // Soft shadow over translucent box (interior must remain clean).
            let r2 = Rect::new(115.0, 24.0, 74.0, 48.0);
            c.draw_shadow(
                r2,
                Radii::all(12.0),
                &BoxShadow {
                    color: Color::rgba(15, 25, 60, 140),
                    blur: 18.0,
                    offset_x: 4.0,
                    offset_y: 8.0,
                },
            );
            c.fill_round_rect(
                r2,
                Radii::all(12.0),
                &Paint::Solid(Color::rgba(255, 240, 230, 180)),
            );

            // Wide lines at several widths and angles.
            c.stroke_line(
                Point::new(16.0, 105.0),
                Point::new(72.0, 140.0),
                3.0,
                Color::rgb(30, 90, 210),
            );
            c.stroke_line(
                Point::new(82.0, 142.0),
                Point::new(130.0, 98.0),
                6.5,
                Color::rgba(210, 50, 90, 190),
            );
            c.stroke_line(
                Point::new(145.0, 115.0),
                Point::new(205.0, 115.0),
                4.0,
                Color::rgb(30, 150, 80),
            );
            c.stroke_line(
                Point::new(175.0, 95.0),
                Point::new(175.0, 148.0),
                2.5,
                Color::rgb(90, 40, 160),
            );
        })
    });
}

#[test]
fn rounded_clips_and_opacity_groups_match_cpu() {
    parity::assert_widget_parity("rounded_clips_opacity", (200, 150), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(28, 34, 46));
            // Contrasting stripes behind the clips so corner restore is obvious.
            for i in 0..10 {
                c.fill_rect(
                    Rect::new(i as f32 * 20.0, 0.0, 10.0, bounds.h),
                    Color::rgb(60, 72, 92),
                );
            }

            // Nested rounded clips 3 deep.
            c.push_clip(Rect::new(12.0, 12.0, 90.0, 120.0), Radii::all(18.0));
            c.fill_rect(bounds, Color::rgb(220, 80, 60));
            c.push_clip(Rect::new(24.0, 24.0, 66.0, 96.0), Radii::all(14.0));
            c.fill_rect(bounds, Color::rgb(50, 180, 120));
            c.push_opacity(0.55);
            c.fill_rect(Rect::new(10.0, 40.0, 100.0, 40.0), Color::rgb(40, 90, 240));
            c.fill_round_rect(
                Rect::new(35.0, 55.0, 44.0, 44.0),
                Radii::all(12.0),
                &Paint::Solid(Color::rgb(255, 220, 50)),
            );
            c.pop_opacity();
            c.pop_clip();
            c.pop_clip();

            // Rounded clip inside an opacity group.
            c.push_opacity(0.6);
            c.push_clip(Rect::new(112.0, 18.0, 76.0, 110.0), Radii::all(20.0));
            c.fill_rect(
                Rect::new(105.0, 10.0, 90.0, 130.0),
                Color::rgb(230, 130, 40),
            );
            c.fill_rect(Rect::new(125.0, 35.0, 50.0, 70.0), Color::rgb(120, 60, 210));
            c.pop_clip();
            c.pop_opacity();
        })
    });
}

#[test]
fn text_runs_latin_vietnamese_and_sizes_match_cpu() {
    parity::assert_widget_parity("text_runs", (300, 160), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let fonts = cx.font.fonts();
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(248, 249, 252));
            let samples = [
                (
                    "Hello Lipos GPU 11px",
                    FontId::UI,
                    11.0,
                    Color::rgb(20, 24, 32),
                    10.0,
                ),
                (
                    "Tiếng Việt: Ă Â Ê Ô Ơ Ư Đ — mượt mà!",
                    FontId::UI_SEMIBOLD,
                    14.0,
                    Color::rgb(20, 70, 180),
                    30.0,
                ),
                (
                    "fn main() -> u32 { 42 }",
                    FontId::MONO,
                    20.0,
                    Color::rgba(190, 40, 80, 200),
                    56.0,
                ),
                ("48px Big", FontId::UI, 48.0, Color::rgb(30, 130, 70), 86.0),
            ];
            for (text, font, px, color, y) in samples {
                let run = fonts.shape(text, font, px);
                c.draw_text_run(Point::new(10.0, y), &run, color, fonts);
            }
        })
    });
}

fn sample_bitmap(w: u32, h: u32) -> Bitmap {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let b = ((x * 255) / w.max(1)) as u8;
            let g = ((y * 255) / h.max(1)) as u8;
            let r = (((x + y) * 127) / (w + h).max(1)) as u8;
            // Transparent outer ring so alpha-weighted resampling is exercised.
            let border = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            let a = if border {
                0
            } else if (x + y) % 5 == 0 {
                160
            } else {
                255
            };
            px.extend_from_slice(&[b, g, r, a]);
        }
    }
    Bitmap::from_bgra(w, h, px).expect("sized")
}

#[test]
fn bitmaps_exact_enlarged_shrunk_and_mip_match_cpu() {
    let bmp_small = sample_bitmap(16, 16);
    let bmp_large = sample_bitmap(96, 64);

    // 1:1 exact bitmap parity (0 channel diff at scale 1).
    let size = (64, 64);
    if let Some(gpu_r) = parity::headless_or_skip(size) {
        let b1 = bmp_small.clone();
        let b2 = bmp_small.clone();
        let mut cpu_ui = lipos::testing::Harness::with_scale(
            Drawing::new(move |cx, bounds| {
                cx.canvas.fill_rect(bounds, Color::rgb(30, 35, 45));
                cx.canvas
                    .draw_bitmap(Rect::new(12.0, 14.0, 16.0, 16.0), &b1);
            }),
            size,
            1.0,
        );
        let mut gpu_ui = lipos::testing::Harness::with_renderer(
            Drawing::new(move |cx, bounds| {
                cx.canvas.fill_rect(bounds, Color::rgb(30, 35, 45));
                cx.canvas
                    .draw_bitmap(Rect::new(12.0, 14.0, 16.0, 16.0), &b2);
            }),
            gpu_r,
            1.0,
            lipos_wgpu::GpuRenderer::read_bgra,
        );
        parity::assert_parity(
            "bitmap_1to1",
            &cpu_ui.frame(),
            &gpu_ui.frame(),
            size,
            1,
            1,
            0,
        );
    }

    parity::assert_widget_parity("bitmaps_scaled", (220, 150), 1, 2, move || {
        let s = bmp_small.clone();
        let l = bmp_large.clone();
        Drawing::new(move |cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(28, 32, 40));
            // 1:1
            c.draw_bitmap(Rect::new(8.0, 8.0, 16.0, 16.0), &s);
            // Enlarged x1.5 and x3
            c.draw_bitmap(Rect::new(32.0, 8.0, 24.0, 24.0), &s);
            c.draw_bitmap(Rect::new(64.0, 8.0, 48.0, 48.0), &s);
            // Shrunk x0.5 and x0.25 (triggers MipCache halving levels)
            c.draw_bitmap(Rect::new(120.0, 8.0, 48.0, 32.0), &l);
            c.draw_bitmap(Rect::new(120.0, 50.0, 24.0, 16.0), &l);
            // Fractional destination with non-uniform scale
            c.draw_bitmap(Rect::new(10.4, 70.3, 88.2, 62.6), &l);
        })
    });
}

#[test]
fn live_texture_version_updates_between_frames() {
    let size = (96, 64);
    let Some(gpu_r) = parity::headless_or_skip(size) else {
        return;
    };
    let tex = Texture::new(32, 32);
    tex.update(|px| {
        for chunk in px.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&[20, 40, 220, 255]); // Red
        }
    });
    let mut cpu_ui = lipos::testing::Harness::with_scale(Image::texture(tex.clone()), size, 1.0);
    let mut gpu_ui = lipos::testing::Harness::with_renderer(
        Image::texture(tex.clone()),
        gpu_r,
        1.0,
        lipos_wgpu::GpuRenderer::read_bgra,
    );
    let cpu1 = cpu_ui.frame();
    let gpu1 = gpu_ui.frame();
    parity::assert_parity("texture_v1", &cpu1, &gpu1, size, 1, 2, 0);

    // Update texture pixels in-place (same id, bumped version).
    tex.update(|px| {
        for chunk in px.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&[220, 180, 30, 255]); // Cyan-blue
        }
    });
    let cpu2 = cpu_ui.frame();
    let gpu2 = gpu_ui.frame();
    assert_ne!(cpu1, cpu2, "texture update must repaint");
    parity::assert_parity("texture_v2", &cpu2, &gpu2, size, 1, 2, 0);
}

#[test]
fn transformed_layers_uniform_rotated_and_skewed_match_cpu() {
    parity::assert_widget_parity("transformed_layers", (240, 170), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let fonts = cx.font.fonts();
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(26, 30, 38));

            // Uniform scale + translation + opacity.
            let b1 = Rect::new(10.0, 10.0, 60.0, 40.0);
            let s1 = LayerStyle {
                opacity: 0.85,
                transform: Affine::translate(15.0, 10.0).then(Affine::scale(1.25, 1.25)),
            };
            c.paint_layer(b1, &s1, &mut |lc| {
                lc.fill_round_rect(b1, Radii::all(8.0), &Paint::Solid(Color::rgb(60, 140, 220)));
            });

            // Rotated layer containing rounded clip, opacity and text.
            let b2 = Rect::new(90.0, 30.0, 90.0, 60.0);
            let s2 = LayerStyle {
                opacity: 0.9,
                transform: Affine::rotate(22.0).about(Point::new(135.0, 60.0)),
            };
            let run = fonts.shape("Rotate", FontId::UI_SEMIBOLD, 14.0);
            c.paint_layer(b2, &s2, &mut |lc| {
                lc.push_clip(b2, Radii::all(12.0));
                lc.fill_rect(b2, Color::rgb(210, 80, 90));
                lc.push_opacity(0.6);
                lc.fill_rect(Rect::new(95.0, 35.0, 40.0, 24.0), Color::rgb(255, 220, 60));
                lc.pop_opacity();
                lc.draw_text_run(Point::new(102.0, 60.0), &run, Color::WHITE, fonts);
                lc.pop_clip();
            });

            // Skewed layer.
            let b3 = Rect::new(30.0, 105.0, 80.0, 40.0);
            let s3 = LayerStyle {
                opacity: 1.0,
                transform: Affine([1.0, 0.15, -0.25, 1.0, 20.0, -5.0]),
            };
            c.paint_layer(b3, &s3, &mut |lc| {
                lc.fill_round_rect(b3, Radii::all(6.0), &Paint::Solid(Color::rgb(70, 190, 120)));
            });
        })
    });
}

#[test]
fn scroll_rect_up_down_and_refusal_conditions_match_cpu() {
    let size = (120, 120);
    let Some(mut gpu) = parity::headless_or_skip(size) else {
        return;
    };
    let mut cpu = TargetRenderer::new(BufferTarget::new(size.0, size.1));

    let draw_stripes = |c: &mut dyn lipos::render::Canvas| {
        c.fill_rect(Rect::new(0.0, 0.0, 120.0, 120.0), Color::rgb(20, 24, 30));
        for i in 0..8 {
            c.fill_rect(
                Rect::new(10.0, 10.0 + i as f32 * 12.0, 100.0, 10.0),
                Color::rgb(40 + i as u8 * 25, 100, 220 - i as u8 * 20),
            );
        }
    };
    cpu.render(None, &mut |c| draw_stripes(c));
    gpu.render(None, &mut |c| draw_stripes(c));

    // Scroll down by 24 px, then repaint uncovered top strip.
    let area = Rect::new(10.0, 10.0, 100.0, 96.0);
    let mut cpu_ok = false;
    let mut gpu_ok = false;
    let do_scroll = |c: &mut dyn lipos::render::Canvas, dy: f32, ok: &mut bool| {
        *ok = c.scroll_rect(area, dy);
        let strip = if dy > 0.0 {
            Rect::new(area.x, area.y, area.w, dy)
        } else {
            Rect::new(area.x, area.y + area.h + dy, area.w, -dy)
        };
        c.fill_rect(strip, Color::rgb(230, 180, 40));
    };
    cpu.render(Some(area), &mut |c| do_scroll(c, 24.0, &mut cpu_ok));
    gpu.render(Some(area), &mut |c| do_scroll(c, 24.0, &mut gpu_ok));
    assert!(cpu_ok && gpu_ok);
    parity::assert_parity(
        "scroll_down",
        cpu.target().pixels(),
        &gpu.read_bgra(),
        size,
        0,
        0,
        0,
    );

    // Scroll up by 16 px, then repaint uncovered bottom strip.
    cpu.render(Some(area), &mut |c| do_scroll(c, -16.0, &mut cpu_ok));
    gpu.render(Some(area), &mut |c| do_scroll(c, -16.0, &mut gpu_ok));
    assert!(cpu_ok && gpu_ok);
    parity::assert_parity(
        "scroll_up",
        cpu.target().pixels(),
        &gpu.read_bgra(),
        size,
        0,
        0,
        0,
    );

    // Refusal conditions (fractional dy, out-of-bounds, shift >= h).
    gpu.render(None, &mut |c| {
        assert!(!c.scroll_rect(area, 12.5));
        assert!(!c.scroll_rect(Rect::new(-1.0, 0.0, 50.0, 50.0), 4.0));
        assert!(!c.scroll_rect(Rect::new(10.0, 10.0, 200.0, 50.0), 4.0));
        assert!(!c.scroll_rect(area, 96.0));
    });
}

#[test]
fn vector_paths_fill_rules_curves_gradients_and_strokes_match_cpu() {
    parity::assert_widget_parity("vector_paths", (260, 180), 1, 2, || {
        Drawing::new(|cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(20, 24, 32));

            // 5-point self-intersecting star: NonZero (filled center) vs EvenOdd (hollow center).
            let star = |ox: f32, oy: f32, r: f32| {
                let mut b = Path::builder();
                let mut pts = Vec::new();
                for k in 0..5 {
                    let a = -core::f32::consts::FRAC_PI_2
                        + (k as f32 * 2.0) * core::f32::consts::TAU / 5.0;
                    pts.push(Point::new(ox + r * a.cos(), oy + r * a.sin()));
                }
                b.polygon(&pts);
                b.build()
            };
            c.fill_path(
                &star(45.0, 48.0, 32.0),
                FillRule::NonZero,
                &Paint::Solid(Color::rgb(245, 195, 50)),
            );
            c.fill_path(
                &star(120.0, 48.0, 32.0),
                FillRule::EvenOdd,
                &Paint::Solid(Color::rgb(80, 200, 245)),
            );

            // Cubic Bezier area chart filled with a linear gradient + stroked top curve.
            let mut area = Path::builder();
            area.move_to(Point::new(165.0, 82.0))
                .line_to(Point::new(165.0, 52.0))
                .cubic_to(
                    Point::new(185.0, 12.0),
                    Point::new(210.0, 74.0),
                    Point::new(248.0, 22.0),
                )
                .line_to(Point::new(248.0, 82.0))
                .close();
            let area_path = area.build();
            let chart_grad = Paint::linear(
                0.0,
                [
                    Color::rgba(40, 110, 240, 40),
                    Color::rgba(60, 220, 180, 220),
                ],
            );
            c.fill_path(&area_path, FillRule::NonZero, &chart_grad);

            let mut curve = Path::builder();
            curve.move_to(Point::new(165.0, 52.0)).cubic_to(
                Point::new(185.0, 12.0),
                Point::new(210.0, 74.0),
                Point::new(248.0, 22.0),
            );
            c.stroke_path(
                &curve.build(),
                &StrokeStyle::new(3.0).with_cap(LineCap::Round),
                &Paint::Solid(Color::rgb(140, 255, 220)),
            );

            // Circle + arc gauge + stroked polyline with Miter/Bevel/Square caps.
            let mut gauge = Path::builder();
            gauge.arc(Point::new(45.0, 132.0), 26.0, -2.4, 3.8);
            c.stroke_path(
                &gauge.build(),
                &StrokeStyle::new(6.0).with_cap(LineCap::Round),
                &Paint::radial([Color::rgb(255, 110, 80), Color::rgb(180, 50, 220)]),
            );

            let mut zig = Path::builder();
            zig.move_to(Point::new(98.0, 152.0))
                .line_to(Point::new(124.0, 108.0))
                .line_to(Point::new(152.0, 150.0))
                .line_to(Point::new(178.0, 112.0));
            c.stroke_path(
                &zig.build(),
                &StrokeStyle::new(5.0)
                    .with_cap(LineCap::Square)
                    .with_join(LineJoin::Miter(4.0)),
                &Paint::Solid(Color::rgb(230, 90, 130)),
            );

            let mut bev = Path::builder();
            bev.move_to(Point::new(196.0, 152.0))
                .line_to(Point::new(222.0, 108.0))
                .line_to(Point::new(248.0, 152.0));
            c.stroke_path(
                &bev.build(),
                &StrokeStyle::new(5.0)
                    .with_cap(LineCap::Butt)
                    .with_join(LineJoin::Bevel),
                &Paint::Solid(Color::rgb(110, 220, 120)),
            );
        })
    });
}

#[test]
fn sprites_batch_rotated_scaled_tinted_and_subrects_match_cpu() {
    let sheet = sample_bitmap(32, 32);
    parity::assert_widget_parity("sprites_batch", (220, 160), 1, 2, move || {
        let bmp = sheet.clone();
        Drawing::new(move |cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(18, 22, 30));
            let sprites = [
                // Full bitmap rotated about its center.
                Sprite::new(Rect::new(20.0, 20.0, 48.0, 48.0))
                    .transform(Affine::rotate(25.0).about(Point::new(44.0, 44.0))),
                // Sprite-sheet quadrant scaled and tinted translucent.
                Sprite::new(Rect::new(90.0, 20.0, 44.0, 44.0))
                    .src(Rect::new(4.0, 4.0, 16.0, 16.0))
                    .transform(Affine::rotate(-35.0).about(Point::new(112.0, 42.0)))
                    .tint(Color::rgba(255, 180, 100, 190)),
                // Non-uniform scale sprite.
                Sprite::new(Rect::new(150.0, 30.0, 40.0, 24.0))
                    .src(Rect::new(10.0, 8.0, 18.0, 18.0))
                    .transform(
                        Affine::translate(0.0, 10.0)
                            .then(Affine::scale(1.2, 1.8).about(Point::new(170.0, 42.0))),
                    )
                    .tint(Color::rgba(140, 220, 255, 220)),
                // Sprite inside a rounded clip.
                Sprite::new(Rect::new(30.0, 95.0, 64.0, 44.0))
                    .transform(Affine::rotate(12.0).about(Point::new(62.0, 117.0))),
            ];
            c.draw_sprites(&bmp, &sprites[..3]);
            c.push_clip(Rect::new(28.0, 92.0, 68.0, 48.0), Radii::all(14.0));
            c.draw_sprites(&bmp, &sprites[3..]);
            c.pop_clip();
        })
    });
}

#[test]
fn meshes_gouraud_and_textured_shared_edges_match_cpu() {
    let tex = sample_bitmap(32, 32);
    // Hardware triangle rasterizers snap vertices to sub-pixel grids, causing
    // occasional 1-px silhouette tie breaks; allow tiny isolated clusters (<= 4).
    parity::assert_widget_parity_cluster("meshes_2d", (220, 150), 1, 2, 4, move || {
        let bmp = tex.clone();
        Drawing::new(move |cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(20, 22, 28));

            // Untextured Gouraud-shaded translucent quad (2 triangles sharing diagonal).
            let verts = [
                Vertex2D::colored(Point::new(16.0, 16.0), Color::rgba(255, 60, 80, 200)),
                Vertex2D::colored(Point::new(98.0, 22.0), Color::rgba(60, 240, 120, 200)),
                Vertex2D::colored(Point::new(92.0, 124.0), Color::rgba(60, 120, 255, 200)),
                Vertex2D::colored(Point::new(18.0, 118.0), Color::rgba(255, 230, 50, 200)),
            ];
            c.draw_mesh(&verts, &[0, 1, 2, 0, 2, 3], None);

            // Textured + vertex-tinted mesh inside a rounded clip.
            c.push_clip(Rect::new(112.0, 18.0, 96.0, 112.0), Radii::all(16.0));
            let tverts = [
                Vertex2D::new(Point::new(116.0, 24.0), Point::new(0.0, 0.0), Color::WHITE),
                Vertex2D::new(
                    Point::new(204.0, 20.0),
                    Point::new(1.0, 0.0),
                    Color::rgba(255, 220, 160, 230),
                ),
                Vertex2D::new(
                    Point::new(198.0, 126.0),
                    Point::new(1.0, 1.0),
                    Color::rgba(160, 220, 255, 230),
                ),
                Vertex2D::new(Point::new(114.0, 122.0), Point::new(0.0, 1.0), Color::WHITE),
            ];
            c.draw_mesh(&tverts, &[0, 1, 2, 0, 2, 3], Some(&bmp));
            c.pop_clip();
        })
    });
}

#[test]
fn mesh_extreme_uvs_clamp_without_overflow() {
    let tex = sample_bitmap(16, 16);
    parity::assert_widget_parity("mesh_extreme_uv", (64, 64), 1, 2, move || {
        let bmp = tex.clone();
        Drawing::new(move |cx, bounds| {
            let c = &mut *cx.canvas;
            c.fill_rect(bounds, Color::rgb(12, 14, 18));
            let verts = [
                Vertex2D::new(
                    Point::new(8.0, 8.0),
                    Point::new(1.0e12, 1.0e12),
                    Color::WHITE,
                ),
                Vertex2D::new(
                    Point::new(56.0, 8.0),
                    Point::new(1.0e12, 1.0e12),
                    Color::WHITE,
                ),
                Vertex2D::new(
                    Point::new(56.0, 56.0),
                    Point::new(1.0e12, 1.0e12),
                    Color::WHITE,
                ),
                Vertex2D::new(
                    Point::new(8.0, 56.0),
                    Point::new(1.0e12, 1.0e12),
                    Color::WHITE,
                ),
            ];
            c.draw_mesh(&verts, &[0, 1, 2, 0, 2, 3], Some(&bmp));
        })
    });
}
