// SPDX-License-Identifier: MIT OR Apache-2.0
//! Card — a padded panel: [`Decoration`](super::Decoration) with the theme's
//! surface, border and [`Shape`](crate::theme::Shape).

extern crate alloc;
use super::decoration::Look;
use crate::canvas::{Color, Paint};
use crate::value::Value;
use alloc::boxed::Box;
use core::cell::Cell;

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;

/// Container that draws a tinted panel behind its child widget.
///
/// `padding` shrinks the child's allocated area on all sides.
/// The child's bounds are set relative to the card's padded interior.
pub struct Card {
    child: Box<dyn Node>,
    padding: f32,
    /// Panel look; unset colors come from the theme.
    look: Look,
    bounds_cache: Cell<Rect>,
}

impl Card {
    /// Wrap `child` with default padding (8 px) and the theme's panel colours.
    pub fn new(child: impl crate::node::IntoNode) -> Self {
        Self {
            child: child.into_node(),
            padding: 8.0,
            look: Look {
                themed: true,
                ..Look::plain()
            },
            bounds_cache: Cell::new(Rect::ZERO),
        }
    }

    /// Uniform padding on all sides.
    pub fn padding(mut self, p: f32) -> Self {
        self.padding = p;
        self
    }

    /// Background fill color.
    pub fn background(mut self, paint: impl Into<Value<Paint>>) -> Self {
        self.look.background = Some(paint.into());
        self
    }

    /// Border color.
    pub fn border(mut self, color: impl Into<Value<Color>>) -> Self {
        self.look.border_color = Some(color.into());
        self
    }
}

impl Card {
    /// Size the content; with `place`, also lay the children out and cache bounds.
    fn arrange(
        &mut self,
        constraints: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
        place: bool,
    ) -> Size {
        let pad = self.padding;

        // Give child the interior area — origin shifted in by padding.
        let inner = Constraints {
            origin: Point::new(constraints.origin.x + pad, constraints.origin.y + pad),
            min: Size { w: 0.0, h: 0.0 },
            max: Size {
                w: (constraints.max.w - pad * 2.0).max(0.0),
                h: (constraints.max.h - pad * 2.0).max(0.0),
            },
        };
        let inner_size = self.child.measure_or_layout(place, inner, cx);

        let size = constraints.constrain(Size {
            w: inner_size.w + pad * 2.0,
            h: inner_size.h + pad * 2.0,
        });
        if place {
            self.bounds_cache
                .set(Rect::from_origin_size(constraints.origin, size));
        }

        size
    }
}

impl Node for Card {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.arrange(constraints, cx, true)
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

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let child = &self.child;
        self.look
            .paint(self.bounds_cache.get(), cx, |cx| child.paint(cx));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn collect_dirty_handles(
        &mut self,
        region: crate::dirty::DirtyRegion,
    ) -> alloc::vec::Vec<crate::signal::SubscriptionHandle> {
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
mod tests {
    extern crate alloc;

    use super::Card;

    use crate::canvas::Color;
    use crate::node::Node;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::space::Space;
    use crate::widgets::style::test_support::{fills, paint_node, strokes};

    #[test]
    fn panel_uses_theme_surface_and_border_unless_overridden() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut card = Card::new(Space::new(20.0, 20.0));
            let buf = paint_node(&mut card, theme);
            assert_eq!(fills(&buf), [(card.bounds(), theme.surface())]);
            assert_eq!(strokes(&buf), [theme.border()]);

            let (bg, border) = (Color::rgb(1, 2, 3), Color::rgb(4, 5, 6));
            let mut card = Card::new(Space::new(20.0, 20.0))
                .background(bg)
                .border(border);
            let buf = paint_node(&mut card, theme);
            assert_eq!(fills(&buf)[0].1, bg);
            assert_eq!(strokes(&buf), [border]);
        }
    }
}
