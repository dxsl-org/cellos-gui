// SPDX-License-Identifier: MIT OR Apache-2.0
//! CPU-vs-GPU frame parity comparator implementing the G4 metric.

use std::collections::VecDeque;

use lipos::testing::Harness;
use lipos::IntoNode;
use lipos_wgpu::GpuRenderer;

/// Return a headless [`GpuRenderer`] or `None` if unavailable (panicking when
/// `LIPOS_REQUIRE_GPU=1` is set).
#[allow(dead_code)]
pub fn headless_or_skip(size: (u32, u32)) -> Option<GpuRenderer> {
    match GpuRenderer::headless(size) {
        Ok(r) => Some(r),
        Err(reason) => {
            if std::env::var("LIPOS_REQUIRE_GPU").is_ok_and(|v| v == "1") {
                panic!("LIPOS_REQUIRE_GPU=1 but no GPU renderer: {reason}");
            }
            eprintln!("skipping GPU parity test ({reason})");
            None
        }
    }
}

/// Summary of pixel differences between CPU and GPU frames.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct DiffStats {
    /// Largest single-channel absolute difference across the frame.
    pub max_channel_diff: u8,
    /// Pixels exceeding their allowed per-channel tolerance.
    pub over_tolerance: usize,
    /// Largest 4-connected cluster of pixels exceeding tolerance.
    pub max_cluster: usize,
    /// First failing pixel `(x, y)` and its `(cpu_bgra, gpu_bgra)`.
    pub first_fail: Option<(u32, u32, [u8; 4], [u8; 4])>,
}

/// Compare `cpu` and `gpu` BGRA frames of `(width, height)` under the G4
/// metric.
///
/// - Interior pixels (all 4-connected neighbors in `cpu` equal to pixel):
///   tolerance is `interior_tol` (`0` for opaque non-AA, `1` for blended/text).
/// - Edge pixels (at least one 4-connected neighbor differs in `cpu`):
///   tolerance is `edge_tol` (`2` for AA edges).
pub fn compare_frames(
    cpu: &[u8],
    gpu: &[u8],
    (width, height): (u32, u32),
    interior_tol: u8,
    edge_tol: u8,
) -> DiffStats {
    assert_eq!(cpu.len(), (width * height * 4) as usize);
    assert_eq!(gpu.len(), cpu.len());
    let (w, h) = (width as usize, height as usize);
    let mut bad = vec![false; w * h];
    let mut max_channel_diff = 0u8;
    let mut over_tolerance = 0usize;
    let mut first_fail = None;

    let px = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
        let i = (y * w + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    };

    for y in 0..h {
        for x in 0..w {
            let c = px(cpu, x, y);
            let g = px(gpu, x, y);
            let d = (0..4).map(|k| c[k].abs_diff(g[k])).max().unwrap_or(0);
            if d > max_channel_diff {
                max_channel_diff = d;
            }
            let is_edge = (x > 0 && px(cpu, x - 1, y) != c)
                || (x + 1 < w && px(cpu, x + 1, y) != c)
                || (y > 0 && px(cpu, x, y - 1) != c)
                || (y + 1 < h && px(cpu, x, y + 1) != c);
            let tol = if is_edge { edge_tol } else { interior_tol };
            if d > tol {
                bad[y * w + x] = true;
                over_tolerance += 1;
                if first_fail.is_none() {
                    first_fail = Some((x as u32, y as u32, c, g));
                }
            }
        }
    }

    let max_cluster = largest_cluster(&bad, w, h);
    DiffStats {
        max_channel_diff,
        over_tolerance,
        max_cluster,
        first_fail,
    }
}

fn largest_cluster(bad: &[bool], w: usize, h: usize) -> usize {
    let mut seen = vec![false; bad.len()];
    let mut best = 0usize;
    let mut q = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            let start = y * w + x;
            if !bad[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            q.push_back((x, y));
            let mut size = 0usize;
            while let Some((cx, cy)) = q.pop_front() {
                size += 1;
                let neighbors = [
                    cx.checked_sub(1).map(|nx| (nx, cy)),
                    (cx + 1 < w).then_some((cx + 1, cy)),
                    cy.checked_sub(1).map(|ny| (cx, ny)),
                    (cy + 1 < h).then_some((cx, cy + 1)),
                ];
                for (nx, ny) in neighbors.into_iter().flatten() {
                    let ni = ny * w + nx;
                    if bad[ni] && !seen[ni] {
                        seen[ni] = true;
                        q.push_back((nx, ny));
                    }
                }
            }
            if size > best {
                best = size;
            }
        }
    }
    best
}

/// Assert that `label` passes the G4 metric (`over_tolerance == 0` when
/// `allow_cluster == 0`, else `max_cluster <= allow_cluster`).
pub fn assert_parity(
    label: &str,
    cpu: &[u8],
    gpu: &[u8],
    size: (u32, u32),
    interior_tol: u8,
    edge_tol: u8,
    allow_cluster: usize,
) {
    let stats = compare_frames(cpu, gpu, size, interior_tol, edge_tol);
    let ok = if allow_cluster == 0 {
        stats.over_tolerance == 0
    } else {
        stats.max_cluster <= allow_cluster
    };
    assert!(
        ok,
        "{label}: parity failed (size={size:?}, interior_tol={interior_tol}, edge_tol={edge_tol}, allow_cluster={allow_cluster}): {stats:?}"
    );
}

/// Run the same widget tree builder on CPU and GPU harnesses across scales
/// `1.0`, `1.25` and `2.0` and assert G4 parity.
#[allow(dead_code)]
pub fn assert_widget_parity<N: IntoNode>(
    label: &str,
    logical_size: (u32, u32),
    interior_tol: u8,
    edge_tol: u8,
    build: impl Fn() -> N,
) {
    assert_widget_parity_cluster(label, logical_size, interior_tol, edge_tol, 0, build);
}

/// Like [`assert_widget_parity`] allowing isolated edge-tie clusters up to
/// `allow_cluster` pixels (per G4, ≤ 16).
#[allow(dead_code)]
pub fn assert_widget_parity_cluster<N: IntoNode>(
    label: &str,
    logical_size: (u32, u32),
    interior_tol: u8,
    edge_tol: u8,
    allow_cluster: usize,
    build: impl Fn() -> N,
) {
    for scale in [1.0f32, 1.25, 2.0] {
        let phys = (
            (logical_size.0 as f32 * scale).round() as u32,
            (logical_size.1 as f32 * scale).round() as u32,
        );
        let Some(gpu_renderer) = headless_or_skip(phys) else {
            return;
        };
        let mut cpu_ui = Harness::with_scale(build(), phys, scale);
        let mut gpu_ui =
            Harness::with_renderer(build(), gpu_renderer, scale, GpuRenderer::read_bgra);
        let cpu = cpu_ui.frame();
        let gpu = gpu_ui.frame();
        assert_parity(
            &format!("{label} @ scale {scale}"),
            &cpu,
            &gpu,
            phys,
            interior_tol,
            edge_tol,
            allow_cluster,
        );
    }
}
