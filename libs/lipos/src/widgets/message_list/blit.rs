// SPDX-License-Identifier: MIT OR Apache-2.0
//! Scrolling in place: repaint only what a scroll step changed on screen.

use alloc::vec::Vec;

use super::MessageList;
use crate::layout::{LayoutCx, Rect};

/// Rows closer than this to where a pure move puts them count as moved.
const SAME: f32 = 0.01;

impl MessageList {
    /// An in-place layout: apply the scroll, serve handle commands and row
    /// changes, then repaint what changed on screen: by moving the drawn
    /// pixels when the rows in view only moved, the whole list otherwise.
    ///
    /// A row built just outside the view (the overscan) may measure taller
    /// or shorter than its estimate. The anchor keeps the rows in view where
    /// the scroll puts them, so the scroll offset changes by more or less
    /// than the rows move on screen: the pixels move by what the rows moved.
    pub(super) fn scroll_in_place(&mut self, cx: &mut LayoutCx<'_>) {
        let before = self.scroll_y;
        let structure = {
            let c = self.changes.borrow();
            c.structure || c.all_stale || !c.stale.is_empty()
        };
        let (shown, row_w) = (self.rows_in_view(), self.row_w);
        self.apply_step();
        let resized = self.arrange(false, cx);
        let shift = if structure || row_w != self.row_w {
            None
        } else if resized {
            self.shift_of(&shown)
        } else {
            Some(before - self.scroll_y)
        };
        let Some((region, _)) = self.shared.borrow().region.clone() else {
            return;
        };
        let b = self.bounds;
        let bar = self.bar_w();
        let mut region = region.borrow_mut();
        let Some(dy) = shift else {
            region.mark(b);
            return;
        };
        if dy != 0.0 {
            region.scroll(Rect::new(b.x, b.y, (b.w - bar).max(0.0), b.h), dy);
        }
        // The thumb moves with the scroll and resizes with the content.
        if dy != 0.0 || resized {
            region.mark(Rect::new(b.x + b.w - bar, b.y, bar, b.h));
        }
    }

    /// The realized rows on screen: key and bounds.
    fn rows_in_view(&self) -> Vec<(u64, Rect)> {
        let (top, bottom) = (self.bounds.y, self.bounds.y + self.bounds.h);
        self.order
            .iter()
            .filter_map(|&slot| self.slots[slot].as_ref())
            .map(|(key, row)| (*key, row.bounds()))
            .filter(|(_, r)| r.y < bottom && r.y + r.h > top)
            .collect()
    }

    /// How far the rows `shown` before moved on screen, if the rows in view
    /// now are those rows moved by one distance and unchanged in height,
    /// plus rows that appear only in the strip the move uncovers (which is
    /// repainted). `None` when the view changed otherwise.
    fn shift_of(&self, shown: &[(u64, Rect)]) -> Option<f32> {
        let now = self.rows_in_view();
        let dy = now.iter().find_map(|(key, r)| {
            let (_, was) = shown.iter().find(|(k, _)| k == key)?;
            Some(r.y - was.y)
        })?;
        let (top, bottom) = (self.bounds.y, self.bounds.y + self.bounds.h);
        let strip = if dy > 0.0 {
            (top, top + dy)
        } else {
            (bottom + dy, bottom)
        };
        let same = now
            .iter()
            .all(|(key, r)| match shown.iter().find(|(k, _)| k == key) {
                Some((_, was)) => (r.y - (was.y + dy)).abs() < SAME && (r.h - was.h).abs() < SAME,
                None => r.y.max(top) >= strip.0 && (r.y + r.h).min(bottom) <= strip.1,
            });
        same.then_some(dy)
    }
}
