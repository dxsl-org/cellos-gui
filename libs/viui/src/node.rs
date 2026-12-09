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
    /// Containers forward pointer events and `cx` to their children. Keys
    /// and characters never travel down the tree: `ViApp` sends them to the
    /// focused node only.
    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool;

    /// Subscribe this node's own `Signal`s to mark `region` dirty when they change.
    ///
    /// Called by `ViApp` after each layout pass for every node in the tree
    /// (children are visited through [`child_mut`](Self::child_mut), never by
    /// this method). The returned handles keep the subscriptions alive; `ViApp`
    /// drops them before the next layout so closures capture fresh bounds.
    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        Vec::new()
    }

    /// Number of child slots.
    ///
    /// Containers override this together with [`child`](Self::child) and
    /// [`child_mut`](Self::child_mut); the tree walks (signal subscriptions,
    /// focus order, focus hit-testing, keyboard routing) see children only
    /// through these. A slot may be empty, and slot `i` must name the same
    /// child between layouts so a focus path stays valid. Hidden children
    /// (an inactive tab) are not exposed.
    fn child_count(&self) -> usize {
        0
    }

    /// Child in slot `index`, if the slot exists and is filled.
    fn child(&self, _index: usize) -> Option<&dyn ViNode> {
        None
    }

    /// Mutable child in slot `index`, if the slot exists and is filled.
    fn child_mut(&mut self, _index: usize) -> Option<&mut dyn ViNode> {
        None
    }

    /// Whether this widget can hold keyboard focus.
    ///
    /// A focused widget receives `Focus`/`Blur`, every `KeyPress`/`KeyRelease`
    /// and `Char`; nothing else does.
    fn is_focusable(&self) -> bool {
        false
    }

    /// Activate the focused widget: Enter that its `event` did not consume.
    ///
    /// Returns `true` if something happened (its bounds are repainted).
    fn activate(&mut self) -> bool {
        false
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
