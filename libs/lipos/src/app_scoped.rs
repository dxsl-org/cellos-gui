// SPDX-License-Identifier: MIT OR Apache-2.0
//! Work scoped to the part of the tree that changed: subscriptions kept per
//! node path (a subtree laid out alone subscribes again alone), and content
//! that changed size laid out at its nearest relayout boundary instead of
//! the whole tree.

extern crate alloc;
use alloc::vec::Vec;

use super::App;
use crate::layout::{LayoutCx, Rect};
use crate::signal::SubscriptionHandle;
use crate::theme::Theme;
use crate::tree::{self, NodePath};

/// Signal subscriptions of the app's trees.
#[derive(Default)]
pub(super) struct Subscriptions {
    /// The root tree's, by the node that made them.
    root: Vec<(NodePath, Vec<SubscriptionHandle>)>,
    overlays: Vec<SubscriptionHandle>,
}

impl App {
    /// Rebuild every subscription (after a full layout), so closures capture
    /// the bounds of the latest layout.
    pub(super) fn resubscribe(&mut self) {
        self.dirty_region.borrow_mut().clear_clocks();
        self.dirty_region.borrow_mut().clear_chrome_under(&[]);
        let mut subs = Subscriptions::default();
        let region = &self.dirty_region;
        tree::subscribe_paths(&mut *self.root, region, &mut Vec::new(), &mut subs.root);
        for entry in &mut self.overlays {
            tree::subscribe_tree(&mut *entry.widget, region, &mut subs.overlays);
        }
        self.subscriptions = subs;
        self.push_chrome();
    }

    /// Tell the platform where the chrome widgets are, when that changed.
    fn push_chrome(&mut self) {
        let regions = self.dirty_region.borrow().chrome_regions();
        if regions != self.chrome {
            self.platform.set_chrome_regions(&regions);
            self.chrome = regions;
        }
    }

    /// Rebuild the subscriptions of the root subtree at `prefix` only.
    pub(super) fn resubscribe_under(&mut self, prefix: &[usize]) {
        let region = tree::region_at(&*self.root, prefix, &self.dirty_region);
        let Some(node) = tree::node_at_mut(&mut *self.root, prefix) else {
            self.resubscribe();
            return;
        };
        let root = &mut self.subscriptions.root;
        root.retain(|(path, _)| !path.starts_with(prefix));
        self.dirty_region.borrow_mut().clear_chrome_under(prefix);
        let mut path = prefix.to_vec();
        tree::subscribe_paths(node, &region, &mut path, root);
        self.push_chrome();
    }

    /// Lay out, at its nearest relayout boundary, each node at `paths` whose
    /// size changed; repaint, subscribe again and refresh focus there only.
    /// `false` when one has no boundary that kept its size (or an overlay is
    /// up): the caller lays out the whole tree.
    pub(super) fn relayout_boundaries(&mut self, paths: &[NodePath]) -> bool {
        if !self.overlays.is_empty() {
            return false;
        }
        let system_theme = self.palette.theme();
        let theme: &dyn Theme = match &self.theme {
            Some(theme) => &**theme,
            None => &system_theme,
        };
        let mut lcx = LayoutCx::with_theme(&mut self.font_ctx, theme);
        let mut done: Vec<NodePath> = Vec::new();
        for path in paths {
            if done.iter().any(|d| path.starts_with(d)) {
                continue;
            }
            let boundary = (0..=path.len()).rev().find(|&depth| {
                tree::node_at_mut(&mut *self.root, &path[..depth])
                    .is_some_and(|node| node.relayout_inside(&mut lcx))
            });
            match boundary {
                Some(depth) => done.push(path[..depth].to_vec()),
                None => return false,
            }
        }
        let reach = self.cull_margin;
        for path in &done {
            if let Some(b) = tree::bounds_in_root(&*self.root, path) {
                let painted = Rect::new(
                    b.x - reach,
                    b.y - reach,
                    b.w + reach * 2.0,
                    b.h + reach * 2.0,
                );
                self.dirty_region.borrow_mut().mark(painted);
            }
            self.resubscribe_under(path);
            self.refresh_focus_under(path);
        }
        true
    }

    /// Repaint `rect`, whose content moved down by `dy`: by moving its
    /// pixels and repainting the uncovered strip when nothing else in it
    /// changed, nothing is drawn over it and the move is on whole physical
    /// pixels; else all of it.
    pub(super) fn blit_or_repaint(&mut self, rect: Rect, dy: f32) {
        let scale = self.scale;
        let (w, h) = self.logical_size();
        let Some(rect) = rect.intersect(&Rect::new(0.0, 0.0, w, h)) else {
            return;
        };
        let whole = |v: f32| v.is_finite() && v == libm::roundf(v);
        let physical = Rect::new(
            rect.x * scale,
            rect.y * scale,
            rect.w * scale,
            rect.h * scale,
        );
        let can = dy != 0.0
            && dy.abs() < rect.h
            && [physical.x, physical.y, physical.w, physical.h, dy * scale]
                .into_iter()
                .all(whole)
            && !self.dirty_region.borrow().damage_touches(rect)
            && self.only_scroll_content_in(rect);
        let mut moved = false;
        if can {
            self.renderer.render(Some(physical), &mut |canvas| {
                moved = canvas.scroll_rect(physical, dy * scale);
            });
        }
        let repaint = if !moved {
            rect
        } else if dy > 0.0 {
            Rect::new(rect.x, rect.y, rect.w, dy)
        } else {
            Rect::new(rect.x, rect.y + rect.h + dy, rect.w, -dy)
        };
        self.dirty_region.borrow_mut().mark(repaint);
    }

    /// Whether everything drawn in `rect` belongs to the content of a scroll
    /// area that moved in place this tick: no ancestor paints over its
    /// children, no later sibling on the way reaches into `rect`, and no
    /// overlay or toast does.
    fn only_scroll_content_in(&self, rect: Rect) -> bool {
        let reach = self.cull_margin;
        let grown = |b: Rect| {
            Rect::new(
                b.x - reach,
                b.y - reach,
                b.w + reach * 2.0,
                b.h + reach * 2.0,
            )
        };
        let covered = self
            .overlays
            .iter()
            .any(|o| grown(o.widget.bounds()).intersects(rect))
            || self
                .toast_entries
                .iter()
                .any(|t| grown(crate::node::Node::bounds(&t.widget)).intersects(rect));
        if covered {
            return false;
        }
        let Some(path) = self.scrolled_paths.iter().find(|p| {
            tree::node_at(&*self.root, p).is_some_and(|n| {
                let b = n.bounds();
                b.x <= rect.x
                    && b.y <= rect.y
                    && b.x + b.w >= rect.x + rect.w
                    && b.y + b.h >= rect.y + rect.h
            })
        }) else {
            return false;
        };
        let mut node: &dyn crate::node::Node = &*self.root;
        for &slot in path {
            if node.paints_over_children() {
                return false;
            }
            let later = (slot + 1..node.child_count()).filter_map(|i| node.child(i));
            if later
                .into_iter()
                .any(|c| grown(c.bounds()).intersects(rect))
            {
                return false;
            }
            match node.child(slot) {
                Some(child) => node = child,
                None => return false,
            }
        }
        true
    }

    /// Re-measure content whose signal changed (refreshing each probe's
    /// metric caches); content that changed size is laid out at its
    /// relayout boundary, or the whole tree is.
    pub(super) fn remeasure(&mut self) {
        let probes = self.dirty_region.borrow_mut().take_measures();
        let mut paths: Vec<NodePath> = Vec::new();
        let mut anywhere = false;
        for probe in &probes {
            if probe.changed(&mut self.font_ctx) {
                match probe.node_path() {
                    Some(path) => paths.push(path.to_vec()),
                    None => anywhere = true,
                }
            }
        }
        drop(probes);
        if anywhere || (!paths.is_empty() && !self.relayout_boundaries(&paths)) {
            self.layout_dirty = true;
        }
    }
}
