// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exact analytic pixel-area coverage rasterizer for 2D vector paths (`no_std`).
//!
//! Computes the exact signed horizontal-ray area integral of directed polygon
//! edges over each pixel `[px, px + 1] × [py, py + 1]`, matching the GPU
//! `KIND_PATH_BAND` shader formula for formula.

extern crate alloc;
use alloc::vec::Vec;

use super::paint::Paint;
use super::path::FillRule;
use crate::layout::Rect;

/// Exact signed coverage contribution of directed segment `(x0, y0) -> (x1, y1)`
/// to pixel `[px, px + 1] × [py, py + 1]`.
pub fn segment_pixel_area(px: f32, py: f32, edge: [f32; 4]) -> f32 {
    let [x0, y0, x1, y1] = edge;
    let (dir, xa, ya, xb, yb) = if y1 > y0 {
        (1.0f32, x0, y0, x1, y1)
    } else {
        (-1.0f32, x1, y1, x0, y0)
    };
    let py1 = py + 1.0;
    if yb <= py || ya >= py1 {
        return 0.0;
    }
    let cy0 = ya.clamp(py, py1);
    let cy1 = yb.clamp(py, py1);
    let dy = cy1 - cy0;
    if dy <= 0.0 {
        return 0.0;
    }
    let inv_slope = (xb - xa) / (yb - ya);
    let cx0 = xa + (cy0 - ya) * inv_slope;
    let cx1 = xa + (cy1 - ya) * inv_slope;
    let xmin = cx0.min(cx1);
    let xmax = cx0.max(cx1);
    let px1 = px + 1.0;

    if xmax <= px {
        return dir * dy;
    }
    if xmin >= px1 {
        return 0.0;
    }
    if xmin >= px && xmax <= px1 {
        return dir * dy * (px1 - 0.5 * (cx0 + cx1));
    }

    let dx = cx1 - cx0;
    let mut y_left = cy0;
    let mut y_right = cy1;
    if libm::fabsf(dx) > 1e-8 {
        y_left = (cy0 + (px - cx0) / dx * dy).clamp(cy0, cy1);
        y_right = (cy0 + (px1 - cx0) / dx * dy).clamp(cy0, cy1);
    }
    let (ya_cut, yb_cut) = if y_left <= y_right {
        (y_left, y_right)
    } else {
        (y_right, y_left)
    };
    let ys = [cy0, ya_cut, yb_cut, cy1];
    let mut area = 0.0f32;
    for w in ys.windows(2) {
        let h = w[1] - w[0];
        if h <= 0.0 {
            continue;
        }
        let ym = 0.5 * (w[0] + w[1]);
        let xm = xa + (ym - ya) * inv_slope;
        area += h * (px1 - xm).clamp(0.0, 1.0);
    }
    dir * area
}

/// Convert raw winding sum into `[0.0, 1.0]` coverage under `rule`.
pub fn winding_coverage(winding: f32, rule: FillRule) -> f32 {
    let a = libm::fabsf(winding);
    match rule {
        FillRule::NonZero => a.min(1.0),
        FillRule::EvenOdd => {
            let m = libm::fmodf(a, 2.0);
            if m > 1.0 {
                2.0 - m
            } else {
                m
            }
        }
    }
}

/// Rasterize directed `edges` into a BGRA8888 buffer clipped to `clip_ints`.
#[allow(clippy::too_many_arguments)]
pub(super) fn rasterize_edges(
    pixels: &mut [u8],
    stride: usize,
    clip: (i32, i32, i32, i32),
    edges: &[[f32; 4]],
    bounds: Rect,
    rule: FillRule,
    paint: &Paint,
) {
    if edges.is_empty() || paint.is_transparent() {
        return;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &[x0, y0, x1, y1] in edges {
        min_x = min_x.min(x0).min(x1);
        min_y = min_y.min(y0).min(y1);
        max_x = max_x.max(x0).max(x1);
        max_y = max_y.max(y0).max(y1);
    }
    let x0 = (libm::floorf(min_x) as i32).max(clip.0);
    let y0 = (libm::floorf(min_y) as i32).max(clip.1);
    let x1 = (libm::ceilf(max_x) as i32).min(clip.2);
    let y1 = (libm::ceilf(max_y) as i32).min(clip.3);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let row_count = (y1 - y0) as usize;
    let mut row_edges: Vec<Vec<usize>> = alloc::vec![Vec::new(); row_count];
    for (idx, &[_, ey0, _, ey1]) in edges.iter().enumerate() {
        let top = (libm::floorf(ey0.min(ey1)) as i32).max(y0);
        let bot = (libm::ceilf(ey0.max(ey1)) as i32).min(y1);
        for ry in top..bot {
            row_edges[(ry - y0) as usize].push(idx);
        }
    }

    let solid = paint.solid().map(|c| c.as_bgra_bytes());
    let linear = match paint {
        Paint::Linear(g) => Some(g.shader(bounds)),
        _ => None,
    };
    let radial = match paint {
        Paint::Radial(g) => Some(g.shader(bounds)),
        _ => None,
    };

    for ry in y0..y1 {
        let active = &row_edges[(ry - y0) as usize];
        if active.is_empty() {
            continue;
        }
        let py = ry as f32;
        let row_off = ry as usize * stride;
        for rx in x0..x1 {
            let px = rx as f32;
            let mut winding = 0.0f32;
            for &ei in active {
                winding += segment_pixel_area(px, py, edges[ei]);
            }
            let cov = (winding_coverage(winding, rule) * 256.0 + 0.5) as u32;
            if cov == 0 {
                continue;
            }
            let color = if let Some(s) = solid {
                s
            } else if let Some(ref sh) = linear {
                sh(i64::from(rx), i64::from(ry)).as_bgra_bytes()
            } else if let Some(ref sh) = radial {
                sh(i64::from(rx), i64::from(ry)).as_bgra_bytes()
            } else {
                continue;
            };
            let a = ((u32::from(color[3]) * cov + 128) >> 8).min(255);
            if a == 0 {
                continue;
            }
            let dst = &mut pixels[row_off + rx as usize * 4..][..4];
            if a == 255 {
                dst.copy_from_slice(&[color[0], color[1], color[2], 255]);
            } else {
                let inv = 255 - a;
                for ch in 0..3 {
                    dst[ch] =
                        ((u32::from(color[ch]) * a + u32::from(dst[ch]) * inv + 127) / 255) as u8;
                }
                dst[3] = 255;
            }
        }
    }
}
