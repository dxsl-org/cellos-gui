// SPDX-License-Identifier: MIT OR Apache-2.0
//! Image — shows a [`Bitmap`], at its own size or scaled to a set one.

extern crate alloc;
use alloc::vec::Vec;
use core::cell::Cell;

use crate::canvas::Bitmap;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Shows a bitmap that may change (`None` shows nothing). Without a set
/// `width`/`height` the widget takes the bitmap's size, and a bitmap of a
/// new size lays the window out again; with them, the bitmap is scaled
/// (nearest neighbour).
///
/// ```
/// use lipos::prelude::*;
///
/// let dot = Bitmap::from_bgra(1, 1, vec![0, 0, 255, 255]).unwrap();
/// let image = Image::new(dot).width(16.0).height(16.0);
/// # let _ = image;
/// ```
pub struct Image {
    pub(crate) source: Value<Option<Bitmap>>,
    width: Option<f32>,
    height: Option<f32>,
    bounds_cache: Cell<Rect>,
}

impl Image {
    /// Show `source`: a `Bitmap`, or a `Signal<Option<Bitmap>>` to change it.
    pub fn new(source: impl Into<Value<Option<Bitmap>>>) -> Self {
        Self {
            source: source.into(),
            width: None,
            height: None,
            bounds_cache: Cell::new(Rect::ZERO),
        }
    }

    /// Width in pixels; the bitmap is scaled to it.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Height in pixels; the bitmap is scaled to it.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    fn size(&self, constraints: Constraints) -> Size {
        let own = self
            .source
            .get()
            .as_ref()
            .map_or((0.0, 0.0), |b| (b.width() as f32, b.height() as f32));
        constraints.constrain(Size::new(
            self.width.unwrap_or(own.0),
            self.height.unwrap_or(own.1),
        ))
    }
}

impl Node for Image {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.size(constraints);
        self.bounds_cache
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.size(constraints)
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds_cache
            .set(self.bounds_cache.get().offset(d.x, d.y));
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        if let Some(bitmap) = &*self.source.get() {
            cx.canvas.draw_bitmap(self.bounds_cache.get(), bitmap);
        }
    }

    // Images are non-interactive by default.
    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds_cache.get();
        let sized = self.width.is_some() && self.height.is_some();
        let source = self.source.clone();
        let shown = Cell::new(source.get().as_ref().map(|b| (b.width(), b.height())));
        let h = self.source.subscribe(move || {
            let now = source.get().as_ref().map(|b| (b.width(), b.height()));
            let mut region = region.borrow_mut();
            if sized || shown.replace(now) == now {
                region.mark(bounds);
            } else {
                region.request_layout();
            }
        });
        alloc::vec![h]
    }
}
