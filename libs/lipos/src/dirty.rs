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

    /// The content's node path in the root tree, from
    /// [`DirtyRect::subscribing_path`] when it subscribed, so a size change
    /// lays out only the nearest relayout boundary above it; `None` (the
    /// default) lays out the whole tree.
    fn node_path(&self) -> Option<&[usize]> {
        None
    }
}

/// One part of a self-drawn window frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ChromePart {
    Caption(Rect),
    Minimize(Rect),
    Maximize(Rect),
    Close(Rect),
    Border(f32),
}

/// Damage kept apart before rectangles are merged.
const MAX_RECTS: usize = 4;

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

/// Accumulates damaged screen regions per frame: up to four disjoint
/// rectangles (overlapping ones merge; a fifth merges into the pair whose
/// union grows least).
///
/// # Usage
///
/// 1. Wire: `signal.subscribe(|| dirty.mark(widget_bounds))`
/// 2. Per frame: `renderer.render(dirty.take(), |canvas| { ... })`
pub struct DirtyRect {
    region: Vec<Rect>,
    layout_dirty: bool,
    layout_in_place: bool,
    focus_request: bool,
    /// The cursor a widget under the pointer asked for during this move.
    cursor: Option<crate::platform::CursorIcon>,
    /// Popups opened or closed from code ([`PopupHandle`](crate::popup::PopupHandle)).
    overlay_actions: Vec<crate::overlay::OverlayAction>,
    measures: Vec<Rc<dyn Measure>>,
    /// Path of the root-tree node subscribing right now.
    subscribing: Option<Vec<usize>>,
    /// Areas whose drawn content moved down by `dy` this frame.
    scrolls: Vec<(Rect, f32)>,
    /// Window chrome parts reported while subscribing, by the reporter's
    /// node path.
    chrome: Vec<(Vec<usize>, ChromePart)>,
    /// The app's window state, for widgets that show it.
    window_state: Option<crate::signal::Signal<crate::platform::WindowState>>,
    clocks: Vec<alloc::rc::Weak<dyn Clock>>,
}

impl DirtyRect {
    /// An empty tracker: no dirty region, no pending layout.
    pub const fn new() -> Self {
        Self {
            region: Vec::new(),
            layout_dirty: false,
            layout_in_place: false,
            focus_request: false,
            cursor: None,
            overlay_actions: Vec::new(),
            measures: Vec::new(),
            subscribing: None,
            scrolls: Vec::new(),
            chrome: Vec::new(),
            window_state: None,
            clocks: Vec::new(),
        }
    }

    /// Advance `clock` with the app until its node leaves the tree.
    pub(crate) fn add_clock(&mut self, clock: &Rc<dyn Clock>) {
        // A subtree subscribed again registers its clocks again.
        let known = self
            .clocks
            .iter()
            .any(|c| core::ptr::addr_eq(c.as_ptr(), Rc::as_ptr(clock)));
        if !known {
            self.clocks.push(Rc::downgrade(clock));
        }
    }

    /// Path, in the root tree, of the node whose `collect_dirty_handles` is
    /// running; `None` outside the root tree's subscription walk. A
    /// [`Measure`] probe keeps it as its [`Measure::node_path`].
    pub fn subscribing_path(&self) -> Option<Vec<usize>> {
        self.subscribing.clone()
    }

    pub(crate) fn set_window_state(
        &mut self,
        state: crate::signal::Signal<crate::platform::WindowState>,
    ) {
        self.window_state = Some(state);
    }

    /// The app's window state ([`App::window_state`](crate::App::window_state));
    /// `None` outside an app.
    pub(crate) fn window_state(
        &self,
    ) -> Option<crate::signal::Signal<crate::platform::WindowState>> {
        self.window_state.clone()
    }

    /// A window chrome widget's part, reported from its
    /// `collect_dirty_handles` (so with its latest bounds).
    pub(crate) fn report_chrome(&mut self, part: ChromePart) {
        if let Some(path) = &self.subscribing {
            self.chrome.push((path.clone(), part));
        }
    }

    /// Forget the chrome parts reported under `prefix` (it subscribes again).
    pub(crate) fn clear_chrome_under(&mut self, prefix: &[usize]) {
        self.chrome.retain(|(path, _)| !path.starts_with(prefix));
    }

    /// The reported chrome parts as regions.
    pub(crate) fn chrome_regions(&self) -> crate::platform::ChromeRegions {
        let mut regions = crate::platform::ChromeRegions::default();
        for (_, part) in &self.chrome {
            match *part {
                ChromePart::Caption(r) => regions.caption.push(r),
                ChromePart::Minimize(r) => regions.minimize_button = Some(r),
                ChromePart::Maximize(r) => regions.maximize_button = Some(r),
                ChromePart::Close(r) => regions.close_button = Some(r),
                ChromePart::Border(w) => regions.resize_border = regions.resize_border.max(w),
            }
        }
        regions
    }

    pub(crate) fn set_subscribing(&mut self, path: Option<Vec<usize>>) {
        self.subscribing = path;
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

    /// Add `rect` to the damage: merged with the rectangles it overlaps.
    pub fn mark(&mut self, rect: Rect) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let mut rect = rect;
        while let Some(i) = self.region.iter().position(|r| r.intersects(rect)) {
            rect = rect.union(self.region.swap_remove(i));
        }
        self.region.push(rect);
        if self.region.len() > MAX_RECTS {
            self.merge_cheapest_pair();
        }
    }

    /// Merge the two rectangles whose union adds the least area.
    fn merge_cheapest_pair(&mut self) {
        let area = |r: Rect| r.w * r.h;
        let mut best = (0, 1, f32::INFINITY);
        for i in 0..self.region.len() {
            for j in i + 1..self.region.len() {
                let (a, b) = (self.region[i], self.region[j]);
                let growth = area(a.union(b)) - area(a) - area(b);
                if growth < best.2 {
                    best = (i, j, growth);
                }
            }
        }
        let b = self.region.swap_remove(best.1);
        let a = self.region.swap_remove(best.0);
        self.mark(a.union(b));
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
        self.region.clear();
        self.region.push(Rect::new(0.0, 0.0, w, h));
    }

    /// Take the accumulated region and reset to clean.
    ///
    /// Returns `None` if nothing was marked dirty since the last call.
    #[cfg(test)]
    pub(crate) fn take(&mut self) -> Option<Rect> {
        let rects = self.take_rects();
        rects.into_iter().reduce(Rect::union)
    }

    /// `rect`'s content moved down by `dy` pixels: the runner moves the
    /// pixels already drawn and repaints the uncovered strip, or repaints
    /// all of `rect` when it cannot.
    pub(crate) fn scroll(&mut self, rect: Rect, dy: f32) {
        match self.scrolls.iter_mut().find(|(r, _)| *r == rect) {
            Some((_, total)) => *total += dy,
            None => self.scrolls.push((rect, dy)),
        }
    }

    pub(crate) fn take_scrolls(&mut self) -> Vec<(Rect, f32)> {
        core::mem::take(&mut self.scrolls)
    }

    /// Whether marked damage touches `rect`.
    pub(crate) fn damage_touches(&self, rect: Rect) -> bool {
        self.region.iter().any(|r| r.intersects(rect))
    }

    /// Take the damage as its disjoint rectangles (at most four) and reset.
    pub(crate) fn take_rects(&mut self) -> Vec<Rect> {
        core::mem::take(&mut self.region)
    }
}

impl Default for DirtyRect {
    fn default() -> Self {
        Self::new()
    }
}
