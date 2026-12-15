// SPDX-License-Identifier: MIT OR Apache-2.0
//! The accessibility tree of an `App` (see `crate::access`): built on an
//! adapter's first request, then rebuilt after frames that changed
//! something and sent as the nodes that differ.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};

use super::app_focus::Layer;
use super::App;
use crate::access::{AccessAction, AccessRequest, AccessUpdate, ROOT_ID};
use crate::event::{Event, EventCx};
use crate::layout::Rect;
use crate::node::Node;
use crate::tree::{self, NodePath};

#[path = "access_build.rs"]
mod build;
use build::{Built, Target};

/// The tree last sent, while an adapter is active.
#[derive(Default)]
pub(super) struct AccessState {
    sent: Option<Built>,
    /// A frame rendered or the focus moved since the tree was built.
    pub(super) stale: bool,
    /// The window's name, the root's label.
    name: alloc::string::String,
}

impl AccessState {
    /// An adapter is active: changes are worth tracking.
    pub(super) fn tracks(&self) -> bool {
        self.sent.is_some()
    }
}

impl App {
    /// The whole accessibility tree, for an adapter that just became active
    /// (and asks again whenever it needs the full tree). From now on
    /// [`access_update`](Self::access_update) reports what changes.
    pub fn access_tree(&mut self) -> AccessUpdate {
        let built = self.build_access();
        let update = AccessUpdate {
            nodes: built.entries(),
            root: ROOT_ID,
            focus: built.focus,
        };
        self.access.sent = Some(built);
        self.access.stale = false;
        update
    }

    /// What changed in the accessibility tree since the last tree or update:
    /// `None` while no adapter is active (nothing is built then) or when
    /// nothing changed. Call it after each frame.
    pub fn access_update(&mut self) -> Option<AccessUpdate> {
        if !self.access.stale {
            return None;
        }
        let old = self.access.sent.take()?;
        let built = self.build_access();
        self.access.stale = false;
        let nodes = built.changed_since(&old);
        let focus = built.focus;
        self.access.sent = Some(built);
        (!nodes.is_empty() || focus != old.focus).then_some(AccessUpdate {
            nodes,
            root: ROOT_ID,
            focus,
        })
    }

    /// The adapter went away: drop the tree until it asks again.
    pub fn access_deactivate(&mut self) {
        self.access.sent = None;
        self.access.stale = false;
    }

    /// The window's name for assistive technology (its title): the root's
    /// label. Sent with the next update while an adapter is active.
    pub fn set_access_name(&mut self, name: impl Into<alloc::string::String>) {
        self.access.name = name.into();
        self.access.stale = true;
    }

    /// Do what assistive technology asked of node `id`. Returns `false` when
    /// no adapter is active, the node is gone or a modal overlay above it
    /// blocks it (a dialog takes all input, from readers too). Focus moves
    /// only within the layer that holds it.
    pub fn access_action(&mut self, id: u64, action: AccessAction) -> bool {
        let Some(target) = self.access.sent.as_ref().and_then(|t| t.target(id)) else {
            return false;
        };
        let Target { layer, path, part } = target.clone();
        let first_above = match layer {
            Layer::Root => 0,
            Layer::Overlay(i) => i + 1,
        };
        if self.overlays.iter().skip(first_above).any(|o| o.blocking) {
            return false;
        }
        self.access.stale = true;
        match action {
            AccessAction::Focus => {
                let focusable = part.is_none()
                    && layer == self.focus.layer
                    && self.focus_list().any(|p| *p == path);
                if focusable {
                    self.move_focus(Some(path));
                }
                focusable
            }
            AccessAction::ScrollIntoView => self.reveal(layer, &path, part.map(|p| p.1)),
            action => {
                let click = action == AccessAction::Click && part.is_none();
                let part = part.map(|p| p.0);
                let event = Event::Access(AccessRequest { action, part });
                let done = self.with_node(layer, &path, |node, cx| {
                    node.event(&event, cx)
                        || (click
                            && node
                                .activate(cx)
                                .then(|| cx.repaint(node.bounds()))
                                .is_some())
                });
                done.unwrap_or(false)
            }
        }
    }

    fn build_access(&self) -> Built {
        let mut layers: Vec<(Layer, &dyn Node)> = Vec::with_capacity(1 + self.overlays.len());
        layers.push((Layer::Root, &*self.root));
        for (i, entry) in self.overlays.iter().enumerate() {
            layers.push((Layer::Overlay(i), &*entry.widget));
        }
        let focus = self
            .focus
            .current
            .as_ref()
            .map(|path| (self.focus.layer, path.as_slice()));
        let (w, h) = self.logical_size();
        let window = Rect::new(0.0, 0.0, w, h);
        build::build(&layers, focus, (window, &self.access.name), self.scale)
    }

    /// Run `f` on the node at `path` in `layer`, with a context reporting
    /// repaints where it is drawn.
    fn with_node<R>(
        &mut self,
        layer: Layer,
        path: &[usize],
        f: impl FnOnce(&mut dyn Node, &EventCx<'_>) -> R,
    ) -> Option<R> {
        let top: &mut dyn Node = match layer {
            Layer::Root => &mut *self.root,
            Layer::Overlay(i) => &mut *self.overlays.get_mut(i)?.widget,
        };
        let region = tree::region_at(top, path, &self.dirty_region);
        let (actions, platform) = (Rc::clone(&self.action_queue), Rc::clone(&self.platform));
        let cx = EventCx::new(&region, &actions).with_platform(&*platform);
        Some(f(tree::node_at_mut(top, path)?, &cx))
    }

    /// Offer `part` of the node at `path` (or all of it) to its ancestors,
    /// nearest first. Past a scroller that shows it, the outer ones are
    /// offered that scroller, so nested scrollers all scroll. `true` once
    /// one of them took it.
    fn reveal(&mut self, layer: Layer, path: &NodePath, part: Option<Rect>) -> bool {
        let Some(bounds) = self.with_node(layer, path, |node, _| node.bounds()) else {
            return false;
        };
        let mut area = part.unwrap_or(bounds);
        let mut shown = false;
        for depth in (0..path.len()).rev() {
            let took = self.with_node(layer, &path[..depth], |n, cx| {
                n.reveal(area, cx).then(|| n.bounds())
            });
            if let Some(Some(scroller)) = took {
                shown = true;
                area = scroller;
            }
        }
        shown
    }
}
