// SPDX-License-Identifier: MIT OR Apache-2.0
//! The open list of a [`ComboBox`](super::ComboBox)'s matches.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};

use super::Combo;
use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;

/// The open list of matches.
pub(super) struct List {
    pub(super) combo: Rc<Combo>,
    pub(super) rows: Vec<Rect>,
    pub(super) bounds: Rect,
}

const MAX_ROWS: usize = 8;

impl Node for List {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let row_h = cx.font.line_height() + 10.0;
        let items = self.combo.items.get();
        let matches = self.combo.matches.get();
        let w = matches
            .iter()
            .filter_map(|&i| items.get(i))
            .map(|s| cx.font.measure(s) + 24.0)
            .fold(160.0, f32::max);
        let o = constraints.origin;
        self.rows = (0..matches.len().min(MAX_ROWS))
            .map(|r| Rect::new(o.x + 2.0, o.y + 2.0 + r as f32 * row_h, w - 4.0, row_h))
            .collect();
        let size = Size::new(w, self.rows.len() as f32 * row_h + 4.0);
        self.bounds = Rect::from_origin_size(o, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        cx.canvas
            .fill_round_rect(self.bounds, Radii::all(6.0), &Paint::from(theme.surface()));
        cx.canvas.stroke_round_rect(
            self.bounds,
            Radii::all(6.0),
            1.0,
            &Paint::from(theme.border()),
        );
        let (items, matches) = (self.combo.items.get(), self.combo.matches.get());
        let h = *self.combo.highlight.get();
        let line_h = cx.line_height();
        for (r, row) in self.rows.iter().enumerate() {
            if r as i32 == h {
                cx.canvas.fill_round_rect(
                    *row,
                    Radii::all(4.0),
                    &Paint::from(theme.button_hovered()),
                );
            }
            if let Some(text) = matches.get(r).and_then(|&i| items.get(i)) {
                let at = Point::new(row.x + 8.0, row.y + (row.h - line_h) * 0.5);
                cx.draw_text(at, text, theme.text_primary());
            }
        }
    }

    fn event(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let hit = |p: Point| self.rows.iter().position(|r| r.contains(p));
        match event {
            Event::MouseMove { pos } => {
                if let Some(r) = hit(*pos) {
                    self.combo.highlight.set(r as i32);
                }
                self.bounds.contains(*pos)
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => {
                let item = hit(*pos)
                    .and_then(|r| self.combo.matches.get().get(r).copied())
                    .and_then(|i| self.combo.items.get().get(i).cloned());
                if let Some(item) = item {
                    self.combo.choose(item);
                }
                self.bounds.contains(*pos)
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let (b, r2) = (self.bounds, region.clone());
        alloc::vec![
            self.combo
                .highlight
                .subscribe(move || region.borrow_mut().mark(b)),
            self.combo
                .matches
                .subscribe(move || r2.borrow_mut().request_layout()),
        ]
    }
}
