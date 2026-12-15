// SPDX-License-Identifier: MIT OR Apache-2.0
//! Keyboard focus for `App`: one owner, named by a tree path.
//!
//! Focus lives in one layer, the topmost blocking overlay or else the root
//! tree, so a modal dialog traps it. The focused node is the only receiver of
//! `KeyPress`, `KeyRelease` and `Char`, and gets `Focus`/`Blur` on every change.
//! Paths are re-checked after each layout: a node that left the tree or stopped
//! being focusable loses focus. Root focus is saved while a modal holds it and
//! restored when the modal closes.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};

use super::App;
use crate::event::{Event, EventCx, KeyCode};
use crate::layout::{Point, Rect};
use crate::node::Node;
use crate::tree::{self, NodePath};

/// The tree a focus path starts in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Layer {
    Root,
    Overlay(usize),
}

pub(super) struct FocusState {
    pub(super) layer: Layer,
    /// Focusable nodes of `layer` and their bounds, in tab order.
    list: Vec<(NodePath, Rect)>,
    pub(super) current: Option<NodePath>,
    /// Root focus to restore once no modal holds the focus.
    saved: Option<NodePath>,
}

impl FocusState {
    pub(super) fn new() -> Self {
        Self {
            layer: Layer::Root,
            list: Vec::new(),
            current: None,
            saved: None,
        }
    }

    /// Bounds of the focused node as of the last layout.
    pub(super) fn current_bounds(&self) -> Option<Rect> {
        let current = self.current.as_ref()?;
        self.list.iter().find(|(p, _)| p == current).map(|e| e.1)
    }

    fn listed(&self, path: &NodePath) -> bool {
        self.list.iter().any(|(p, _)| p == path)
    }

    fn step(&self, reverse: bool) -> Option<NodePath> {
        let n = self.list.len();
        if n == 0 {
            return None;
        }
        let at = self
            .current
            .as_ref()
            .and_then(|c| self.list.iter().position(|(p, _)| p == c));
        let next = match (at, reverse) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        Some(self.list[next].0.clone())
    }
}

impl App {
    fn layer_node(&self, layer: Layer) -> Option<&dyn Node> {
        match layer {
            Layer::Root => Some(&*self.root),
            Layer::Overlay(i) => self.overlays.get(i).map(|e| &*e.widget),
        }
    }

    /// Paths of the focusable nodes of the focus layer, in tab order.
    pub(super) fn focus_list(&self) -> impl Iterator<Item = &NodePath> {
        self.focus.list.iter().map(|(p, _)| p)
    }

    /// Run `f` on the node at `path` in the focus layer.
    pub(super) fn with_layer_node<R>(
        &mut self,
        path: &[usize],
        f: impl FnOnce(&mut dyn Node) -> R,
    ) -> Option<R> {
        let layer: &mut dyn Node = match self.focus.layer {
            Layer::Root => &mut *self.root,
            Layer::Overlay(i) => &mut *self.overlays.get_mut(i)?.widget,
        };
        tree::node_at_mut(layer, path).map(f)
    }

    /// The focus layer's tree and the focused node's path in it.
    pub(super) fn focused_path(&self) -> Option<(&dyn Node, &[usize])> {
        let path = self.focus.current.as_deref()?;
        Some((self.layer_node(self.focus.layer)?, path))
    }

    /// Run `f` on the focused node, if it still exists.
    fn with_focused<R>(&mut self, f: impl FnOnce(&mut dyn Node, &EventCx<'_>) -> R) -> Option<R> {
        let path = self.focus.current.as_ref()?;
        // Under a transform, repaints map to where the node is drawn.
        let region = tree::region_at(self.layer_node(self.focus.layer)?, path, &self.dirty_region);
        let actions = Rc::clone(&self.action_queue);
        let platform = Rc::clone(&self.platform);
        let cx = EventCx::new(&region, &actions).with_platform(&*platform);
        let layer: &mut dyn Node = match self.focus.layer {
            Layer::Root => &mut *self.root,
            Layer::Overlay(i) => &mut *self.overlays.get_mut(i)?.widget,
        };
        let node = tree::node_at_mut(layer, path)?;
        Some(f(node, &cx))
    }

    fn send_to_focused(&mut self, ev: &Event) -> bool {
        self.with_focused(|node, cx| node.event(ev, cx))
            .unwrap_or(false)
    }

    /// Move focus within the current layer, sending `Blur` then `Focus`.
    pub(super) fn move_focus(&mut self, next: Option<NodePath>) {
        if self.focus.current == next {
            return;
        }
        // The ring the old node had drawn, if it draws one.
        let old = self
            .focus
            .current_bounds()
            .filter(|_| self.focused_draws_ring());
        self.send_to_focused(&Event::Blur);
        self.focus.current = next;
        self.send_to_focused(&Event::Focus);
        self.repaint_focus(old);
    }

    /// Route a key or character: a menu on top takes it first; Tab moves
    /// focus; anything else goes to the focused node. Enter it ignores
    /// activates it; Escape it ignores closes the topmost overlay.
    pub(super) fn route_key(&mut self, ev: &Event) {
        let menu_on_top = self.overlays.last().is_some_and(|top| top.takes_keys);
        if let (true, Event::Char(c)) = (menu_on_top, ev) {
            if self.eat_char(*c) {
                return;
            }
        }
        if !menu_on_top && self.key_shortcut(ev) {
            return;
        }
        if menu_on_top {
            let platform = alloc::rc::Rc::clone(&self.platform);
            let cx = crate::event::EventCx::new(&self.dirty_region, &self.action_queue)
                .with_platform(&*platform);
            let taken = self
                .overlays
                .last_mut()
                .is_some_and(|top| top.widget.event(ev, &cx));
            if taken {
                self.consumed_key(ev);
                return;
            }
        }
        if let Event::KeyPress {
            key: KeyCode::Tab,
            modifiers,
        } = ev
        {
            // Ctrl+Tab is a key for widgets (switching tabs), not focus movement.
            if modifiers.ctrl {
                if !self.send_to_focused(ev) {
                    self.bubble_key(ev);
                }
                return;
            }
            let next = self.focus.step(modifiers.shift);
            self.move_focus(next);
            return;
        }
        if self.send_to_focused(ev) || self.bubble_key(ev) {
            return;
        }
        match ev {
            Event::KeyPress {
                key: KeyCode::Enter,
                ..
            } => {
                let activated = self.with_focused(|node, cx| node.activate(cx));
                let drawn = self
                    .focused_path()
                    .and_then(|(layer, path)| tree::bounds_in_root(layer, path));
                if let (Some(true), Some(bounds)) = (activated, drawn) {
                    self.dirty_region.borrow_mut().mark(bounds);
                }
            }
            Event::KeyPress {
                key: KeyCode::Escape,
                ..
            } if !self.overlays.is_empty() => self.pop_top(),
            _ => {}
        }
    }

    /// Focus the focusable node under a press, or clear focus on empty space.
    /// Presses inside a non-blocking overlay above the focus layer leave focus.
    pub(super) fn focus_at(&mut self, pos: Point) {
        let above = match self.focus.layer {
            Layer::Root => &self.overlays[..],
            Layer::Overlay(i) => self.overlays.get(i + 1..).unwrap_or(&[]),
        };
        if above.iter().any(|o| o.widget.bounds().contains(pos)) {
            return;
        }
        let hit = self
            .layer_node(self.focus.layer)
            .and_then(|node| tree::focusable_at(node, pos));
        self.move_focus(hit);
    }

    /// After layout: pick the focus layer, rebuild its tab order, and drop
    /// focus from nodes that are gone (or restore it after a modal).
    pub(super) fn refresh_focus(&mut self) {
        let layer = match self.overlays.iter().rposition(|o| o.blocking) {
            Some(i) => Layer::Overlay(i),
            None => Layer::Root,
        };
        let mut restore = None;
        if layer != self.focus.layer {
            // The old layer may already be gone (a popped modal); Blur then
            // finds no node, which is fine.
            self.send_to_focused(&Event::Blur);
            let left = self.focus.current.take();
            if self.focus.layer == Layer::Root {
                self.focus.saved = left;
            }
            if layer == Layer::Root {
                restore = self.focus.saved.take();
            }
            self.focus.layer = layer;
        }
        self.focus.list = self
            .layer_node(layer)
            .map(|node| tree::focusables(node, crate::math::Affine::IDENTITY))
            .unwrap_or_default();
        if let Some(current) = &self.focus.current {
            if !self.focus.listed(current) {
                self.focus.current = None;
            }
        }
        if let Some(path) = restore.filter(|p| self.focus.listed(p)) {
            self.move_focus(Some(path));
        }
    }
}

impl App {
    /// After the subtree at `prefix` of the root laid out alone: refresh the
    /// tab order's entries inside it only (their bounds moved; nodes outside
    /// did not). With a modal up, the full refresh.
    pub(super) fn refresh_focus_under(&mut self, prefix: &[usize]) {
        if self.focus.layer != Layer::Root || self.overlays.iter().any(|o| o.blocking) {
            self.refresh_focus();
            return;
        }
        let Some(node) = tree::node_at(&*self.root, prefix) else {
            self.refresh_focus();
            return;
        };
        // A node above it may keep focus from its children (disabled).
        let open = (0..prefix.len()).all(|d| {
            tree::node_at(&*self.root, &prefix[..d]).is_some_and(|n| n.children_focusable())
        });
        let found = if open {
            tree::focusables(node, tree::to_root(&*self.root, prefix))
        } else {
            Vec::new()
        };
        let fresh = found.into_iter().map(|(mut path, rect)| {
            let mut full = prefix.to_vec();
            full.append(&mut path);
            (full, rect)
        });
        // Pre-order = path order: a subtree's entries are one run.
        let list = &mut self.focus.list;
        let start = list.partition_point(|(p, _)| p.as_slice() < prefix);
        let end = start
            + list[start..]
                .iter()
                .take_while(|(p, _)| p.starts_with(prefix))
                .count();
        list.splice(start..end, fresh);
        if let Some(current) = &self.focus.current {
            if !self.focus.listed(current) {
                self.focus.current = None;
            }
        }
    }
}

#[cfg(test)]
#[path = "app_focus_tests.rs"]
mod tests;

impl App {
    /// Offer `ev`, which the focused node did not consume, to its ancestors
    /// from the nearest up; `true` once one takes it.
    fn bubble_key(&mut self, ev: &Event) -> bool {
        let Some(path) = self.focus.current.clone() else {
            return false;
        };
        let Some(layer) = self.layer_node(self.focus.layer) else {
            return false;
        };
        let regions: Vec<_> = (0..path.len())
            .map(|depth| tree::region_at(layer, &path[..depth], &self.dirty_region))
            .collect();
        let actions = Rc::clone(&self.action_queue);
        let platform = Rc::clone(&self.platform);
        let layer: &mut dyn Node = match self.focus.layer {
            Layer::Root => &mut *self.root,
            Layer::Overlay(i) => match self.overlays.get_mut(i) {
                Some(entry) => &mut *entry.widget,
                None => return false,
            },
        };
        (0..path.len()).rev().any(|depth| {
            let cx = EventCx::new(&regions[depth], &actions).with_platform(&*platform);
            tree::node_at_mut(&mut *layer, &path[..depth])
                .is_some_and(|node| node.unhandled_key(ev, &cx))
        })
    }
}

impl App {
    /// The focused node's drawn bounds may move without a layout (a
    /// transform animating): keep the tab list's entry, and the ring, there.
    pub(super) fn follow_focused_bounds(&mut self) {
        let Some((layer, path)) = self.focused_path() else {
            return;
        };
        let Some(live) = tree::bounds_in_root(layer, path) else {
            return;
        };
        let current = self.focus.current.clone();
        let entry = self
            .focus
            .list
            .iter_mut()
            .find(|(p, _)| Some(p) == current.as_ref());
        if let Some(entry) = entry.filter(|e| e.1 != live) {
            let old = core::mem::replace(&mut entry.1, live);
            let old = self.focused_draws_ring().then_some(old);
            self.repaint_focus(old);
        }
    }
}
