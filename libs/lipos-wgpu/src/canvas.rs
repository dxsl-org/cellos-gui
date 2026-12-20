// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`GpuCanvas`]: [`Canvas`] implementation recording GPU instances, copies,
//! snapshots, glyph atlases and cached bitmaps into a [`FrameStream`].

use lipos::layout::{Point, Rect};
use lipos::render::{
    contour_edges, corner_boxes, expand_stroke, flatten_path, pixel_shape, plan_offscreen_layer,
    shadow_params, sprite_src_rect, stroke_px, Bitmap, BoxShadow, Canvas, Color, FillRule,
    LayerStyle, Paint, Path, Radii, ScaledCanvas, Sprite, StrokeStyle, Vertex2D,
};
use lipos_raster::RoundRect;
use lipos_text::fonts::Fonts;
use lipos_text::placement::PlacedGlyph;
use lipos_text::run::TextRun;

use crate::atlas::GlyphKey;
use crate::batch::{BatchTextures, FrameStream};
use crate::clip::ClipStack;
use crate::instance::Instance;
use crate::paint::{EncodedPaint, PAINT_SOLID};
use crate::renderer::RenderState;
use crate::stack::ScratchTex;

/// Saved region bounds, scratch texture and unique texture bind key.
type SavedBox = ((i32, i32, i32, i32), ScratchTex, u64);

/// Saved corner snapshots for a pushed rounded clip.
struct SavedClip {
    shape: RoundRect,
    boxes: Vec<SavedBox>,
}

/// Saved snapshot for a pushed opacity group.
struct SavedOpacity {
    alpha: f32,
    snap: Option<SavedBox>,
}

/// Recording canvas for a single render target pass.
pub struct GpuCanvas<'a> {
    state: &'a mut RenderState,
    target_texture: &'a wgpu::Texture,
    target_view: &'a wgpu::TextureView,
    viewport_size: (u32, u32),
    width: u32,
    height: u32,
    damage_scissor: (i32, i32, i32, i32),
    clips: ClipStack,
    round_clips: Vec<Option<SavedClip>>,
    opacity_stack: Vec<SavedOpacity>,
    stream: &'a mut FrameStream,
    next_snap_key: u64,
    clear_on_first_submit: bool,
}

impl<'a> GpuCanvas<'a> {
    /// Start recording draws for a `width × height` surface clipped to
    /// `damage_scissor` (`x0, y0, x1, y1` inside the surface).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: &'a mut RenderState,
        target_texture: &'a wgpu::Texture,
        target_view: &'a wgpu::TextureView,
        viewport_size: (u32, u32),
        width: u32,
        height: u32,
        damage_scissor: (i32, i32, i32, i32),
        stream: &'a mut FrameStream,
    ) -> Self {
        Self {
            state,
            target_texture,
            target_view,
            viewport_size,
            width,
            height,
            damage_scissor,
            clips: ClipStack::new(width, height),
            round_clips: Vec::new(),
            opacity_stack: Vec::new(),
            stream,
            next_snap_key: 1,
            clear_on_first_submit: false,
        }
    }

    fn flush_stream(&mut self) {
        let clear = std::mem::take(&mut self.clear_on_first_submit);
        self.stream.submit_cleared(
            &self.state.gpu,
            &mut self.state.pipeline,
            self.target_view,
            self.viewport_size.0,
            self.viewport_size.1,
            clear,
        );
        self.state.pool.reclaim_after_submit();
        self.state.mask_atlas.clear_ephemeral();
        self.state.color_atlas.clear_ephemeral();
        self.state.bitmaps.after_submit();
    }

    fn ensure_data_tex(&mut self, needed_texels: usize) {
        if !self
            .state
            .pipeline
            .data_tex
            .can_fit(&self.state.gpu, needed_texels)
        {
            self.flush_stream();
        }
    }

    fn alloc_snap_key(&mut self) -> u64 {
        let k = self.next_snap_key;
        self.next_snap_key += 1;
        k
    }

    /// Intersection of the active clip and the frame damage scissor as a
    /// `(x, y, w, h)` GPU scissor rect.
    fn active_scissor(&self) -> (u32, u32, u32, u32) {
        let (cx0, cy0, cx1, cy1) = self.clips.current().ints;
        let (dx0, dy0, dx1, dy1) = self.damage_scissor;
        let x0 = cx0.max(dx0).clamp(0, self.width as i32);
        let y0 = cy0.max(dy0).clamp(0, self.height as i32);
        let x1 = cx1.min(dx1).clamp(x0, self.width as i32);
        let y1 = cy1.min(dy1).clamp(y0, self.height as i32);
        (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32)
    }

    fn active_ints(&self) -> (i32, i32, i32, i32) {
        let (sx, sy, sw, sh) = self.active_scissor();
        (sx as i32, sy as i32, (sx + sw) as i32, (sy + sh) as i32)
    }

    fn snapshot_box(&mut self, b: (i32, i32, i32, i32)) -> Option<SavedBox> {
        let x0 = b.0.clamp(0, self.width as i32);
        let y0 = b.1.clamp(0, self.height as i32);
        let x1 = b.2.clamp(x0, self.width as i32);
        let y1 = b.3.clamp(y0, self.height as i32);
        let (w, h) = ((x1 - x0) as u32, (y1 - y0) as u32);
        if w == 0 || h == 0 {
            return None;
        }
        let scratch = self.state.pool.acquire(&self.state.gpu, w, h);
        self.stream.push_copy(
            self.target_texture.clone(),
            (x0 as u32, y0 as u32),
            scratch.texture.clone(),
            (0, 0),
            (w, h),
        );
        let key = self.alloc_snap_key();
        Some(((x0, y0, x1, y1), scratch, key))
    }
}

impl Canvas for GpuCanvas<'_> {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        if color.a() == 0 {
            return;
        }
        let Some(shape) = pixel_shape(rect, Radii::ZERO) else {
            return;
        };
        let scissor = self.active_scissor();
        self.stream.push(
            scissor,
            BatchTextures::none(),
            Instance::rect(shape.x, shape.y, shape.w, shape.h, color),
        );
    }

    fn fill_round_rect(&mut self, rect: Rect, radii: Radii, paint: &Paint) {
        if paint.is_transparent() {
            return;
        }
        let Some(shape) = pixel_shape(rect, radii) else {
            return;
        };
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        self.ensure_data_tex(132);
        let encoded = self.state.pipeline.data_tex.encode_paint(paint, rect);
        self.stream.push(
            scissor,
            BatchTextures::none(),
            Instance::rrect(&shape, 0, encoded),
        );
    }

    fn stroke_round_rect(&mut self, rect: Rect, radii: Radii, width: f32, paint: &Paint) {
        if paint.is_transparent() {
            return;
        }
        let Some(shape) = pixel_shape(rect, radii) else {
            return;
        };
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let w = stroke_px(width);
        self.ensure_data_tex(132);
        let encoded = self.state.pipeline.data_tex.encode_paint(paint, rect);
        self.stream.push(
            scissor,
            BatchTextures::none(),
            Instance::rrect(&shape, w, encoded),
        );
    }

    fn draw_line(&mut self, a: Point, b: Point, color: Color) {
        if color.a() == 0 {
            return;
        }
        let [x0, y0, x1, y1] = [a.x, a.y, b.x, b.y].map(f64::from);
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            return;
        }
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let (cx0, cy0, cx1, cy1) = self.active_ints();
        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        let (mut u0, mut v0, mut u1, mut v1) = if steep {
            (y0, x0, y1, x1)
        } else {
            (x0, y0, x1, y1)
        };
        if u0 > u1 {
            (u0, v0, u1, v1) = (u1, v1, u0, v0);
        }
        let slope = if u1 == u0 { 0.0 } else { (v1 - v0) / (u1 - u0) };
        let (lo, hi) = if steep { (cy0, cy1) } else { (cx0, cx1) };
        let first = (u0 + 0.5).floor().max(f64::from(lo) - 1.0) as i64;
        let last = (u1 + 0.5).floor().min(f64::from(hi)) as i64;
        if first > last {
            return;
        }
        let v_at_first = v0 + slope * (first as f64 - u0);
        let v_at_last = v0 + slope * (last as f64 - u0);
        let v_min = v_at_first.min(v_at_last).floor() - 1.0;
        let v_max = v_at_first.max(v_at_last).floor() + 2.0;
        let quad = if steep {
            [
                v_min as f32,
                first as f32,
                (v_max + 1.0) as f32,
                (last + 1) as f32,
            ]
        } else {
            [
                first as f32,
                v_min as f32,
                (last + 1) as f32,
                (v_max + 1.0) as f32,
            ]
        };
        self.stream.push(
            scissor,
            BatchTextures::none(),
            Instance::wu_line(
                quad,
                color,
                first as i32,
                last as i32,
                v_at_first as f32,
                slope as f32,
                steep,
            ),
        );
    }

    fn stroke_line(&mut self, a: Point, b: Point, width: f32, color: Color) {
        if color.a() == 0
            || !a.x.is_finite()
            || !a.y.is_finite()
            || !b.x.is_finite()
            || !b.y.is_finite()
            || !width.is_finite()
            || width <= 0.0
        {
            return;
        }
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let reach = width * 0.5 + 1.0;
        let quad = [
            libm::floorf(a.x.min(b.x) - reach),
            libm::floorf(a.y.min(b.y) - reach),
            libm::floorf(a.x.max(b.x) + reach) + 1.0,
            libm::floorf(a.y.max(b.y) + reach) + 1.0,
        ];
        self.stream.push(
            scissor,
            BatchTextures::none(),
            Instance::wide_line(quad, [a.x, a.y], [b.x, b.y], width, color),
        );
    }

    fn draw_text_run(&mut self, origin: Point, run: &TextRun, color: Color, fonts: &Fonts) {
        if color.a() == 0 {
            return;
        }
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let (sx0, sy0, sx1, sy1) = self.active_ints();
        let (w_surf, h_surf) = self.viewport_size;
        let target_view = self.target_view;
        let state = &mut *self.state;
        let stream = &mut *self.stream;
        let clear_first = &mut self.clear_on_first_submit;

        fonts.place_run((origin.x, origin.y), run, |placed| {
            let (is_color, key, gx, gy, gw, gh, pixels) = match &placed {
                PlacedGlyph::Mask(m) => (
                    false,
                    GlyphKey {
                        font: m.font,
                        glyph: m.glyph,
                        px_bits: m.px_bits,
                    },
                    m.x,
                    m.y,
                    m.width,
                    m.height,
                    m.bitmap,
                ),
                PlacedGlyph::Color(c) => (
                    true,
                    GlyphKey {
                        font: c.font,
                        glyph: c.glyph,
                        px_bits: c.px_bits,
                    },
                    c.x,
                    c.y,
                    c.image.width,
                    c.image.height,
                    c.image.bgra.as_slice(),
                ),
            };
            if gw == 0 || gh == 0 {
                return;
            }
            let gx1 = gx.saturating_add(gw as i32);
            let gy1 = gy.saturating_add(gh as i32);
            if gx1 <= sx0 || gx >= sx1 || gy1 <= sy0 || gy >= sy1 {
                return;
            }
            let gpu = &state.gpu;
            let pipeline = &mut state.pipeline;
            let pool = &mut state.pool;
            let bitmaps = &mut state.bitmaps;
            let atlas = if is_color {
                &mut state.color_atlas
            } else {
                &mut state.mask_atlas
            };
            let Some(slot) = atlas.get_or_upload(gpu, key, gw, gh, pixels, || {
                let clear = std::mem::take(clear_first);
                stream.submit_cleared(gpu, pipeline, target_view, w_surf, h_surf, clear);
                pool.reclaim_after_submit();
                bitmaps.after_submit();
            }) else {
                return;
            };
            if is_color {
                stream.push(
                    scissor,
                    BatchTextures::color(slot.tex_key, slot.view),
                    Instance::color_glyph(gx, gy, gw, gh, slot.u, slot.v, color.a()),
                );
            } else {
                stream.push(
                    scissor,
                    BatchTextures::mask(slot.tex_key, slot.view),
                    Instance::glyph(gx, gy, gw, gh, slot.u, slot.v, color),
                );
            }
        });
    }

    fn draw_bitmap(&mut self, dest: Rect, bitmap: &Bitmap) {
        let Some(shape) = pixel_shape(dest, Radii::ZERO) else {
            return;
        };
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let Some(cached) = self.state.bitmaps.resolve_for_draw(
            &self.state.gpu,
            bitmap,
            u64::from(shape.w),
            u64::from(shape.h),
        ) else {
            return;
        };
        self.stream.push(
            scissor,
            BatchTextures::color(cached.tex_key, cached.view),
            Instance::bitmap(
                shape.x,
                shape.y,
                shape.w,
                shape.h,
                cached.width,
                cached.height,
            ),
        );
    }

    fn draw_shadow(&mut self, rect: Rect, radii: Radii, shadow: &BoxShadow) {
        let Some(shape) = pixel_shape(rect, radii) else {
            return;
        };
        let Some((offset_x, offset_y, spread)) = shadow_params(shadow) else {
            return;
        };
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        if spread == 0 {
            let moved = RoundRect::new(
                shape.x.saturating_add(offset_x),
                shape.y.saturating_add(offset_y),
                shape.w,
                shape.h,
                shape.radii,
            );
            let paint = EncodedPaint {
                color: Instance::rgba(shadow.color),
                mode: PAINT_SOLID,
                data_offset: 0,
                stop_count: 0,
            };
            self.stream.push(
                scissor,
                BatchTextures::none(),
                Instance::rrect(&moved, 0, paint),
            );
            return;
        }
        self.stream.push(
            scissor,
            BatchTextures::none(),
            Instance::shadow(&shape, offset_x, offset_y, spread, shadow.color),
        );
    }

    fn push_clip(&mut self, rect: Rect, radii: Radii) {
        if !self.clips.push(rect) {
            return;
        }
        let ints = self.active_ints();
        let saved = pixel_shape(rect, radii)
            .filter(|_| !radii.is_zero())
            .map(|shape| {
                let boxes = corner_boxes(&shape, ints)
                    .into_iter()
                    .filter_map(|b| self.snapshot_box(b))
                    .collect();
                SavedClip { shape, boxes }
            });
        self.round_clips.push(saved);
    }

    fn pop_clip(&mut self) {
        if !self.clips.pop() {
            return;
        }
        if let Some(Some(saved)) = self.round_clips.pop() {
            let scissor = self.active_scissor();
            for (box_rect, saved_tex, saved_key) in saved.boxes {
                let Some((_, now_tex, now_key)) = self.snapshot_box(box_rect) else {
                    self.state.pool.retire(saved_tex);
                    continue;
                };
                self.stream.push_replace(
                    scissor,
                    BatchTextures::both(
                        now_key,
                        now_tex.view.clone(),
                        saved_key,
                        saved_tex.view.clone(),
                    ),
                    Instance::restore_clip(&saved.shape, box_rect),
                );
                self.state.pool.retire(now_tex);
                self.state.pool.retire(saved_tex);
            }
        }
    }

    fn clip_rect(&self) -> Option<Rect> {
        Some(self.clips.current().rect)
    }

    fn push_opacity(&mut self, alpha: f32) {
        let alpha = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let snap = if alpha < 1.0 {
            let ints = self.active_ints();
            self.snapshot_box(ints)
        } else {
            None
        };
        self.opacity_stack.push(SavedOpacity { alpha, snap });
    }

    fn pop_opacity(&mut self) {
        if let Some(SavedOpacity {
            alpha,
            snap: Some((box_rect, saved_tex, saved_key)),
        }) = self.opacity_stack.pop()
        {
            let Some((_, now_tex, now_key)) = self.snapshot_box(box_rect) else {
                self.state.pool.retire(saved_tex);
                return;
            };
            let a256 = (alpha * 256.0) as i32;
            let inv_alpha = (256 - a256) as f32 / 256.0;
            let scissor = self.active_scissor();
            self.stream.push_replace(
                scissor,
                BatchTextures::both(
                    now_key,
                    now_tex.view.clone(),
                    saved_key,
                    saved_tex.view.clone(),
                ),
                Instance::restore_opacity(box_rect, inv_alpha),
            );
            self.state.pool.retire(now_tex);
            self.state.pool.retire(saved_tex);
        }
    }

    fn paint_layer(
        &mut self,
        bounds: Rect,
        style: &LayerStyle,
        paint: &mut dyn FnMut(&mut dyn Canvas),
    ) {
        let opacity = if style.opacity.is_finite() {
            style.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if opacity == 0.0 {
            return;
        }
        let t = style.transform;
        if let Some(scale) = t.uniform_scale() {
            if opacity < 1.0 {
                self.push_opacity(opacity);
            }
            if t.is_identity() {
                paint(self);
            } else {
                paint(&mut ScaledCanvas::with_offset(
                    self,
                    scale,
                    Point::new(t.0[4], t.0[5]),
                ));
            }
            if opacity < 1.0 {
                self.pop_opacity();
            }
            return;
        }

        let clip = self.clips.current();
        let active_ints = self.active_ints();
        let Some(plan) = plan_offscreen_layer(bounds, t, clip.rect, active_ints) else {
            return;
        };
        let max_dim = self.state.gpu.max_texture_dimension_2d();
        if plan.width > max_dim || plan.height > max_dim {
            return;
        }

        // Flush parent commands so `data_tex` and target texture are clean before
        // rendering the child offscreen pass.
        self.flush_stream();

        let offscreen = self
            .state
            .pool
            .acquire(&self.state.gpu, plan.width, plan.height);

        let mut child_stream = FrameStream::new();
        let child_needs_clear = {
            let mut child = GpuCanvas::new(
                self.state,
                &offscreen.texture,
                &offscreen.view,
                (offscreen.width, offscreen.height),
                plan.width,
                plan.height,
                (0, 0, plan.width as i32, plan.height as i32),
                &mut child_stream,
            );
            child.clear_on_first_submit = true;
            let origin = Point::new(-plan.bounds.x * plan.scale, -plan.bounds.y * plan.scale);
            paint(&mut ScaledCanvas::with_offset(
                &mut child, plan.scale, origin,
            ));
            child.clear_on_first_submit
        };
        child_stream.submit_cleared(
            &self.state.gpu,
            &mut self.state.pipeline,
            &offscreen.view,
            offscreen.width,
            offscreen.height,
            child_needs_clear,
        );
        self.state.pool.reclaim_after_submit();
        self.state.mask_atlas.clear_ephemeral();
        self.state.color_atlas.clear_ephemeral();
        self.state.bitmaps.after_submit();

        self.ensure_data_tex(2);
        let m = plan.to_layer.0;
        let data_offset = self.state.pipeline.data_tex.push(&[
            [m[0], m[1], m[2], m[3]],
            [m[4], m[5], plan.bounds.x, plan.bounds.y],
        ]);
        let key = self.alloc_snap_key();
        let scissor = self.active_scissor();
        self.stream.push(
            scissor,
            BatchTextures::color(key, offscreen.view.clone()),
            Instance::layer_composite(
                plan.clip_ints,
                plan.width,
                plan.height,
                plan.scale,
                opacity,
                data_offset,
            ),
        );
        self.state.pool.retire(offscreen);
    }

    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint) {
        if path.is_empty() || paint.is_transparent() {
            return;
        }
        let contours = flatten_path(path.cmds(), 0.25);
        let edges = contour_edges(&contours);
        let scissor = self.active_scissor();
        let active_ints = self.active_ints();
        let target_view = self.target_view;
        let (w_surf, h_surf) = self.viewport_size;
        let state = &mut *self.state;
        let clear_first = &mut self.clear_on_first_submit;
        crate::paths::emit_path_edges(
            &state.gpu,
            &edges,
            path.bounds(),
            rule,
            paint,
            active_ints,
            scissor,
            &mut state.pipeline,
            self.stream,
            |pipeline, stream| {
                let clear = std::mem::take(clear_first);
                stream.submit_cleared(&state.gpu, pipeline, target_view, w_surf, h_surf, clear);
                state.pool.reclaim_after_submit();
                state.mask_atlas.clear_ephemeral();
                state.color_atlas.clear_ephemeral();
                state.bitmaps.after_submit();
            },
        );
    }

    fn stroke_path(&mut self, path: &Path, stroke: &StrokeStyle, paint: &Paint) {
        if path.is_empty()
            || paint.is_transparent()
            || !stroke.width.is_finite()
            || stroke.width <= 0.0
        {
            return;
        }
        let contours = flatten_path(path.cmds(), 0.25);
        let expanded = expand_stroke(&contours, stroke);
        let edges = contour_edges(&expanded);
        let pad = stroke.width * 0.5;
        let b = path.bounds();
        let bounds = Rect::new(b.x - pad, b.y - pad, b.w + stroke.width, b.h + stroke.width);
        let scissor = self.active_scissor();
        let active_ints = self.active_ints();
        let target_view = self.target_view;
        let (w_surf, h_surf) = self.viewport_size;
        let state = &mut *self.state;
        let clear_first = &mut self.clear_on_first_submit;
        crate::paths::emit_path_edges(
            &state.gpu,
            &edges,
            bounds,
            FillRule::NonZero,
            paint,
            active_ints,
            scissor,
            &mut state.pipeline,
            self.stream,
            |pipeline, stream| {
                let clear = std::mem::take(clear_first);
                stream.submit_cleared(&state.gpu, pipeline, target_view, w_surf, h_surf, clear);
                state.pool.reclaim_after_submit();
                state.mask_atlas.clear_ephemeral();
                state.color_atlas.clear_ephemeral();
                state.bitmaps.after_submit();
            },
        );
    }

    fn draw_sprites(&mut self, bitmap: &Bitmap, sprites: &[Sprite]) {
        if sprites.is_empty() {
            return;
        }
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let Some(cached) = self.state.bitmaps.resolve_exact(&self.state.gpu, bitmap) else {
            return;
        };
        let sx_scale = cached.width as f32 / bitmap.width().max(1) as f32;
        let sy_scale = cached.height as f32 / bitmap.height().max(1) as f32;
        let textures = BatchTextures::color(cached.tex_key, cached.view);
        for sp in sprites {
            if sp.tint.a() == 0
                || !sp.dst.x.is_finite()
                || !sp.dst.y.is_finite()
                || !sp.dst.w.is_finite()
                || !sp.dst.h.is_finite()
                || sp.dst.w <= 0.0
                || sp.dst.h <= 0.0
                || sp.transform.invert().is_none()
            {
                continue;
            }
            let Some((sx, sy, sw, sh)) = sprite_src_rect(sp, bitmap.width(), bitmap.height())
            else {
                continue;
            };
            let src = (sx * sx_scale, sy * sy_scale, sw * sx_scale, sh * sy_scale);
            self.stream.push(
                scissor,
                textures.clone(),
                Instance::sprite(
                    [sp.dst.x, sp.dst.y, sp.dst.w, sp.dst.h],
                    sp.transform.0,
                    src,
                    cached.width,
                    cached.height,
                    sp.tint,
                ),
            );
        }
    }

    fn draw_mesh(&mut self, vertices: &[Vertex2D], indices: &[u32], texture: Option<&Bitmap>) {
        if vertices.is_empty() || indices.len() < 3 {
            return;
        }
        let scissor = self.active_scissor();
        if scissor.2 == 0 || scissor.3 == 0 {
            return;
        }
        let (textures, tex_info) =
            match texture.and_then(|bmp| self.state.bitmaps.resolve_exact(&self.state.gpu, bmp)) {
                Some(cached) => (
                    BatchTextures::color(cached.tex_key, cached.view),
                    [1, cached.width, cached.height, 0],
                ),
                None => (BatchTextures::none(), [0, 0, 0, 0]),
            };
        self.stream
            .push_mesh(scissor, textures, tex_info, vertices, indices);
    }

    fn scroll_rect(&mut self, rect: Rect, dy: f32) -> bool {
        let whole = |v: f32| v.is_finite() && v == libm::roundf(v);
        if ![rect.x, rect.y, rect.w, rect.h, dy].into_iter().all(whole)
            || rect.x < 0.0
            || rect.y < 0.0
        {
            return false;
        }
        let (x, y) = (rect.x as u32, rect.y as u32);
        let w = (rect.w as u32).min(self.width.saturating_sub(x));
        let h = (rect.h as u32).min(self.height.saturating_sub(y));
        let shift = dy.abs() as u32;
        if w != rect.w as u32 || h != rect.h as u32 || shift == 0 || shift >= h {
            return false;
        }
        let copy_h = h - shift;
        let (src_y, dst_y) = if dy > 0.0 {
            (y, y + shift)
        } else {
            (y + shift, y)
        };
        let scratch = self.state.pool.acquire(&self.state.gpu, w, copy_h);
        self.stream.push_copy(
            self.target_texture.clone(),
            (x, src_y),
            scratch.texture.clone(),
            (0, 0),
            (w, copy_h),
        );
        self.stream.push_copy(
            scratch.texture.clone(),
            (0, 0),
            self.target_texture.clone(),
            (x, dst_y),
            (w, copy_h),
        );
        self.state.pool.retire(scratch);
        true
    }
}
