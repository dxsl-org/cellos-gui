// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dirty-rectangle accumulator for Lipos partial repaint.
//!
//! Each widget marks its bounds dirty when a Signal it depends on changes.
//! The renderer consumes the accumulated rect via `take()` and repaints only
//! that region, skipping the rest of the surface entirely.

extern crate alloc;
use crate::font_context::FontContext;
use crate::layout::Rect;
use alloc::{rc::Rc, vec::Vec};
use core::cell::RefCell;

/// Shared handle to a `DirtyRect` — passed to widget Signal subscriptions.
///
/// Widgets subscribe their Signals to call `region.borrow_mut().mark(bounds)`
/// when their data changes, queuing a partial repaint without a full layout pass.
pub type DirtyRegion = Rc<RefCell<DirtyRect>>;

/// Content whose size depends on text metrics, re-measured by the runner after
/// its signal changed. Subscriptions have no font, so they queue the probe
/// with [`DirtyRect::mark_measure`] instead of forcing a layout.
pub trait Measure {
    /// Refresh any metric caches; `true` when the size the content asks for
    /// differs from the one its last layout used, so the tree must be laid out.
    fn changed(&self, font: &mut FontContext) -> bool;
}

/// Something that changes with time: a timer or an animation the app
/// advances every tick. Nodes register theirs while they subscribe
/// ([`DirtyRect::add_clock`]); a clock whose node left the tree is dropped.
pub(crate) trait Clock {
    /// Move `dt_ms` milliseconds forward.
    fn advance(&self, dt_ms: u32);

    /// Milliseconds until this clock needs a tick: `Some(0)` every frame (a
    /// running animation), `None` nothing pending.
    fn next_deadline(&self) -> Option<u32>;
}

/// Accumulates damaged screen regions into a single union rect per frame.
///
/// # Usage
///
/// 1. Wire: `signal.subscribe(|| dirty.mark(widget_bounds))`
/// 2. Per frame: `renderer.render(dirty.take(), |canvas| { ... })`
pub struct DirtyRect {
    region: Option<Rect>,
    layout_dirty: bool,
    layout_in_place: bool,
    focus_request: bool,
    /// The cursor a widget under the pointer asked for during this move.
    cursor: Option<crate::platform::CursorIcon>,
    /// Popups opened or closed from code ([`PopupHandle`](crate::popup::PopupHandle)).
    overlay_actions: Vec<crate::overlay::OverlayAction>,
    measures: Vec<Rc<dyn Measure>>,
    clocks: Vec<alloc::rc::Weak<dyn Clock>>,
}

impl DirtyRect {
    /// An empty tracker: no dirty region, no pending layout.
    pub const fn new() -> Self {
        Self {
            region: None,
            layout_dirty: false,
            layout_in_place: false,
            focus_request: false,
            cursor: None,
            overlay_actions: Vec::new(),
            measures: Vec::new(),
            clocks: Vec::new(),
        }
    }

    /// Advance `clock` with the app until its node leaves the tree.
    pub(crate) fn add_clock(&mut self, clock: &Rc<dyn Clock>) {
        self.clocks.push(Rc::downgrade(clock));
    }

    /// Forget every clock (the tree is about to subscribe again).
    pub(crate) fn clear_clocks(&mut self) {
        self.clocks.clear();
    }

    /// The registered clocks still alive.
    pub(crate) fn clocks(&mut self) -> Vec<Rc<dyn Clock>> {
        self.clocks.retain(|c| c.strong_count() > 0);
        self.clocks
            .iter()
            .filter_map(alloc::rc::Weak::upgrade)
            .collect()
    }

    /// A widget's [`FocusHandle`](crate::FocusHandle) asked for the focus.
    pub(crate) fn request_focus(&mut self) {
        self.focus_request = true;
    }

    pub(crate) fn take_focus_request(&mut self) -> bool {
        core::mem::replace(&mut self.focus_request, false)
    }

    /// A widget under the pointer wants `cursor` (the last asker wins).
    pub(crate) fn set_cursor(&mut self, cursor: crate::platform::CursorIcon) {
        self.cursor = Some(cursor);
    }

    pub(crate) fn take_cursor(&mut self) -> Option<crate::platform::CursorIcon> {
        self.cursor.take()
    }

    /// Queue an overlay change made outside an event pass.
    pub(crate) fn push_overlay(&mut self, action: crate::overlay::OverlayAction) {
        self.overlay_actions.push(action);
    }

    pub(crate) fn take_overlay_actions(&mut self) -> Vec<crate::overlay::OverlayAction> {
        core::mem::take(&mut self.overlay_actions)
    }

    /// Union `rect` into the accumulated damage region.
    pub fn mark(&mut self, rect: Rect) {
        self.region = Some(match self.region {
            Some(acc) => acc.union(rect),
            None => rect,
        });
    }

    /// Ask for a full layout (and full repaint) before the next frame.
    pub(crate) fn request_layout(&mut self) {
        self.layout_dirty = true;
    }

    /// Ask the nodes that flagged themselves to lay out again in place
    /// (see `Node::layout_in_place`).
    pub(crate) fn request_layout_in_place(&mut self) {
        self.layout_in_place = true;
    }

    /// Clear and return the in-place layout request.
    pub(crate) fn take_layout_in_place(&mut self) -> bool {
        core::mem::replace(&mut self.layout_in_place, false)
    }

    /// Repaint `rect` and re-measure `probe` before the next frame; the runner
    /// lays out only if the probe reports a new size.
    pub fn mark_measure(&mut self, rect: Rect, probe: Rc<dyn Measure>) {
        self.mark(rect);
        self.queue_measure(probe);
    }

    /// Re-measure `probe` before the next frame without repainting anything
    /// yet: the probe marks what it changed itself.
    pub(crate) fn queue_measure(&mut self, probe: Rc<dyn Measure>) {
        let queued = self
            .measures
            .iter()
            .any(|m| core::ptr::addr_eq(Rc::as_ptr(m), Rc::as_ptr(&probe)));
        if !queued {
            self.measures.push(probe);
        }
    }

    pub(crate) fn take_measures(&mut self) -> Vec<Rc<dyn Measure>> {
        core::mem::take(&mut self.measures)
    }

    pub(crate) fn take_layout_dirty(&mut self) -> bool {
        core::mem::replace(&mut self.layout_dirty, false)
    }

    /// Mark the entire surface as dirty.
    pub(crate) fn mark_all(&mut self, w: f32, h: f32) {
        self.region = Some(Rect::new(0.0, 0.0, w, h));
    }

    /// Take the accumulated region and reset to clean.
    ///
    /// Returns `None` if nothing was marked dirty since the last call.
    pub(crate) fn take(&mut self) -> Option<Rect> {
        self.region.take()
    }
}

impl Default for DirtyRect {
    fn default() -> Self {
        Self::new()
    }
}
