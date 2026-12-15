// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Node` trait — the widget interface.
//!
//! - Callbacks live in widget structs as `Box<dyn Fn()>`.
//! - State lives in `Signal<T>` fields; widgets subscribe to mark themselves dirty.
//! - `layout()` returns `Size`; containers recurse into children directly.
//! - `event()` returns `true` to stop propagation; repaint and relayout are
//!   requested through `EventCx`.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};

use crate::event::Event;
use crate::layout::{Constraints, Point, Rect, Size};
use crate::signal::SubscriptionHandle;

pub use crate::dirty::{DirtyRect, DirtyRegion, Measure};
pub use crate::event::EventCx;
pub use crate::layout::LayoutCx;
pub use crate::render_ctx::RenderCtx;

/// Anything that can sit in a container: every widget, or an already boxed one.
pub trait IntoNode {
    /// Box `self` as a type-erased node.
    fn into_node(self) -> Box<dyn Node>;
}

impl<N: Node> IntoNode for N {
    fn into_node(self) -> Box<dyn Node> {
        Box::new(self)
    }
}

impl IntoNode for Box<dyn Node> {
    fn into_node(self) -> Box<dyn Node> {
        self
    }
}

/// v2 widget trait — Reactive Signal Tree node.
///
/// All implementations must cache their final `Rect` from `layout()` and
/// return it from `bounds()` — `paint()` and `event()` use it for positioning
/// and hit-testing respectively.
pub trait Node: 'static {
    /// Place this node in the slot `constraints` describes and cache the result
    /// as its bounds; returns the size taken.
    ///
    /// `constraints.origin` is the screen-space top-left of the slot. A
    /// `max` of `f32::INFINITY` on an axis means unbounded: take the natural
    /// size there (see [`Constraints::fill_w`](crate::layout::Constraints::fill_w)).
    /// The result stays within `min..=max` on bounded axes.
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size;

    /// The size `layout` would return for `constraints`, without placing anything.
    ///
    /// Containers call this to size children before laying each out once.
    /// The default lays the node out at `constraints.origin` and returns the
    /// size, which is fine for leaves: the real `layout` follows and replaces
    /// the cached bounds. Containers override it to measure their children
    /// (never lay them out), so measuring costs one walk, not one per level.
    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.layout(constraints, cx)
    }

    /// Cached bounds from the last `layout()` call. Returns `Rect::ZERO` before
    /// first layout.
    fn bounds(&self) -> Rect;

    /// How this node draws its children: their coordinates (bounds, events)
    /// map into this node's own coordinate space by this transform, as a
    /// [`Transform`](crate::widgets::Transform) does. `None` (the default):
    /// they are in the same space. Hit testing, focus and the focus ring
    /// follow it.
    fn transform(&self) -> Option<crate::math::Affine> {
        None
    }

    /// The region this node's descendants report repaints to, when they are
    /// drawn somewhere else than laid out (a transformed subtree); `None`
    /// (the default): `region`, the one this node got. The app subscribes
    /// descendants with it.
    fn child_region(
        &self,
        _region: &crate::dirty::DirtyRegion,
    ) -> Option<crate::dirty::DirtyRegion> {
        None
    }

    /// How far this node itself paints outside [`bounds`](Self::bounds), in
    /// pixels (a drop shadow); its children answer for themselves.
    fn paint_overflow(&self) -> f32 {
        0.0
    }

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
    /// and characters never travel down the tree: `App` sends them to the
    /// focused node only.
    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool;

    /// Subscribe this node's own `Signal`s to mark `region` dirty when they change.
    ///
    /// Called by `App` after each layout pass for every node in the tree
    /// (children are visited through [`child_mut`](Self::child_mut), never by
    /// this method). The returned handles keep the subscriptions alive; `App`
    /// drops them before the next layout so closures capture fresh bounds.
    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        Vec::new()
    }

    /// Finish a change that moves content inside this node without changing
    /// its size (a scroll): if this node asked for it through
    /// [`EventCx::relayout_in_place`], lay it out again with its last
    /// constraints and return `true`. Nodes that return `false` have their
    /// children asked instead; the rest of the tree keeps its layout.
    fn layout_in_place(&mut self, _cx: &mut LayoutCx<'_>) -> bool {
        false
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
    fn child(&self, _index: usize) -> Option<&dyn Node> {
        None
    }

    /// Mutable child in slot `index`, if the slot exists and is filled.
    fn child_mut(&mut self, _index: usize) -> Option<&mut dyn Node> {
        None
    }

    /// Lay the subtree out again with the constraints of its last layout,
    /// because content inside changed size; `true` if this node kept its
    /// size, so nothing outside it moves (a relayout boundary). `false`
    /// (the default): not a boundary, or its size changed — an ancestor or
    /// the whole tree is laid out instead.
    fn relayout_inside(&mut self, _cx: &mut LayoutCx<'_>) -> bool {
        false
    }

    /// Whether this node paints anything after or around its children (a
    /// border, a clip's rounded corners, a selection or scrim over them): a
    /// scroll inside it then cannot just move the drawn pixels. `true` (the
    /// default) for safety; plain containers return `false`.
    fn paints_over_children(&self) -> bool {
        true
    }

    /// Move this node and everything under it by `d` without laying out
    /// again (a scroll area scrolled): its bounds and any position it keeps.
    /// `false` (the default) when it cannot; the caller then lays the subtree
    /// out again, which also overwrites whatever did move.
    fn translate(&mut self, _d: Point) -> bool {
        false
    }

    /// Read-only text a [`SelectableArea`](crate::widgets::SelectableArea)
    /// around the widget can select; `None` (the default) for widgets
    /// without any. The area does not look inside a widget that has some.
    fn selectable_text(&self) -> Option<&dyn crate::widgets::SelectableText> {
        None
    }

    /// Whether the widget takes no slot in its parent's layout right now: a
    /// flex container gives it no size and no gap. Read live, before layout.
    fn is_collapsed(&self) -> bool {
        false
    }

    /// What kind of control this is, for looks that draw around it (the
    /// focus ring) per kind. Default: [`ControlKind::Other`](crate::theme::ControlKind).
    fn control_kind(&self) -> crate::theme::ControlKind {
        crate::theme::ControlKind::Other
    }

    /// Whether this widget can hold keyboard focus.
    ///
    /// A focused widget receives `Focus`/`Blur`, every `KeyPress`/`KeyRelease`
    /// and `Char`; nothing else does.
    fn is_focusable(&self) -> bool {
        false
    }

    /// While focused: where text is typed (the caret rectangle), so the
    /// system input method can place its window there. `None`: not a text field.
    fn text_input_area(&self) -> Option<Rect> {
        None
    }

    /// Whether this node's [`FocusHandle`](crate::FocusHandle) asked for the
    /// focus since the last call (clears the request).
    fn take_focus_request(&mut self) -> bool {
        false
    }

    /// Whether the app draws the focus ring around this node while it has
    /// the focus (`false` for a region focused only to take shortcuts).
    fn draws_focus_ring(&self) -> bool {
        true
    }

    /// Whether focus may go to this node's children (`false` for a disabled
    /// or non-focusable subtree).
    fn children_focusable(&self) -> bool {
        true
    }

    /// Alt+`key` was pressed: activate this node if `key` is its access key
    /// (the `F` of `&File`) and return `true`. The app asks the nodes of the
    /// focus layer in tab order, after the window's shortcuts.
    fn activate_mnemonic(&mut self, _key: char, _cx: &EventCx<'_>) -> bool {
        false
    }

    /// This node's overlay was closed. It may still be drawn while it fades
    /// out, but takes no input: release what an open overlay holds (a menu
    /// tells its menu bar it closed). The default tells the children.
    fn retired(&mut self) {
        for i in 0..self.child_count() {
            if let Some(child) = self.child_mut(i) {
                child.retired();
            }
        }
    }

    /// Activate the focused widget: Enter that its `event` did not consume,
    /// or an assistive technology's click. `cx` is the event context, for an
    /// action that opens a modal, a popup or a toast.
    ///
    /// Returns `true` if something happened (its bounds are repainted).
    fn activate(&mut self, _cx: &EventCx<'_>) -> bool {
        false
    }

    /// A key the focused widget inside this node did not consume, offered to
    /// its ancestors from the nearest up (Ctrl+Tab switching a `TabWidget`'s
    /// page while a field inside it has the focus). Returns `true` to stop it.
    fn unhandled_key(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    /// Describe this node for assistive technology (see [`crate::access`]).
    /// Called only while an adapter is active, after a frame that changed
    /// something. The default sets no role: the node is transparent and its
    /// children belong to its parent.
    fn accessibility(&self, _node: &mut crate::access::AccessNode) {}

    /// Complete child `index`'s description after it described itself (a
    /// list makes each row a list item), and give that child a key that
    /// names it wherever it sits: its id then follows the key, not the slot.
    fn child_access(&self, _index: usize, _node: &mut crate::access::AccessNode) -> Option<u64> {
        None
    }

    /// Child slots in reading order, when that is not slot order (a list
    /// reusing slots while it scrolls). Every slot listed must exist.
    fn access_order(&self) -> Option<&[usize]> {
        None
    }

    /// Scroll so `area` (in the coordinates of this node's bounds) shows,
    /// for [`AccessAction::ScrollIntoView`](crate::access::AccessAction):
    /// offered to the ancestors of the node to show, nearest first. Returns
    /// `true` once this node scrolled or `area` already shows in it.
    fn reveal(&mut self, _area: Rect, _cx: &EventCx<'_>) -> bool {
        false
    }
}

/// [`Node::translate`] every child of `node`; `false` as soon as one cannot.
pub fn translate_children(node: &mut dyn Node, d: Point) -> bool {
    (0..node.child_count()).all(|i| node.child_mut(i).is_none_or(|c| c.translate(d)))
}

/// Paint `children` in order, skipping those too far from the current clip.
///
/// Widgets paint inside their own bounds, plus at most the tree's largest
/// [`Node::paint_overflow`] (`cx`'s cull margin); a child farther than that
/// from the clip (the damaged region) has nothing to contribute to this frame.
pub fn paint_children<'a>(children: impl Iterator<Item = &'a dyn Node>, cx: &mut RenderCtx<'_>) {
    let m = cx.frame.cull_margin;
    let clip = cx
        .canvas
        .clip_rect()
        .map(|c| Rect::new(c.x - m, c.y - m, c.w + 2.0 * m, c.h + 2.0 * m));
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
    children: impl DoubleEndedIterator<Item = &'a mut dyn Node>,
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
pub(crate) fn send(node: &mut (impl Node + ?Sized), event: &Event) -> bool {
    let region = DirtyRegion::default();
    let actions = crate::overlay::ActionQueue::default();
    node.event(event, &EventCx::new(&region, &actions))
}

/// `measure` or `layout`, for containers that share one sizing routine
/// between the two (`place` = lay out).
pub(crate) trait MeasureOrLayout {
    fn measure_or_layout(
        &mut self,
        place: bool,
        constraints: Constraints,
        cx: &mut LayoutCx<'_>,
    ) -> Size;
}

impl<N: Node + ?Sized> MeasureOrLayout for N {
    fn measure_or_layout(
        &mut self,
        place: bool,
        constraints: Constraints,
        cx: &mut LayoutCx<'_>,
    ) -> Size {
        if place {
            self.layout(constraints, cx)
        } else {
            self.measure(constraints, cx)
        }
    }
}
