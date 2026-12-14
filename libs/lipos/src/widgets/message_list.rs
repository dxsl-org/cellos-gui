// SPDX-License-Identifier: MIT OR Apache-2.0
//! `MessageList` — a chat history: keyed rows of any height, built only
//! when near the viewport.
//!
//! Heights are guessed ([`KeyedProvider::estimate`]) until a row is laid out,
//! then kept by key; offsets come from a Fenwick tree, so finding the rows at
//! a scroll position is O(log n). The view is anchored to a row (its key and
//! how far into it the top is), so rows arriving above, or rows above
//! changing height, do not move what is on screen. At the bottom the list
//! follows growth (a streamed reply) until the user scrolls up. A row keeps
//! its widget — and its child slot, so a focus path inside it stays valid —
//! while it stays realized; rows that leave are dropped.

extern crate alloc;
use alloc::{boxed::Box, collections::BTreeMap, rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx, ScrollUnit};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::model::ModelEvent;
use crate::node::{event_children, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};

mod arrange;
mod blit;
mod fenwick;
mod motion;
mod provider;

pub use provider::{KeyedProvider, MessageListHandle, ModelRows, ScrollAlign};

use fenwick::Fenwick;
use motion::Motion;
use provider::Shared;

/// Pixels a wheel notch scrolls.
const LINE_PX: f32 = 48.0;
/// Rows are realized this far above and below the viewport.
const OVERSCAN: f32 = 400.0;

/// Row changes the provider announced, served at the next layout.
#[derive(Default)]
struct Changes {
    /// Rows were inserted, removed or reset: re-read the keys.
    structure: bool,
    /// Rows whose data changed: build and measure them again.
    stale: Vec<u64>,
    /// Every row's data may have changed.
    all_stale: bool,
}

/// A virtualized, keyed, variable-height list. See the module docs.
pub struct MessageList {
    provider: Rc<dyn KeyedProvider>,
    /// Row keys by index, and back.
    keys: Vec<u64>,
    index_of: BTreeMap<u64, usize>,
    heights: Fenwick,
    /// Heights of rows laid out so far, by key.
    measured: BTreeMap<u64, f32>,
    /// Realized rows in child slots that keep their index while the row is
    /// realized; `slot_of` finds a key's slot, `order` lists slots top to
    /// bottom.
    slots: Vec<Option<(u64, Box<dyn Node>)>>,
    slot_of: BTreeMap<u64, usize>,
    order: Vec<usize>,
    /// Slots freed by an earlier layout, reusable now (not the ones freed
    /// by this one: a focus path may still name them until focus refreshes).
    free: Vec<usize>,
    freed: Vec<usize>,
    scroll_y: f32,
    /// The row at the viewport's top and how far into it the top is.
    anchor: Option<(u64, f32)>,
    /// Following the end.
    stick: bool,
    /// A row a handle asked to scroll to, until it is placed.
    align: Option<(u64, ScrollAlign)>,
    bounds: Rect,
    last: Option<Constraints>,
    /// Width rows were laid out at.
    row_w: f32,
    changes: Rc<RefCell<Changes>>,
    /// Keys to lay out again (handle `invalidate`).
    remeasure: Vec<u64>,
    motion: Rc<Motion>,
    shared: Rc<RefCell<Shared>>,
    at_bottom: Signal<bool>,
    /// Rows built so far (tests count them).
    builds: Rc<Cell<u32>>,
}

impl MessageList {
    /// A list of `provider`'s rows, scrolled to the end and following it.
    pub fn new(provider: impl KeyedProvider) -> Self {
        Self {
            provider: Rc::new(provider),
            keys: Vec::new(),
            index_of: BTreeMap::new(),
            heights: Fenwick::default(),
            measured: BTreeMap::new(),
            slots: Vec::new(),
            slot_of: BTreeMap::new(),
            order: Vec::new(),
            free: Vec::new(),
            freed: Vec::new(),
            scroll_y: 0.0,
            anchor: None,
            stick: true,
            align: None,
            bounds: Rect::ZERO,
            last: None,
            row_w: -1.0,
            changes: Rc::new(RefCell::new(Changes {
                structure: true,
                ..Changes::default()
            })),
            remeasure: Vec::new(),
            motion: Rc::new(Motion::default()),
            shared: Rc::new(RefCell::new(Shared::default())),
            at_bottom: Signal::new(true),
            builds: Rc::new(Cell::new(0)),
        }
    }

    /// Scroll from code and read whether the end is shown.
    pub fn handle(&self) -> MessageListHandle {
        MessageListHandle {
            shared: self.shared.clone(),
            at_bottom: self.at_bottom.clone(),
        }
    }

    /// Reads how many rows were built, after the list moved into a tree.
    #[cfg(test)]
    pub(crate) fn build_counter(&self) -> impl Fn() -> u32 {
        let builds = self.builds.clone();
        move || builds.get()
    }

    fn bar_w(&self) -> f32 {
        if self.heights.total() > self.bounds.h {
            6.0
        } else {
            0.0
        }
    }

    fn rows_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut dyn Node> {
        self.slots
            .iter_mut()
            .filter_map(|s| s.as_mut().map(|(_, row)| &mut **row as &mut dyn Node))
    }

    fn pending(&self) -> bool {
        let changes = self.changes.borrow();
        changes.structure
            || changes.all_stale
            || !changes.stale.is_empty()
            || self.motion.moving()
            || !self.remeasure.is_empty()
            || !self.shared.borrow().commands.is_empty()
    }
}

impl Node for MessageList {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let h = if constraints.max.h.is_finite() {
            constraints.max.h
        } else {
            600.0
        };
        let size = constraints.constrain(Size::new(constraints.max.w, h));
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        self.last = Some(constraints);
        // A scroll step pending since the last frame is not lost to a full
        // layout.
        self.apply_step();
        self.arrange(true, cx);
        size
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::List);
    }

    /// Each row is a list item named by its key, so its id survives
    /// scrolling through recycled slots.
    fn child_access(&self, index: usize, node: &mut crate::access::AccessNode) -> Option<u64> {
        use crate::access::AccessRole;
        if matches!(
            node.role,
            None | Some(AccessRole::Group | AccessRole::Label)
        ) {
            node.role = Some(AccessRole::ListItem);
        }
        self.slots.get(index)?.as_ref().map(|(key, _)| *key)
    }

    fn access_order(&self) -> Option<&[usize]> {
        Some(&self.order)
    }

    fn reveal(&mut self, area: Rect, cx: &EventCx<'_>) -> bool {
        let b = self.bounds;
        let px = if area.y < b.y {
            self.stick = false;
            b.y - area.y
        } else if area.y + area.h > b.y + b.h {
            // Never past the row's top.
            -(area.y + area.h - (b.y + b.h)).min(area.y - b.y)
        } else {
            return true;
        };
        self.motion.jump(px);
        cx.relayout_in_place();
        true
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn layout_in_place(&mut self, cx: &mut LayoutCx<'_>) -> bool {
        if !self.pending() || self.last.is_none() {
            return false;
        }
        self.scroll_in_place(cx);
        true
    }

    fn relayout_inside(&mut self, cx: &mut LayoutCx<'_>) -> bool {
        if self.last.is_none() {
            return false;
        }
        // A row changed size: lay the realized rows out again; the list keeps
        // its own size.
        self.arrange(true, cx);
        true
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        self.last = self.last.map(|c| Constraints {
            origin: c.origin.offset(d.x, d.y),
            ..c
        });
        self.rows_mut().all(|row| row.translate(d))
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds;
        cx.canvas.push_clip(b, crate::canvas::Radii::ZERO);
        let clip = cx.canvas.clip_rect();
        for &slot in &self.order {
            if let Some(Some((_, row))) = self.slots.get(slot) {
                if clip.is_none_or(|c| row.bounds().intersects(c)) {
                    row.paint(cx);
                }
            }
        }
        let total = self.heights.total();
        if total > b.h && b.h > 0.0 {
            let bar = self.bar_w();
            let thumb_h = (b.h * b.h / total).max(24.0).min(b.h);
            let max = (total - b.h).max(1.0);
            let y = b.y + (self.scroll_y / max) * (b.h - thumb_h);
            let thumb = Rect::new(b.x + b.w - bar, y, bar - 1.0, thumb_h);
            let color = cx.theme.text_secondary().with_alpha(110);
            cx.canvas.fill_round_rect(
                thumb,
                crate::canvas::Radii::all(bar / 2.0),
                &crate::canvas::Paint::from(color),
            );
        }
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if let Event::Scroll {
            pos, delta_y, unit, ..
        } = *event
        {
            if self.bounds.contains(pos) && delta_y != 0.0 {
                // A row may scroll inside itself first.
                if event_children(self.rows_mut(), event, cx) {
                    return true;
                }
                if delta_y > 0.0 && self.max_scroll() > 0.0 {
                    self.stick = false;
                }
                let px = unit.to_pixels(delta_y, LINE_PX);
                match unit {
                    ScrollUnit::Lines => self.motion.add(px),
                    _ => self.motion.jump(px),
                }
                cx.relayout_in_place();
                return true;
            }
        }
        event_children(self.rows_mut(), event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.motion.clone();
        region.borrow_mut().add_clock(&clock);
        self.motion.watch(region.clone());
        self.shared.borrow_mut().region = Some((region.clone(), self.bounds));
        let Some(notify) = self.provider.notify() else {
            return Vec::new();
        };
        let (changes, bounds) = (self.changes.clone(), self.bounds);
        let provider = Rc::downgrade(&self.provider);
        alloc::vec![notify.subscribe(move |event| {
            let mut c = changes.borrow_mut();
            match *event {
                ModelEvent::Changed(i) => {
                    if let Some(p) = provider.upgrade().filter(|p| i < p.len()) {
                        c.stale.push(p.key(i));
                    }
                }
                ModelEvent::Reset => {
                    c.structure = true;
                    c.all_stale = true;
                }
                _ => c.structure = true,
            }
            let mut region = region.borrow_mut();
            region.mark(bounds);
            region.request_layout_in_place();
        })]
    }

    fn child_count(&self) -> usize {
        self.slots.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.slots.get(index)?.as_ref().map(|(_, row)| &**row)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.slots
            .get_mut(index)?
            .as_mut()
            .map(|(_, row)| &mut **row as &mut dyn Node)
    }
}
