// SPDX-License-Identifier: MIT OR Apache-2.0
//! Decoration — background, rounded corners, border, drop shadow, opacity
//! and clipping around any widget. In `.lipos` these are properties of every
//! element.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::{IntoNode, MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

#[path = "decoration_shadow.rs"]
mod shadow;
use shadow::ShadowLook;

/// How a decorated box looks. When `themed` (a [`Card`](super::Card)) the
/// radius and outline width come from the theme's
/// [`Shape`](crate::theme::Shape) and `None` colors from its palette;
/// otherwise `None` colors draw nothing.
pub(crate) struct Look {
    pub background: Option<Value<Paint>>,
    pub radius: Value<f32>,
    pub border_width: Value<f32>,
    pub border_color: Option<Value<Color>>,
    pub opacity: Value<f32>,
    pub clip: Value<bool>,
    pub themed: bool,
    pub enabled: Value<bool>,
    pub focusable: Value<bool>,
    pub shadow: ShadowLook,
}

impl Look {
    pub(crate) fn plain() -> Self {
        Self {
            background: None,
            radius: Value::constant(0.0),
            border_width: Value::constant(0.0),
            border_color: None,
            opacity: Value::constant(1.0),
            clip: Value::constant(false),
            themed: false,
            enabled: Value::constant(true),
            focusable: Value::constant(true),
            shadow: ShadowLook::none(),
        }
    }

    /// Paint the box at `b` around `content`: shadow, background, content
    /// (clipped to the rounded box when `clip`), border, all in one opacity
    /// group.
    pub(crate) fn paint(
        &self,
        b: Rect,
        cx: &mut RenderCtx<'_>,
        content: impl FnOnce(&mut RenderCtx<'_>),
    ) {
        // A disabled box is drawn at half its opacity.
        let dim = if *self.enabled.get() { 1.0 } else { 0.5 };
        let alpha = *self.opacity.get() * dim;
        if alpha <= 0.0 {
            return;
        }
        let group = alpha < 1.0;
        if group {
            cx.canvas.push_opacity(alpha);
        }
        let shape = cx.theme.shape();
        let radii = if self.themed {
            shape.panel()
        } else {
            Radii::all(*self.radius.get())
        };
        self.shadow.paint(b, radii, cx);
        let background = match &self.background {
            Some(paint) => Some(paint.get().clone()),
            None if self.themed => Some(Paint::Solid(cx.theme.surface())),
            None => None,
        };
        if let Some(paint) = background.filter(|p| !p.is_transparent()) {
            cx.canvas.fill_round_rect(b, radii, &paint);
        }
        if *self.clip.get() {
            cx.canvas.push_clip(b, radii);
            content(cx);
            cx.canvas.pop_clip();
        } else {
            content(cx);
        }
        let width = if self.themed {
            shape.border_width
        } else {
            *self.border_width.get()
        };
        let color = match &self.border_color {
            Some(c) => Some(*c.get()),
            None if self.themed => Some(cx.theme.border()),
            None => None,
        };
        if let Some(color) = color.filter(|c| width > 0.0 && c.a() > 0) {
            cx.canvas
                .stroke_round_rect(b, radii, width, &Paint::Solid(color));
        }
        if group {
            cx.canvas.pop_opacity();
        }
    }

    /// Repaint `bounds` (and what its shadow covers) when any part of the look
    /// changes.
    pub(crate) fn watch(&self, bounds: Rect, region: &DirtyRegion) -> Vec<SubscriptionHandle> {
        let area = self.shadow.area(bounds);
        let mark = || {
            let region = region.clone();
            move || region.borrow_mut().mark(area)
        };
        let mut handles = alloc::vec![
            self.radius.subscribe(mark()),
            self.border_width.subscribe(mark()),
            self.opacity.subscribe(mark()),
            self.clip.subscribe(mark()),
        ];
        if let Some(b) = &self.background {
            handles.push(b.subscribe(mark()));
        }
        if let Some(c) = &self.border_color {
            handles.push(c.subscribe(mark()));
        }
        handles.extend(self.shadow.watch(area, region));
        // Enabling and focusability change what takes focus: a layout rebuilds it.
        for flag in [&self.enabled, &self.focusable] {
            let region = region.clone();
            handles.push(flag.subscribe(move || region.borrow_mut().request_layout()));
        }
        handles
    }
}

/// Draws a box behind, around and over `child`, which keeps its own layout:
/// a background (a color or a gradient), rounded corners, a border along the
/// inside edge, an opacity for the whole group, and clipping of the child to
/// the rounded box.
///
/// ```
/// use lipos::prelude::*;
///
/// let badge = Decoration::new(Text::new("New"))
///     .background(Paint::linear(90.0, [Color::rgb(255, 80, 0), Color::rgb(255, 0, 120)]))
///     .border_radius(6.0)
///     .opacity(0.9);
/// # let _ = badge;
/// ```
pub struct Decoration {
    child: Box<dyn Node>,
    look: Look,
    /// Space between the box's edge and the child, on every side.
    padding: f32,
    bounds_cache: Cell<Rect>,
}

impl Decoration {
    /// `child` with nothing drawn around it yet.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            look: Look::plain(),
            padding: 0.0,
            bounds_cache: Cell::new(Rect::ZERO),
        }
    }

    /// Space between the box's edge and the child on every side, in pixels;
    /// the box grows by it.
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding.max(0.0);
        self
    }

    /// Fill behind the child: a [`Color`] or a [`Paint`] (gradient).
    pub fn background(mut self, paint: impl Into<Value<Paint>>) -> Self {
        self.look.background = Some(paint.into());
        self
    }

    /// Radius of every corner, in pixels.
    pub fn border_radius(mut self, radius: impl Into<Value<f32>>) -> Self {
        self.look.radius = radius.into();
        self
    }

    /// Border width in pixels (drawn inside the box); 0 draws none.
    pub fn border_width(mut self, width: impl Into<Value<f32>>) -> Self {
        self.look.border_width = width.into();
        self
    }

    /// Border color.
    pub fn border_color(mut self, color: impl Into<Value<Color>>) -> Self {
        self.look.border_color = Some(color.into());
        self
    }

    /// Opacity of the box and the child together, 0 (invisible) to 1.
    pub fn opacity(mut self, opacity: impl Into<Value<f32>>) -> Self {
        self.look.opacity = opacity.into();
        self
    }

    /// Clip the child to the rounded box.
    pub fn clip(mut self, clip: impl Into<Value<bool>>) -> Self {
        self.look.clip = clip.into();
        self
    }

    /// Color of a drop shadow under the box (its alpha is the shadow's
    /// opacity at the edge); without it there is no shadow.
    pub fn drop_shadow_color(mut self, color: impl Into<Value<Color>>) -> Self {
        self.look.shadow.color = Some(color.into());
        self
    }

    /// How far the drop shadow fades out, in pixels (0: a hard edge; at most
    /// [`BoxShadow::MAX_BLUR`](crate::render::BoxShadow::MAX_BLUR)).
    pub fn drop_shadow_blur(mut self, blur: impl Into<Value<f32>>) -> Self {
        self.look.shadow.blur = blur.into();
        self
    }

    /// Horizontal shift of the drop shadow, in pixels (positive: right).
    pub fn drop_shadow_offset_x(mut self, x: impl Into<Value<f32>>) -> Self {
        self.look.shadow.offset_x = x.into();
        self
    }

    /// Vertical shift of the drop shadow, in pixels (positive: down).
    pub fn drop_shadow_offset_y(mut self, y: impl Into<Value<f32>>) -> Self {
        self.look.shadow.offset_y = y.into();
        self
    }

    /// `false`: the child is drawn greyed (half opacity), gets no input and
    /// cannot take the focus.
    pub fn enabled(mut self, enabled: impl Into<Value<bool>>) -> Self {
        self.look.enabled = enabled.into();
        self
    }

    /// `false`: nothing inside can take the keyboard focus.
    pub fn focusable(mut self, focusable: impl Into<Value<bool>>) -> Self {
        self.look.focusable = focusable.into();
        self
    }

    /// The decorated widget with the hint `text` under the pointer when the
    /// mouse rests on it (a [`Tooltip`](super::Tooltip)); call it last.
    pub fn tooltip(self, text: impl Into<Value<alloc::string::String>>) -> super::Tooltip {
        super::Tooltip::new(self, text)
    }
}

impl Decoration {
    /// The child sized (and with `place`, laid out) inside the padding.
    fn arrange(
        &mut self,
        c: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
        place: bool,
    ) -> Size {
        let p = self.padding;
        if p == 0.0 {
            return self.child.measure_or_layout(place, c, cx);
        }
        let inner = Constraints {
            origin: crate::layout::Point::new(c.origin.x + p, c.origin.y + p),
            min: Size::new((c.min.w - 2.0 * p).max(0.0), (c.min.h - 2.0 * p).max(0.0)),
            max: Size::new((c.max.w - 2.0 * p).max(0.0), (c.max.h - 2.0 * p).max(0.0)),
        };
        let s = self.child.measure_or_layout(place, inner, cx);
        c.constrain(Size::new(s.w + 2.0 * p, s.h + 2.0 * p))
    }
}

impl Node for Decoration {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.arrange(constraints, cx, true);
        self.bounds_cache
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.arrange(constraints, cx, false)
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds_cache
            .set(self.bounds_cache.get().offset(d.x, d.y));
        crate::node::translate_children(self, d)
    }

    fn paint_overflow(&self) -> f32 {
        self.look.shadow.overflow()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let child = &self.child;
        self.look
            .paint(self.bounds_cache.get(), cx, |cx| child.paint(cx));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        *self.look.enabled.get() && self.child.event(event, cx)
    }

    fn children_focusable(&self) -> bool {
        *self.look.enabled.get() && *self.look.focusable.get()
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.look.watch(self.bounds_cache.get(), &region)
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}

#[cfg(test)]
#[path = "decoration_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "decoration_shadow_tests.rs"]
mod shadow_tests;
