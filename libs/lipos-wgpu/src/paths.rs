// SPDX-License-Identifier: MIT OR Apache-2.0
//! Y-banded analytic vector path preparation for the GPU `KIND_PATH_BAND`
//! ubershader path.

use lipos::layout::Rect;
use lipos::render::{FillRule, Paint};

use crate::batch::{BatchTextures, FrameStream, PipelineState};
use crate::device::Gpu;
use crate::instance::Instance;
use crate::paint::DataTex;

/// Height in pixels of each horizontal edge-bucket band.
const BAND_HEIGHT: i32 = 16;
/// Maximum `data_tex` texels needed to encode one gradient paint (2 header + 64×2 stops).
const MAX_PAINT_TEXELS: usize = 130;

/// Bucket directed non-horizontal `edges` into 16 px Y-bands, upload their
/// segment coordinates to `data_tex` (flushing mid-frame if `data_tex` nears
/// the device texture limit), and emit one `KIND_PATH_BAND` quad per non-empty
/// band.
#[allow(clippy::too_many_arguments)]
pub fn emit_path_edges(
    gpu: &Gpu,
    edges: &[[f32; 4]],
    bounds: Rect,
    rule: FillRule,
    paint: &Paint,
    active_ints: (i32, i32, i32, i32),
    scissor: (u32, u32, u32, u32),
    pipeline: &mut PipelineState,
    stream: &mut FrameStream,
    mut flush: impl FnMut(&mut PipelineState, &mut FrameStream),
) {
    if edges.is_empty() || paint.is_transparent() || scissor.2 == 0 || scissor.3 == 0 {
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
    let x0 = (libm::floorf(min_x) as i32).max(active_ints.0);
    let y0 = (libm::floorf(min_y) as i32).max(active_ints.1);
    let x1 = (libm::ceilf(max_x) as i32).min(active_ints.2);
    let y1 = (libm::ceilf(max_y) as i32).min(active_ints.3);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let band_count = ((y1 - y0) + BAND_HEIGHT - 1) / BAND_HEIGHT;
    let mut bands: Vec<Vec<[f32; 4]>> = vec![Vec::new(); band_count as usize];

    for &edge in edges {
        let ey_min = edge[1].min(edge[3]);
        let ey_max = edge[1].max(edge[3]);
        let top = (libm::floorf(ey_min) as i32).max(y0);
        let bot = (libm::ceilf(ey_max) as i32).min(y1);
        if top >= bot {
            continue;
        }
        let b0 = ((top - y0) / BAND_HEIGHT).clamp(0, band_count - 1);
        let b1 = (((bot - 1) - y0) / BAND_HEIGHT).clamp(0, band_count - 1);
        for b in b0..=b1 {
            bands[b as usize].push(edge);
        }
    }

    let max_texels = DataTex::max_texels(gpu);
    if !pipeline.data_tex.can_fit(gpu, MAX_PAINT_TEXELS) {
        flush(pipeline, stream);
    }
    let mut encoded = pipeline.data_tex.encode_paint(paint, bounds);
    let even_odd = matches!(rule, FillRule::EvenOdd);

    for (bi, segs) in bands.into_iter().enumerate() {
        if segs.is_empty() {
            continue;
        }
        if segs.len().saturating_add(MAX_PAINT_TEXELS) > max_texels {
            continue;
        }
        if !pipeline.data_tex.can_fit(gpu, segs.len()) {
            flush(pipeline, stream);
            encoded = pipeline.data_tex.encode_paint(paint, bounds);
        }
        let by0 = y0 + (bi as i32) * BAND_HEIGHT;
        let by1 = (by0 + BAND_HEIGHT).min(y1);
        let seg_offset = pipeline.data_tex.push(&segs);
        let seg_count = segs.len() as u32;
        stream.push(
            scissor,
            BatchTextures::none(),
            Instance::path_band(
                [x0 as f32, by0 as f32, x1 as f32, by1 as f32],
                encoded,
                seg_offset,
                seg_count,
                even_odd,
            ),
        );
    }
}
