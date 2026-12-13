// SPDX-License-Identifier: MIT OR Apache-2.0
//! Placing a `MessageList`'s rows: which rows are near the viewport, laying
//! out the new ones, keeping the anchor row still while measured heights
//! replace estimates, and repainting only what a scroll uncovers.

extern crate alloc;
use alloc::{boxed::Box, collections::BTreeMap, vec::Vec};

use super::provider::{Command, ScrollAlign};
use super::{Fenwick, MessageList, OVERSCAN};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size, UNBOUNDED};
use crate::node::Node;

/// Passes that may re-place rows after heights changed under the anchor.
const MAX_PASSES: usize = 6;

impl MessageList {
    pub(super) fn max_scroll(&self) -> f32 {
        (self.heights.total() - self.bounds.h).max(0.0)
    }

    fn row_mut(&mut self, key: u64) -> Option<&mut Box<dyn Node>> {
        let slot = *self.slot_of.get(&key)?;
        self.slots[slot].as_mut().map(|(_, row)| row)
    }

    /// Put a newly built row in a free slot (or a new one).
    fn insert_row(&mut self, key: u64, row: Box<dyn Node>) {
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => {
                self.slots.push(None);
                self.slots.len() - 1
            }
        };
        self.slots[slot] = Some((key, row));
        self.slot_of.insert(key, slot);
    }

    fn drop_row(&mut self, key: u64) {
        if let Some(slot) = self.slot_of.remove(&key) {
            self.slots[slot] = None;
            self.freed.push(slot);
        }
    }

    /// Re-read the rows after inserts or removals, keeping measured heights,
    /// realized rows and the anchor's key.
    fn rebuild_rows(&mut self) {
        let n = self.provider.len();
        self.keys = (0..n).map(|i| self.provider.key(i)).collect();
        self.index_of = self.keys.iter().enumerate().map(|(i, &k)| (k, i)).collect();
        let heights = (0..n)
            .map(|i| {
                self.measured
                    .get(&self.keys[i])
                    .copied()
                    .unwrap_or_else(|| self.provider.estimate(i))
            })
            .collect();
        self.heights = Fenwick::from_heights(heights);
        let gone: Vec<u64> = self
            .slot_of
            .keys()
            .filter(|k| !self.index_of.contains_key(k))
            .copied()
            .collect();
        for key in gone {
            self.drop_row(key);
        }
        let live = &self.index_of;
        self.measured.retain(|k, _| live.contains_key(k));
    }

    /// Serve the provider's announcements: re-read keys, drop rows whose
    /// data changed so they are built again.
    fn serve_changes(&mut self) {
        let changes = core::mem::take(&mut *self.changes.borrow_mut());
        let stale: Vec<u64> = if changes.all_stale {
            self.slot_of.keys().copied().collect()
        } else {
            changes.stale
        };
        for key in stale {
            self.drop_row(key);
            self.measured.remove(&key);
        }
        if changes.structure || changes.all_stale {
            self.rebuild_rows();
        }
        if let Some(y) = self.anchored_scroll() {
            self.scroll_y = y;
        }
    }

    /// The scroll position putting the row asked for where it was asked,
    /// with the heights known now.
    fn aligned_scroll(&self) -> Option<f32> {
        let (key, align) = self.align?;
        let i = *self.index_of.get(&key)?;
        let (top, h, view) = (self.heights.prefix(i), self.heights.get(i), self.bounds.h);
        Some(match align {
            ScrollAlign::Start => top,
            ScrollAlign::Center => top + (h - view) / 2.0,
            ScrollAlign::End => top + h - view,
        })
    }

    /// The anchor's scroll position, if its row still exists.
    fn anchored_scroll(&self) -> Option<f32> {
        let (key, into) = self.anchor?;
        let i = *self.index_of.get(&key)?;
        Some(self.heights.prefix(i) + into)
    }

    /// Anchor to the row at the top of a viewport at `scroll_y`.
    fn anchor_at(&mut self, scroll_y: f32) {
        let top = self.heights.row_at(scroll_y.max(0.0));
        self.anchor = self
            .keys
            .get(top)
            .map(|&k| (k, scroll_y - self.heights.prefix(top)));
    }

    fn serve_commands(&mut self) {
        let commands: Vec<Command> = core::mem::take(&mut self.shared.borrow_mut().commands);
        for command in commands {
            match command {
                Command::ToBottom => {
                    self.motion.stop();
                    self.stick = true;
                }
                Command::ToKey(key, align) if self.index_of.contains_key(&key) => {
                    self.motion.stop();
                    self.stick = false;
                    self.align = Some((key, align));
                    self.scroll_y = self.aligned_scroll().unwrap_or(self.scroll_y);
                }
                Command::ToKey(..) => {}
                Command::Invalidate(key) => self.remeasure.push(key),
            }
        }
    }

    /// Apply the scroll that moved since the last layout, re-anchoring to the
    /// row now at the top so later height changes do not move the view.
    pub(super) fn apply_step(&mut self) {
        let step = self.motion.take_step();
        if step == 0.0 {
            return;
        }
        self.scroll_y -= step;
        self.anchor_at(self.scroll_y);
        if step < 0.0 && self.scroll_y >= self.max_scroll() - 0.5 {
            self.stick = true;
        }
    }

    /// Lay out the rows near the viewport; `all` lays every realized row out
    /// again (new width, a row grew), else only rows new to the viewport.
    /// Returns whether any row's height changed.
    pub(super) fn arrange(&mut self, all: bool, cx: &mut LayoutCx<'_>) -> bool {
        self.free.append(&mut self.freed);
        self.serve_changes();
        self.serve_commands();
        let mut resized = self.arrange_rows(all, cx);
        // Measured heights may have shown or hidden the scroll bar: rows are
        // then laid out once more at the new width.
        if (self.bounds.w - self.bar_w()).max(0.0) != self.row_w {
            resized |= self.arrange_rows(true, cx);
        }
        resized
    }

    fn arrange_rows(&mut self, all: bool, cx: &mut LayoutCx<'_>) -> bool {
        let row_w = (self.bounds.w - self.bar_w()).max(0.0);
        let all = all || row_w != self.row_w;
        self.row_w = row_w;
        let remeasure = core::mem::take(&mut self.remeasure);
        let mut laid: BTreeMap<u64, ()> = BTreeMap::new();
        let mut resized = false;
        for _ in 0..MAX_PASSES {
            self.scroll_y = if self.stick {
                self.max_scroll()
            } else {
                self.scroll_y.clamp(0.0, self.max_scroll())
            };
            let mut changed = false;
            for i in self.rows_near(self.scroll_y) {
                let key = self.keys[i];
                let fresh = !self.slot_of.contains_key(&key);
                let due = fresh || (all && !laid.contains_key(&key)) || remeasure.contains(&key);
                if due {
                    laid.insert(key, ());
                    changed |= self.lay_row(i, fresh, cx);
                }
            }
            resized |= changed;
            // Heights changed under the view: keep the asked-for row (or the
            // anchor row) still.
            let target = match (self.stick, self.aligned_scroll(), self.anchored_scroll()) {
                (true, ..) => self.max_scroll(),
                (false, Some(y), _) => y.clamp(0.0, self.max_scroll()),
                (false, None, Some(y)) if changed => y.clamp(0.0, self.max_scroll()),
                _ => break,
            };
            if (target - self.scroll_y).abs() < 0.01 {
                break;
            }
            self.scroll_y = target;
        }
        // Rows the last correction brought into range, then the target once
        // more with their heights (rows still missing at the overscan's edge
        // come with the next layout).
        let mut late = false;
        for i in self.rows_near(self.scroll_y) {
            if !self.slot_of.contains_key(&self.keys[i]) {
                late |= self.lay_row(i, true, cx);
            }
        }
        if late {
            resized = true;
            let target = if self.stick {
                Some(self.max_scroll())
            } else {
                self.aligned_scroll().or(self.anchored_scroll())
            };
            if let Some(y) = target {
                self.scroll_y = y.clamp(0.0, self.max_scroll());
            }
        }
        if self.align.take().is_some() && self.scroll_y >= self.max_scroll() - 0.5 {
            self.stick = true;
        }
        self.place(cx);
        resized
    }

    /// Lay out row `i` (building it if `fresh`) at its place; true if its
    /// height changed.
    fn lay_row(&mut self, i: usize, fresh: bool, cx: &mut LayoutCx<'_>) -> bool {
        let key = self.keys[i];
        if fresh {
            self.builds.set(self.builds.get() + 1);
            let row = self.provider.build(i);
            self.insert_row(key, row);
        }
        let at = Point::new(
            self.bounds.x,
            self.bounds.y + self.heights.prefix(i) - self.scroll_y,
        );
        let row_w = self.row_w;
        let row = self.row_mut(key).expect("realized above");
        let h = row
            .layout(Constraints::new(at, Size::new(row_w, UNBOUNDED)), cx)
            .h;
        self.measured.insert(key, h);
        let changed = self.heights.get(i) != h;
        if changed {
            self.heights.set(i, h);
        }
        changed
    }

    /// Indices of the rows within the overscan of a viewport at `scroll_y`.
    fn rows_near(&self, scroll_y: f32) -> core::ops::Range<usize> {
        let n = self.keys.len();
        if n == 0 {
            return 0..0;
        }
        let first = self.heights.row_at((scroll_y - OVERSCAN).max(0.0));
        let bottom = scroll_y + self.bounds.h + OVERSCAN;
        let mut end = first;
        while end < n && self.heights.prefix(end) < bottom {
            end += 1;
        }
        first..end.max(first + 1).min(n)
    }

    /// Move the rows near the viewport to their places, drop the others, and
    /// set the anchor and the at-bottom signal.
    fn place(&mut self, cx: &mut LayoutCx<'_>) {
        let range = self.rows_near(self.scroll_y);
        let mut order = Vec::with_capacity(range.len());
        for i in range {
            let key = self.keys[i];
            let y = self.bounds.y + self.heights.prefix(i) - self.scroll_y;
            let (x, row_w) = (self.bounds.x, self.row_w);
            if let Some(row) = self.row_mut(key) {
                let dy = y - row.bounds().y;
                if dy != 0.0 && !row.translate(Point::new(0.0, dy)) {
                    // Rows that cannot move are laid out at their place.
                    let c = Constraints::new(Point::new(x, y), Size::new(row_w, UNBOUNDED));
                    row.layout(c, cx);
                }
            }
            if let Some(&slot) = self.slot_of.get(&key) {
                order.push(slot);
            }
        }
        let keep: Vec<u64> = order
            .iter()
            .filter_map(|&s| self.slots[s].as_ref().map(|(k, _)| *k))
            .collect();
        let gone: Vec<u64> = self
            .slot_of
            .keys()
            .filter(|k| !keep.contains(k))
            .copied()
            .collect();
        for key in gone {
            self.drop_row(key);
        }
        self.order = order;
        self.anchor_at(self.scroll_y);
        let at_bottom = self.stick || self.scroll_y >= self.max_scroll() - 0.5;
        if *self.at_bottom.get() != at_bottom {
            self.at_bottom.set(at_bottom);
        }
    }

    /// An in-place layout: apply the scroll, serve handle commands and row
    /// changes, then repaint what moved — by moving the drawn pixels when
    /// only the scroll position changed.
    pub(super) fn scroll_in_place(&mut self, cx: &mut LayoutCx<'_>) {
        let before = self.scroll_y;
        let structure = {
            let c = self.changes.borrow();
            c.structure || c.all_stale || !c.stale.is_empty()
        };
        self.apply_step();
        let resized = self.arrange(false, cx);
        let Some((region, _)) = self.shared.borrow().region.clone() else {
            return;
        };
        let b = self.bounds;
        let mut region = region.borrow_mut();
        let dy = before - self.scroll_y;
        if structure || resized {
            region.mark(b);
        } else if dy != 0.0 {
            let bar = self.bar_w();
            region.scroll(Rect::new(b.x, b.y, (b.w - bar).max(0.0), b.h), dy);
            region.mark(Rect::new(b.x + b.w - bar, b.y, bar, b.h));
        }
    }
}
