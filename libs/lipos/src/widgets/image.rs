// SPDX-License-Identifier: MIT OR Apache-2.0
//! Image — shows a [`Bitmap`], at its own size or scaled to a set one.

extern crate alloc;
use alloc::vec::Vec;
use core::cell::Cell;

use crate::canvas::{Bitmap, Radii, Texture};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Shows a bitmap that may change (`None` shows nothing), or a [`Texture`]
/// updated in place (only the image's rectangle repaints). Without a set
/// `width`/`height` the widget takes the bitmap's size, and a bitmap of a
/// new size lays the window out again; with them, the bitmap is filtered
/// to the size the [`fit`](Self::fit) gives it.
///
/// ```
/// use lipos::prelude::*;
///
/// let dot = Bitmap::from_bgra(1, 1, vec![0, 0, 255, 255]).unwrap();
/// let image = Image::new(dot).width(16.0).height(16.0);
/// # let _ = image;
/// ```
pub struct Image {
    source: Source,
    fit: Fit,
    width: Option<f32>,
    height: Option<f32>,
    bounds_cache: Cell<Rect>,
}

/// What an [`Image`] shows.
enum Source {
    Bitmap(Value<Option<Bitmap>>),
    Texture(Texture),
}

/// How an [`Image`] fits its bitmap into its rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// Stretched to the rectangle (the default).
    #[default]
    Fill,
    /// As large as fits whole, centred, keeping its proportions.
    Contain,
    /// Covering the rectangle, centred, keeping its proportions; the
    /// overhang is clipped.
    Cover,
    /// At its own size, centred; clipped if larger.
    None,
}

impl Fit {
    /// Where an `image`-sized (width, height) bitmap goes in `bounds`.
    pub(crate) fn place(self, bounds: Rect, image: (f32, f32)) -> Rect {
        let (iw, ih) = image;
        if self == Fit::Fill || iw <= 0.0 || ih <= 0.0 {
            return bounds;
        }
        let scale = match self {
            Fit::Contain => (bounds.w / iw).min(bounds.h / ih),
            Fit::Cover => (bounds.w / iw).max(bounds.h / ih),
            _ => 1.0,
        };
        let (w, h) = (iw * scale, ih * scale);
        Rect::new(
            bounds.x + (bounds.w - w) / 2.0,
            bounds.y + (bounds.h - h) / 2.0,
            w,
            h,
        )
    }
}

impl Image {
    /// Show `source`: a `Bitmap`, or a `Signal<Option<Bitmap>>` to change it.
    pub fn new(source: impl Into<Value<Option<Bitmap>>>) -> Self {
        Self::with_source(Source::Bitmap(source.into()))
    }

    /// Show `texture`; each update repaints the image's rectangle only (a
    /// new size lays out again, unless `width` and `height` are set).
    pub fn texture(texture: Texture) -> Self {
        Self::with_source(Source::Texture(texture))
    }

    fn with_source(source: Source) -> Self {
        Self {
            source,
            fit: Fit::Fill,
            width: None,
            height: None,
            bounds_cache: Cell::new(Rect::ZERO),
        }
    }

    /// How the bitmap fits the image's rectangle; [`Fit::Fill`] by default.
    pub fn fit(mut self, fit: Fit) -> Self {
        self.fit = fit;
        self
    }

    /// The shown bitmap's size, if any.
    fn image_size(&self) -> Option<(u32, u32)> {
        match &self.source {
            Source::Bitmap(b) => b.get().as_ref().map(|b| (b.width(), b.height())),
            Source::Texture(t) => Some(t.size()),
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
            .image_size()
            .map_or((0.0, 0.0), |(w, h)| (w as f32, h as f32));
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
        let bounds = self.bounds_cache.get();
        let mut draw = |bitmap: &Bitmap| {
            let dest = self
                .fit
                .place(bounds, (bitmap.width() as f32, bitmap.height() as f32));
            let overhangs = dest.w > bounds.w || dest.h > bounds.h;
            if overhangs {
                cx.canvas.push_clip(bounds, Radii::ZERO);
            }
            cx.canvas.draw_bitmap(dest, bitmap);
            if overhangs {
                cx.canvas.pop_clip();
            }
        };
        match &self.source {
            Source::Bitmap(b) => {
                if let Some(bitmap) = &*b.get() {
                    draw(bitmap);
                }
            }
            Source::Texture(t) => t.with(draw),
        }
    }

    // Images are non-interactive by default.
    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds_cache.get();
        let sized = self.width.is_some() && self.height.is_some();
        let shown = Cell::new(self.image_size());
        // Same size (or a set one): repaint the rectangle; else lay out.
        let changed = move |now: Option<(u32, u32)>| {
            let mut region = region.borrow_mut();
            if sized || shown.replace(now) == now {
                region.mark(bounds);
            } else {
                region.request_layout();
            }
        };
        let h = match &self.source {
            // Weak: the subscription lives in the source's own signal.
            Source::Bitmap(source) => {
                let value = source.downgrade();
                source.subscribe(move || {
                    if let Some(value) = value.upgrade() {
                        changed(value.get().as_ref().map(|b| (b.width(), b.height())));
                    }
                })
            }
            Source::Texture(t) => {
                let texture = t.downgrade();
                t.version_signal().subscribe(move || {
                    if let Some(size) = texture.size() {
                        changed(Some(size));
                    }
                })
            }
        };
        alloc::vec![h]
    }
}
