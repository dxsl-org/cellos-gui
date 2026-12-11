// SPDX-License-Identifier: MIT OR Apache-2.0
//! Svg — an SVG icon drawn at its box's size (feature `svg`).

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

use crate::canvas::{Bitmap, Color};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::svg::{self, SvgDoc};
use crate::value::Value;

/// The pixels last drawn: their size, tint and bitmap.
type Drawn = (u32, u32, Option<[u8; 3]>, Bitmap);

/// An SVG drawn to fit its box (aspect kept, centred), sharp at any size.
/// The subset suits icons: paths and basic shapes with solid fills and
/// strokes, opacities and transforms; text, images, gradients, filters,
/// masks and CSS rules are left out ([`skipped`](Self::skipped) names
/// them). [`colorize`](Self::colorize) paints every shape one colour,
/// keeping its transparency, for monochrome icons. Without `width` and
/// `height` it takes the SVG's own size.
///
/// ```
/// use lipos::prelude::*;
///
/// let tick = Svg::new(r#"<svg viewBox="0 0 24 24"><path d="M4 12l5 5L20 6"
///     fill="none" stroke="currentColor" stroke-width="2"/></svg>"#)
///     .colorize(Color::rgb(0, 128, 0))
///     .width(24.0)
///     .height(24.0);
/// # let _ = tick;
/// ```
pub struct Svg {
    doc: Rc<SvgDoc>,
    tint: Option<Value<Color>>,
    width: Option<f32>,
    height: Option<f32>,
    bounds: Rect,
    drawn: RefCell<Option<Drawn>>,
}

impl Svg {
    /// The SVG in `data` (text or UTF-8 bytes); what cannot be read is
    /// left out, so broken data draws nothing rather than failing.
    pub fn new(data: impl AsRef<[u8]>) -> Self {
        let text = core::str::from_utf8(data.as_ref()).unwrap_or("");
        Self {
            doc: Rc::new(svg::parse(text)),
            tint: None,
            width: None,
            height: None,
            bounds: Rect::ZERO,
            drawn: RefCell::new(None),
        }
    }

    /// Paint every shape `color` (its alpha is ignored; shapes keep theirs).
    pub fn colorize(mut self, color: impl Into<Value<Color>>) -> Self {
        self.tint = Some(color.into());
        self
    }

    /// Width in pixels.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Height in pixels.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// What the SVG has that is not drawn (element names, and "transform"
    /// or "gradient or pattern paint"), each once.
    pub fn skipped(&self) -> &[String] {
        &self.doc.skipped
    }

    fn natural(&self) -> Size {
        let (w, h) = self.doc.size;
        match (self.width, self.height) {
            (Some(x), Some(y)) => Size::new(x, y),
            (Some(x), None) if w > 0.0 => Size::new(x, x * h / w),
            (None, Some(y)) if h > 0.0 => Size::new(y * w / h, y),
            _ => Size::new(w, h),
        }
    }
}

impl Node for Svg {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = constraints.constrain(self.natural());
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds;
        let (w, h) = (libm::roundf(b.w) as u32, libm::roundf(b.h) as u32);
        if w == 0 || h == 0 {
            return;
        }
        let tint = self.tint.as_ref().map(|t| {
            let c = *t.get();
            [c.r(), c.g(), c.b()]
        });
        let mut drawn = self.drawn.borrow_mut();
        let fresh = matches!(&*drawn, Some((dw, dh, dt, _)) if (*dw, *dh, *dt) == (w, h, tint));
        if !fresh {
            let pixels = svg::render(&self.doc, w, h, tint);
            *drawn = Bitmap::from_bgra(w, h, pixels).map(|bm| (w, h, tint, bm));
        }
        if let Some((_, _, _, bitmap)) = &*drawn {
            cx.canvas
                .draw_bitmap(Rect::new(b.x, b.y, w as f32, h as f32), bitmap);
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds;
        self.tint
            .iter()
            .map(|t| {
                let region = region.clone();
                t.subscribe(move || region.borrow_mut().mark(b))
            })
            .collect()
    }
}
