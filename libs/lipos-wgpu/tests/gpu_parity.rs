// SPDX-License-Identifier: MIT OR Apache-2.0
//! Full Design Gallery parity: every built-in Lipos design × palette × HiDPI
//! scale × all 5 interactive frames compared against the CPU rasterizer.

#[path = "common/parity.rs"]
mod parity;

#[allow(dead_code, unexpected_cfgs)]
#[path = "../../lipos-designs/tests/common/gallery.rs"]
mod gallery;

use std::rc::Rc;

use lipos::theme::{Design, SystemPalette};
use lipos_wgpu::{Gpu, GpuRenderer};

#[test]
fn all_designs_palettes_and_scales_match_cpu() {
    let gpu = match Gpu::headless() {
        Ok(g) => Rc::new(g),
        Err(reason) => {
            if std::env::var("LIPOS_REQUIRE_GPU").is_ok_and(|v| v == "1") {
                panic!("LIPOS_REQUIRE_GPU=1 but no GPU adapter: {reason}");
            }
            eprintln!("skipping full gallery GPU parity ({reason})");
            return;
        }
    };

    let designs: [(&str, &'static dyn Design); 5] = [
        ("classic", &lipos_designs::CLASSIC),
        ("cupertino", &lipos_designs::CUPERTINO),
        ("fluent", &lipos_designs::FLUENT),
        ("lipos", &lipos_designs::LIPOS),
        ("material", &lipos_designs::MATERIAL),
    ];
    let palettes = [
        ("dark", SystemPalette::Dark),
        ("light", SystemPalette::Light),
        ("paper", SystemPalette::Paper),
    ];
    let frame_names = ["idle", "focused", "hovered", "pressed", "dropdown"];

    for scale in [1.0f32, 1.25, 2.0] {
        let phys = (
            (gallery::SIZE.0 as f32 * scale).round() as u32,
            (gallery::SIZE.1 as f32 * scale).round() as u32,
        );
        for &(d_name, design) in &designs {
            for &(p_name, palette) in &palettes {
                let cpu_frames = gallery::frames_at_scale(design, palette, scale);
                let g = Rc::clone(&gpu);
                let gpu_frames = gallery::frames_with(design, palette, scale, move |size| {
                    (GpuRenderer::new(g, size), GpuRenderer::read_bgra)
                });
                assert_eq!(cpu_frames.len(), gpu_frames.len());
                for (idx, (cpu, gpu_px)) in cpu_frames.iter().zip(&gpu_frames).enumerate() {
                    parity::assert_parity(
                        &format!("{d_name}/{p_name}/{} @ {scale}x", frame_names[idx]),
                        cpu,
                        gpu_px,
                        phys,
                        1,
                        2,
                        16,
                    );
                }
            }
        }
    }
}
