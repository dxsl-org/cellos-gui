// SPDX-License-Identifier: MIT OR Apache-2.0
//! `TitleBarButtons` — minimize, maximize/restore and close for a
//! self-drawn title bar.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use super::toggle_maximized;
use crate::canvas::Color;
use crate::dirty::{ChromePart, DirtyRegion};
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::Node;
use crate::platform::WindowState;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};

/// One button's size (the Windows caption button size).
const BUTTON: Size = Size::new(46.0, 32.0);
/// Half the side of a glyph.
const GLYPH: f32 = 5.0;
/// The close button's hover fill.
const CLOSE_RED: Color = Color::rgb(196, 43, 28);

/// Minimize, maximize/restore (showing which by the window's state) and
/// close, in a row.
pub struct TitleBarButtons {
    /// The app's window state, found when the buttons join a tree.
    state: Option<Signal<WindowState>>,
    on_close: Box<dyn Fn()>,
    bounds: Rect,
    hovered: Option<usize>,
    pressed: Option<usize>,
}

impl TitleBarButtons {
    /// The buttons, showing the window's state
    /// ([`App::window_state`](crate::App::window_state)); close does nothing
    /// until [`on_close`](Self::on_close) says what.
    pub fn new() -> Self {
        Self {
            state: None,
            on_close: Box::new(|| {}),
            bounds: Rect::ZERO,
            hovered: None,
            pressed: None,
        }
    }

    /// What the close button does (close the window: a `CloseHandle`).
    pub fn on_close(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close = Box::new(f);
        self
    }

    fn button(&self, i: usize) -> Rect {
        Rect::new(
            self.bounds.x + BUTTON.w * i as f32,
            self.bounds.y,
            BUTTON.w,
            self.bounds.h,
        )
    }

    fn at(&self, p: Point) -> Option<usize> {
        (0..3).find(|&i| self.button(i).contains(p))
    }
}

impl Default for TitleBarButtons {
    fn default() -> Self {
        Self::new()
    }
}

impl Node for TitleBarButtons {
    fn layout(&mut self, c: Constraints, _cx: &mut LayoutCx<'_>) -> Size {
        let size = c.constrain(Size::new(BUTTON.w * 3.0, BUTTON.h));
        self.bounds = Rect::from_origin_size(c.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        let maximized = self
            .state
            .as_ref()
            .is_some_and(|s| *s.get() == WindowState::Maximized);
        for i in 0..3 {
            let r = self.button(i);
            let lit = self.hovered == Some(i) || self.pressed == Some(i);
            let mut ink = theme.text_primary();
            if lit {
                let fill = match (i, self.pressed == Some(i)) {
                    (2, _) => CLOSE_RED,
                    (_, true) => theme.button_pressed(),
                    _ => theme.button_hovered(),
                };
                cx.canvas.fill_rect(r, fill);
                if i == 2 {
                    ink = Color::rgb(255, 255, 255);
                }
            }
            let (mx, my) = (libm::roundf(r.x + r.w / 2.0), libm::roundf(r.y + r.h / 2.0));
            let line = |cx: &mut RenderCtx<'_>, a: (f32, f32), b: (f32, f32)| {
                cx.canvas
                    .draw_line(Point::new(a.0, a.1), Point::new(b.0, b.1), ink);
            };
            let square = |cx: &mut RenderCtx<'_>, x: f32, y: f32, s: f32| {
                line(cx, (x, y), (x + s, y));
                line(cx, (x + s, y), (x + s, y + s));
                line(cx, (x + s, y + s), (x, y + s));
                line(cx, (x, y + s), (x, y));
            };
            match i {
                0 => line(cx, (mx - GLYPH, my), (mx + GLYPH, my)),
                1 if maximized => {
                    // Restore: a square with another behind it.
                    square(cx, mx - GLYPH, my - GLYPH + 2.0, GLYPH * 2.0 - 2.0);
                    line(cx, (mx - GLYPH + 2.0, my - GLYPH), (mx + GLYPH, my - GLYPH));
                    line(cx, (mx + GLYPH, my - GLYPH), (mx + GLYPH, my + GLYPH - 2.0));
                }
                1 => square(cx, mx - GLYPH, my - GLYPH, GLYPH * 2.0),
                _ => {
                    line(cx, (mx - GLYPH, my - GLYPH), (mx + GLYPH, my + GLYPH));
                    line(cx, (mx - GLYPH, my + GLYPH), (mx + GLYPH, my - GLYPH));
                }
            }
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let before = (self.hovered, self.pressed);
        let consumed = match *event {
            Event::MouseMove { pos } => {
                self.hovered = self.at(pos);
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => {
                self.pressed = self.at(pos);
                self.pressed.is_some()
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } => match self.pressed.take() {
                Some(i) if self.at(pos) == Some(i) => {
                    match i {
                        0 => cx.platform().set_window_state(WindowState::Minimized),
                        1 => toggle_maximized(cx),
                        _ => (self.on_close)(),
                    }
                    true
                }
                Some(_) => true,
                None => false,
            },
            _ => false,
        };
        if (self.hovered, self.pressed) != before {
            cx.repaint(self.bounds);
        }
        consumed
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        {
            let mut r = region.borrow_mut();
            r.report_chrome(ChromePart::Minimize(self.button(0)));
            r.report_chrome(ChromePart::Maximize(self.button(1)));
            r.report_chrome(ChromePart::Close(self.button(2)));
        }
        self.state = region.borrow().window_state();
        let bounds = self.bounds;
        match &self.state {
            Some(state) => alloc::vec![state.subscribe(move || region.borrow_mut().mark(bounds))],
            None => Vec::new(),
        }
    }
}
