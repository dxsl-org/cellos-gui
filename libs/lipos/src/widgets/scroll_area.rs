// SPDX-License-Identifier: MIT OR Apache-2.0
//! ScrollArea — vertically scrollable container wrapping any `Node` child.
//!
//! # Scrolling
//!
//! Bounds are screen-space, so the child is laid out at `origin.y - scroll_y`
//! and the viewport clip hides the rest. A wheel notch lays out only this
//! subtree again (`EventCx::relayout_in_place`), never the whole tree, and
//! repaints only the viewport. `scroll_y` is clamped on every layout, so
//! content that shrinks never leaves the viewport blank.
//!
//! The content gets the viewport width minus the scrollbar and an unbounded
//! height. An unbounded ScrollArea (inside another one) takes its content's
//! natural size.
//!
//! # Scrollbar
//!
//! A 6 px-wide thumb scrollbar is drawn on the right edge when content overflows.

extern crate alloc;
use crate::canvas::Radii;
use alloc::boxed::Box;
use core::cell::Cell;

use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size, UNBOUNDED};
use crate::node::Node;
use crate::render_ctx::RenderCtx;

const SCROLL_SPEED: f32 = 30.0;

/// Vertical scroll container: lays `child` out at unbounded height, clips it to its bounds and draws a scrollbar.
/// With [`horizontal`](Self::horizontal) it also scrolls sideways (unbounded width, a bar at the bottom).
pub struct ScrollArea {
    child: Box<dyn Node>,
    /// Current vertical scroll offset in pixels (top of visible window).
    scroll_y: Cell<f32>,
    /// Current horizontal scroll offset, when it scrolls sideways.
    scroll_x: Cell<f32>,
    horizontal: bool,
    /// Full unclipped height of the child content.
    content_height: Cell<f32>,
    content_width: Cell<f32>,
    bounds_cache: Cell<Rect>,
    /// Constraints of the last layout, reused by an in-place layout.
    last: Cell<Option<Constraints>>,
    /// A scroll changed the offset since the last layout.
    scrolled: Cell<bool>,
    /// The `(scroll_x, scroll_y)` the child is laid out at.
    laid_at: Cell<Point>,
    /// Scroll bar width from the theme at the last layout or measure.
    bar_w: Cell<f32>,
}

impl ScrollArea {
    /// A scroll area around `child`, scrolled to the top.
    pub fn new(child: impl crate::node::IntoNode) -> Self {
        Self {
            child: child.into_node(),
            scroll_y: Cell::new(0.0),
            scroll_x: Cell::new(0.0),
            horizontal: false,
            content_height: Cell::new(0.0),
            content_width: Cell::new(0.0),
            bounds_cache: Cell::new(Rect::ZERO),
            last: Cell::new(None),
            scrolled: Cell::new(false),
            laid_at: Cell::new(Point::ZERO),
            bar_w: Cell::new(crate::theme::Metrics::DEFAULT.scrollbar_width),
        }
    }

    /// Scroll sideways too: the content gets an unbounded width, the wheel's
    /// sideways turn (`delta_x`) moves it, and a bar shows at the bottom.
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    /// The content's width limit and unbounded height.
    fn content_max(&self, constraints: Constraints) -> Size {
        let w = if self.horizontal {
            UNBOUNDED
        } else {
            (constraints.max.w - self.bar_w.get()).max(0.0)
        };
        Size::new(w, UNBOUNDED)
    }

    /// The viewport size for content of `content` size.
    fn viewport(&self, constraints: Constraints, content: Size) -> Size {
        let bar = if self.horizontal {
            self.bar_w.get()
        } else {
            0.0
        };
        constraints.constrain(Size {
            w: constraints.fill_w(content.w + self.bar_w.get()),
            h: constraints.fill_h(content.h + bar),
        })
    }

    fn layout_content(&mut self, origin: Point, max: Size, cx: &mut LayoutCx<'_>) -> Size {
        self.laid_at
            .set(Point::new(self.scroll_x.get(), self.scroll_y.get()));
        let at = Point::new(
            origin.x - self.scroll_x.get(),
            origin.y - self.scroll_y.get(),
        );
        self.child.layout(Constraints::new(at, max), cx)
    }

    fn max_scroll_x(&self) -> f32 {
        (self.content_width.get() - (self.bounds_cache.get().w - self.bar_w.get())).max(0.0)
    }

    /// Maximum scroll offset — zero when content fits in the viewport.
    fn max_scroll(&self) -> f32 {
        (self.content_height.get() - self.bounds_cache.get().h).max(0.0)
    }
}

impl Node for ScrollArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.bar_w.set(cx.theme.metrics().scrollbar_width);
        self.last.set(Some(constraints));
        self.scrolled.set(false);
        let max = self.content_max(constraints);
        let mut content = self.layout_content(constraints.origin, max, cx);
        let size = self.viewport(constraints, content);
        self.bounds_cache
            .set(Rect::from_origin_size(constraints.origin, size));
        self.content_height.set(content.h);
        self.content_width.set(content.w);
        let clamped = self.scroll_y.get().clamp(0.0, self.max_scroll());
        let clamped_x = self.scroll_x.get().clamp(0.0, self.max_scroll_x());
        if clamped != self.scroll_y.get() || clamped_x != self.scroll_x.get() {
            // The content shrank under the offset: show its end instead.
            self.scroll_y.set(clamped);
            self.scroll_x.set(clamped_x);
            content = self.layout_content(constraints.origin, max, cx);
            self.content_height.set(content.h);
            self.content_width.set(content.w);
        }
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.bar_w.set(cx.theme.metrics().scrollbar_width);
        let content = self.child.measure(
            Constraints::new(constraints.origin, self.content_max(constraints)),
            cx,
        );
        self.viewport(constraints, content)
    }

    fn relayout_inside(&mut self, cx: &mut LayoutCx<'_>) -> bool {
        let Some(constraints) = self.last.get() else {
            return false;
        };
        let before = self.bounds_cache.get();
        self.layout(constraints, cx);
        self.bounds_cache.get() == before
    }

    fn layout_in_place(&mut self, cx: &mut LayoutCx<'_>) -> bool {
        let Some(constraints) = self.last.get().filter(|_| self.scrolled.get()) else {
            return false;
        };
        // A scroll moves the content: shift it, laying out only if some
        // node in it cannot be moved.
        let (was, now) = (
            self.laid_at.get(),
            Point::new(self.scroll_x.get(), self.scroll_y.get()),
        );
        self.scrolled.set(false);
        if self
            .child
            .translate(Point::new(was.x - now.x, was.y - now.y))
        {
            self.laid_at.set(now);
        } else {
            self.layout(constraints, cx);
        }
        true
    }

    fn reveal(&mut self, area: Rect, cx: &EventCx<'_>) -> bool {
        let b = self.bounds_cache.get();
        let y = self.scroll_y.get();
        let new_y = if area.y < b.y {
            y - (b.y - area.y)
        } else if area.y + area.h > b.y + b.h {
            // Never past the area's top.
            y + (area.y + area.h - (b.y + b.h)).min(area.y - b.y)
        } else {
            return true;
        }
        .clamp(0.0, self.max_scroll());
        if new_y != y {
            self.scroll_y.set(new_y);
            self.scrolled.set(true);
            cx.relayout_in_place();
            cx.repaint(b);
        }
        true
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
        let b = self.bounds_cache.get();
        let scroll = self.scroll_y.get();

        // Clip to viewport — hides child content that scrolled out of view
        cx.canvas.push_clip(b, Radii::ZERO);

        // Child's bounds are already shifted by -scroll_y (set during layout).
        // Paint proceeds normally; clipping hides anything outside the viewport.
        self.child.paint(cx);

        cx.canvas.pop_clip();

        // Scrollbar — only rendered when content overflows
        let content_h = self.content_height.get();
        if content_h > b.h {
            let track = Rect {
                x: b.x + b.w - self.bar_w.get(),
                y: b.y,
                w: self.bar_w.get(),
                h: b.h,
            };

            let max_scroll = (content_h - b.h).max(1.0);
            let thumb_ratio = b.h / content_h;
            let thumb_h = (thumb_ratio * b.h)
                .max(cx.theme.metrics().scroll_thumb_min)
                .min(b.h);
            let thumb_top = b.y + (scroll / max_scroll) * (b.h - thumb_h);
            let thumb = Rect {
                x: track.x + 1.0,
                y: thumb_top.clamp(b.y, b.y + b.h - thumb_h),
                w: self.bar_w.get() - 2.0,
                h: thumb_h,
            };
            let theme = cx.theme;
            theme.look().scrollbar(cx, Some(track), thumb);
        }
        let content_w = self.content_width.get();
        if self.horizontal && content_w > b.w - self.bar_w.get() {
            let room = (b.w - self.bar_w.get()).max(1.0);
            let thumb_w = (room * room / content_w)
                .max(cx.theme.metrics().scroll_thumb_min)
                .min(room);
            let x = b.x + self.scroll_x.get() / (content_w - room).max(1.0) * (room - thumb_w);
            let thumb = Rect::new(
                x,
                b.y + b.h - self.bar_w.get() + 1.0,
                thumb_w,
                self.bar_w.get() - 2.0,
            );
            let theme = cx.theme;
            theme.look().scrollbar(cx, None, thumb);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds_cache.get();

        match event {
            Event::Scroll {
                pos,
                delta_x,
                delta_y,
                unit,
            } if b.contains(*pos) => {
                // The sideways part goes to the content first (a wide code
                // block or table scrolls inside itself), then to this area.
                let sideways = *delta_x != 0.0 && {
                    let only_x = Event::Scroll {
                        pos: *pos,
                        delta_x: *delta_x,
                        delta_y: 0.0,
                        unit: *unit,
                    };
                    self.child.event(&only_x, cx)
                };
                let delta_x = if sideways { 0.0 } else { *delta_x };
                // delta_y: negative = scroll down (conventional mouse wheel direction)
                let new_y = (self.scroll_y.get() - unit.to_pixels(*delta_y, SCROLL_SPEED))
                    .clamp(0.0, self.max_scroll());
                let new_x = if self.horizontal {
                    (self.scroll_x.get() - unit.to_pixels(delta_x, SCROLL_SPEED))
                        .clamp(0.0, self.max_scroll_x())
                } else {
                    0.0
                };
                if new_y != self.scroll_y.get() || new_x != self.scroll_x.get() {
                    let dy = self.scroll_y.get() - new_y;
                    let sideways = self.horizontal || new_x != self.scroll_x.get();
                    self.scroll_y.set(new_y);
                    self.scroll_x.set(new_x);
                    self.scrolled.set(true);
                    cx.relayout_in_place();
                    if sideways {
                        cx.repaint(b);
                    } else {
                        // The content moves as drawn; the bar is redrawn.
                        let bar = self.bar_w.get();
                        cx.repaint_scrolled(Rect::new(b.x, b.y, (b.w - bar).max(0.0), b.h), dy);
                        cx.repaint(Rect::new(b.x + b.w - bar, b.y, bar, b.h));
                    }
                }
                true
            }
            _ => self.child.event(event, cx),
        }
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

    use super::ScrollArea;
    use alloc::boxed::Box;

    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::space::Space;
    use crate::widgets::style::test_support::{fills, paint_node};

    #[test]
    fn the_offset_is_clamped_when_the_content_shrinks() {
        use crate::font_context::FontContext;
        use crate::layout::{Constraints, LayoutCx, Size};
        use crate::node::{send, Node};
        let content = crate::widgets::drawing::Drawing::new(|_, _| {})
            .height(crate::layout::Length::Fixed(1000.0));
        let mut area = ScrollArea::new(content);
        let mut font = FontContext::default();
        let screen = Constraints::root(Size::new(100.0, 100.0));
        area.layout(screen, &mut LayoutCx::new(&mut font));
        for _ in 0..100 {
            send(
                &mut area,
                &crate::event::Event::Scroll {
                    delta_x: 0.0,
                    pos: crate::layout::Point::new(5.0, 5.0),
                    delta_y: -1.0,
                    unit: crate::event::ScrollUnit::Lines,
                },
            );
        }
        assert_eq!(area.scroll_y.get(), 900.0);
        area.child = Box::new(Space::new(10.0, 150.0));
        area.layout(screen, &mut LayoutCx::new(&mut font));
        assert_eq!(area.scroll_y.get(), 50.0, "the end of the shorter content");
        assert_eq!(area.child.bounds().y, -50.0);
    }

    #[test]
    fn scrollbar_track_and_thumb_use_theme_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut area = ScrollArea::new(Space::new(100.0, 2000.0));
            let painted = fills(&paint_node(&mut area, theme));
            let colors: alloc::vec::Vec<_> = painted.iter().map(|&(_, c)| c).collect();
            assert_eq!(
                colors,
                [theme.surface(), theme.text_secondary().with_alpha(140)]
            );
        }
    }

    #[test]
    fn a_horizontal_area_scrolls_sideways_with_the_wheel() {
        use crate::event::{Event, MouseButton};
        use crate::layout::Point;
        use crate::prelude::*;
        use crate::testing::Harness;
        let taps = alloc::rc::Rc::new(core::cell::Cell::new(0));
        let t = taps.clone();
        let wide = crate::row![
            Space::new(300.0, 40.0),
            TouchArea::new(Space::new(50.0, 40.0)).on_tapped(move || t.set(t.get() + 1)),
        ]
        .gap(0.0);
        let mut h = Harness::new(ScrollArea::new(wide).horizontal(), (200, 100));
        h.frame();
        h.click(20.0, 20.0);
        assert_eq!(taps.get(), 0);
        h.send(&[Event::Scroll {
            pos: Point::new(20.0, 20.0),
            delta_x: -5.0,
            delta_y: 0.0,
            unit: crate::event::ScrollUnit::Lines,
        }]);
        h.frame();
        h.send(&[
            Event::MousePress {
                pos: Point::new(170.0, 20.0),
                button: MouseButton::Left,
            },
            Event::MouseRelease {
                pos: Point::new(170.0, 20.0),
                button: MouseButton::Left,
            },
        ]);
        assert_eq!(taps.get(), 1, "the right end came into view");
    }
}
