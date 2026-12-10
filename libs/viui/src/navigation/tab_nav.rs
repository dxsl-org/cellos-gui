// SPDX-License-Identifier: MIT
extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::Color;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::ViNode;
use crate::render_ctx::RenderCtx;

pub struct TabEntry {
    pub label: String,
    builder: Box<dyn Fn() -> Box<dyn ViNode>>,
    cached: Option<Box<dyn ViNode>>,
}

/// Tab navigator with a bottom tab bar.
///
/// Pages are built lazily on first activation and kept alive for the lifetime
/// of the navigator — no rebuild on re-switch. Add tabs via the builder pattern:
/// `TabNavigator::new().add_tab("Home", || Box::new(home_page()))`.
pub struct TabNavigator {
    tabs: Vec<TabEntry>,
    active: usize,
    tab_bar_h: f32,
    bounds: Cell<Rect>,
}

impl Default for TabNavigator {
    fn default() -> Self {
        Self::new()
    }
}

impl TabNavigator {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            tab_bar_h: 48.0,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    pub fn add_tab(
        mut self,
        label: impl Into<String>,
        builder: impl Fn() -> Box<dyn ViNode> + 'static,
    ) -> Self {
        self.tabs.push(TabEntry {
            label: label.into(),
            builder: Box::new(builder),
            cached: None,
        });
        self
    }

    fn ensure_page(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            if tab.cached.is_none() {
                tab.cached = Some((tab.builder)());
            }
        }
    }
}

impl TabNavigator {
    /// Size of the active page above the tab bar (built on first use);
    /// with `place`, the page is also laid out.
    fn page_size(
        &mut self,
        constraints: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
        place: bool,
    ) -> Size {
        self.ensure_page(self.active);
        let page_h = (constraints.max.h - self.tab_bar_h).max(0.0);
        let page_constraints =
            Constraints::new(constraints.origin, Size::new(constraints.max.w, page_h));
        match self
            .tabs
            .get_mut(self.active)
            .and_then(|t| t.cached.as_mut())
        {
            Some(page) if place => page.layout(page_constraints, cx),
            Some(page) => page.measure(page_constraints, cx),
            None => Size::ZERO,
        }
    }

    /// The navigator fills its slot; unbounded, it wraps the page and tab bar.
    fn full_size(&self, constraints: Constraints, page: Size) -> Size {
        constraints.constrain(Size::new(
            constraints.fill_w(page.w),
            constraints.fill_h(page.h + self.tab_bar_h),
        ))
    }
}

impl ViNode for TabNavigator {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let page = self.page_size(constraints, cx, true);
        let full = self.full_size(constraints, page);
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, full));
        full
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let page = self.page_size(constraints, cx, false);
        self.full_size(constraints, page)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();

        // Active page content
        if let Some(tab) = self.tabs.get(self.active) {
            if let Some(page) = &tab.cached {
                page.paint(cx);
            }
        }

        // Bottom tab bar background
        let bar_y = b.y + b.h - self.tab_bar_h;
        cx.canvas.fill_rect(
            Rect {
                x: b.x,
                y: bar_y,
                w: b.w,
                h: self.tab_bar_h,
            },
            Color::rgb(20, 22, 32),
        );

        let n = self.tabs.len();
        if n == 0 {
            return;
        }
        let tab_w = b.w / n as f32;

        for (i, tab) in self.tabs.iter().enumerate() {
            let tx = b.x + i as f32 * tab_w;
            let is_active = i == self.active;
            let text_color = if is_active {
                cx.theme.accent()
            } else {
                Color::rgb(120, 120, 150)
            };

            // Active indicator: 2 px line at top of bar
            if is_active {
                cx.canvas.fill_rect(
                    Rect {
                        x: tx,
                        y: bar_y,
                        w: tab_w,
                        h: 2.0,
                    },
                    cx.theme.accent(),
                );
            }

            // Tab label centered horizontally
            let label_x = tx + (tab_w - cx.measure(&tab.label)) * 0.5;
            let label_y = bar_y + (self.tab_bar_h - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(label_x, label_y), &tab.label, text_color);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        let bar_y = b.y + b.h - self.tab_bar_h;
        let bar_rect = Rect {
            x: b.x,
            y: bar_y,
            w: b.w,
            h: self.tab_bar_h,
        };
        let n = self.tabs.len();

        let try_switch = |pos: Point| -> Option<usize> {
            if bar_rect.contains(pos) && n > 0 {
                let tab_w = b.w / n as f32;
                let idx = ((pos.x - b.x) / tab_w) as usize;
                if idx < n {
                    Some(idx)
                } else {
                    None
                }
            } else {
                None
            }
        };

        match event {
            Event::MousePress { pos, .. } | Event::TouchBegin { pos, .. } => {
                if let Some(idx) = try_switch(*pos) {
                    if idx != self.active {
                        self.active = idx;
                        self.ensure_page(idx);
                        // A different page needs layout and its own subscriptions.
                        cx.relayout();
                    }
                    return true; // bar always consumes touch/click
                }
            }
            _ => {}
        }

        // Forward to active page
        if let Some(tab) = self.tabs.get_mut(self.active) {
            if let Some(page) = &mut tab.cached {
                return page.event(event, cx);
            }
        }
        false
    }

    /// One slot per tab; only the active tab's page is filled.
    fn child_count(&self) -> usize {
        self.tabs.len()
    }

    fn child(&self, index: usize) -> Option<&dyn ViNode> {
        if index != self.active {
            return None;
        }
        self.tabs.get(index)?.cached.as_deref()
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn ViNode> {
        if index != self.active {
            return None;
        }
        let page = self.tabs.get_mut(index)?.cached.as_deref_mut()?;
        Some(page)
    }
}
