// SPDX-License-Identifier: MIT
//! `ViNode` trait — the widget interface.
//!
//! - Callbacks live in widget structs as `Box<dyn Fn()>`.
//! - State lives in `Signal<T>` fields; widgets subscribe to mark themselves dirty.
//! - `layout()` returns `Size`; containers recurse into children directly.
//! - `event()` returns `true` to stop propagation; repaint and relayout are
//!   requested through `EventCx`.

extern crate alloc;
use alloc::vec::Vec;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;

/// v2 widget trait — Reactive Signal Tree node.
///
/// All implementations must cache their final `Rect` from `layout()` and
/// return it from `bounds()` — `paint()` and `event()` use it for positioning
/// and hit-testing respectively.
pub trait ViNode: 'static {
    /// Compute layout given available space; store the result as cached bounds.
    ///
    /// `constraints.origin` is the top-left of the assigned slot.
    /// Returns the actual size consumed (≤ `constraints.max`).
    fn layout(
        &mut self,
        constraints: Constraints,
        font: &mut crate::font_context::FontContext,
    ) -> Size;

    /// Cached bounds from the last `layout()` call. Returns `Rect::ZERO` before
    /// first layout.
    fn bounds(&self) -> Rect;

    /// Paint into `cx` using the cached bounds.
    ///
    /// `cx` carries both the draw surface (`canvas`) and the scalable font
    /// state (`font`). Containers must forward `cx` to children via
    /// `cx.reborrow()` or by passing each child a disjoint sub-borrow.
    fn paint(&self, cx: &mut RenderCtx<'_>);

    /// Handle an input event. Returns `true` to stop it reaching other widgets.
    ///
    /// Consuming implies no repaint: a widget whose look changed calls
    /// `cx.repaint(..)`, one whose size or children changed `cx.relayout()`.
    /// Containers forward `cx` to their children.
    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool;

    /// Subscribe all internal `Signal`s to mark `region` dirty when they change.
    ///
    /// Called by `ViApp` after each layout pass. The returned handles keep
    /// subscriptions alive; `ViApp` stores them and drops them before the next
    /// layout so closures capture fresh bounds. Containers must recurse into
    /// children. Default: returns empty vec (widgets with no Signals).
    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        Vec::new()
    }

    /// Returns true if this widget can receive keyboard focus.
    ///
    /// Leaf interactive widgets (Button, CheckBox, Slider, TextEdit) override
    /// this to return `true`. Containers and decorative widgets leave the default.
    fn is_focusable(&self) -> bool {
        false
    }

    /// Collect screen rects of all focusable descendants (and self, if focusable).
    ///
    /// Called by `ViApp` after each layout pass to build the Tab-order list.
    /// Containers must override to recurse into children. Default: returns `self.bounds()`
    /// when `is_focusable()` is true, otherwise empty.
    fn collect_focusable_bounds(&mut self) -> alloc::vec::Vec<crate::layout::Rect> {
        if self.is_focusable() {
            alloc::vec![self.bounds()]
        } else {
            alloc::vec::Vec::new()
        }
    }

    /// Activate the widget (called when Enter is pressed while this widget is focused).
    ///
    /// Returns `true` if the activation was consumed (triggers layout re-check).
    /// Button: fires `on_click`. CheckBox: toggles state. Default: no-op → false.
    fn activate(&mut self) -> bool {
        false
    }

    /// Walk the tree and activate the widget whose bounds exactly match `target`.
    ///
    /// Default impl handles leaf widgets: if focusable and bounds match, calls
    /// `activate()`. Containers must override to recurse into children.
    fn activate_at(&mut self, target: crate::layout::Rect) -> bool {
        if self.is_focusable() && self.bounds() == target {
            self.activate()
        } else {
            false
        }
    }
}

/// Paint `children` in order, skipping those outside the current clip.
///
/// Widgets paint inside their own bounds, so a child that misses the clip
/// (the damaged region) has nothing to contribute to this frame.
pub fn paint_children<'a>(children: impl Iterator<Item = &'a dyn ViNode>, cx: &mut RenderCtx<'_>) {
    let clip = cx.canvas.clip_rect();
    for child in children {
        if clip.is_none_or(|clip| child.bounds().intersects(clip)) {
            child.paint(cx);
        }
    }
}

/// Deliver `event` to `children` topmost (last) first until one consumes it.
///
/// Events aimed at a point (`Event::press_pos`) skip children whose bounds do
/// not contain it; moves and releases reach every child so hover and press
/// state can end outside the widget.
pub fn event_children<'a>(
    children: impl DoubleEndedIterator<Item = &'a mut dyn ViNode>,
    event: &Event,
    cx: &EventCx<'_>,
) -> bool {
    let target = event.press_pos();
    for child in children.rev() {
        if target.is_some_and(|pos| !child.bounds().contains(pos)) {
            continue;
        }
        if child.event(event, cx) {
            return true;
        }
    }
    false
}

/// Deliver one event to `node` with a throwaway dirty region (tests only).
#[cfg(test)]
pub(crate) fn send(node: &mut (impl ViNode + ?Sized), event: &Event) -> bool {
    let region = DirtyRegion::default();
    node.event(event, &EventCx::new(&region))
}
