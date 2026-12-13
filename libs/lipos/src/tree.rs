// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generic walks over a `Node` tree, through `child_count`/`child`/`child_mut`.
//!
//! A node is addressed by its path: the child slot index at each level, from
//! the tree's root (the empty path).

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};

use crate::dirty::DirtyRegion;
use crate::layout::{LayoutCx, Point, Rect};
use crate::node::Node;
use crate::signal::SubscriptionHandle;

/// Child slot indices from a tree's root to one node.
pub(crate) type NodePath = Vec<usize>;

/// The node at `path` below `node`, if every slot on the way is filled.
pub(crate) fn node_at_mut<'a>(
    mut node: &'a mut dyn Node,
    path: &[usize],
) -> Option<&'a mut dyn Node> {
    for &slot in path {
        node = node.child_mut(slot)?;
    }
    Some(node)
}

/// The node at `path` below `node`, read only.
pub(crate) fn node_at<'a>(mut node: &'a dyn Node, path: &[usize]) -> Option<&'a dyn Node> {
    for &slot in path {
        node = node.child(slot)?;
    }
    Some(node)
}

/// Serve pending in-place layouts (`Node::layout_in_place`) in the tree,
/// appending the path (below `path`) of each node that laid out to `out`.
pub(crate) fn layout_in_place(
    node: &mut dyn Node,
    cx: &mut LayoutCx<'_>,
    path: &mut NodePath,
    out: &mut Vec<NodePath>,
) {
    if node.layout_in_place(cx) {
        out.push(path.clone());
        return;
    }
    for slot in 0..node.child_count() {
        if let Some(child) = node.child_mut(slot) {
            path.push(slot);
            layout_in_place(child, cx, path, out);
            path.pop();
        }
    }
}

/// Subscribe every node of the tree below `path`, keeping each node's
/// handles with its path so a subtree can be subscribed again alone.
pub(crate) fn subscribe_paths(
    node: &mut dyn Node,
    region: &DirtyRegion,
    path: &mut NodePath,
    out: &mut Vec<(NodePath, Vec<SubscriptionHandle>)>,
) {
    region.borrow_mut().set_subscribing(Some(path.clone()));
    let handles = node.collect_dirty_handles(Rc::clone(region));
    region.borrow_mut().set_subscribing(None);
    if !handles.is_empty() {
        out.push((path.clone(), handles));
    }
    for slot in 0..node.child_count() {
        if let Some(child) = node.child_mut(slot) {
            path.push(slot);
            subscribe_paths(child, region, path, out);
            path.pop();
        }
    }
}

/// Subscribe every node of the tree, parents before children.
pub(crate) fn subscribe_tree(
    node: &mut dyn Node,
    region: &DirtyRegion,
    out: &mut Vec<SubscriptionHandle>,
) {
    out.extend(node.collect_dirty_handles(Rc::clone(region)));
    for slot in 0..node.child_count() {
        if let Some(child) = node.child_mut(slot) {
            subscribe_tree(child, region, out);
        }
    }
}

/// Every focusable node with its bounds, in tab order (tree pre-order).
pub(crate) fn focusables(node: &dyn Node) -> Vec<(NodePath, Rect)> {
    fn walk(node: &dyn Node, path: &mut NodePath, out: &mut Vec<(NodePath, Rect)>) {
        if node.is_focusable() {
            out.push((path.clone(), node.bounds()));
        }
        if !node.children_focusable() {
            return;
        }
        for slot in 0..node.child_count() {
            if let Some(child) = node.child(slot) {
                path.push(slot);
                walk(child, path, out);
                path.pop();
            }
        }
    }
    let mut out = Vec::new();
    walk(node, &mut Vec::new(), &mut out);
    out
}

/// The innermost focusable node under `pos`, the topmost (last) sibling
/// winning. A node's bounds limit its subtree: content scrolled out of a
/// `ScrollArea` cannot be hit.
pub(crate) fn focusable_at(node: &dyn Node, pos: Point) -> Option<NodePath> {
    fn walk(node: &dyn Node, pos: Point, path: &mut NodePath) -> bool {
        if !node.bounds().contains(pos) {
            return false;
        }
        let children = if node.children_focusable() {
            node.child_count()
        } else {
            0
        };
        for slot in (0..children).rev() {
            if let Some(child) = node.child(slot) {
                path.push(slot);
                if walk(child, pos, path) {
                    return true;
                }
                path.pop();
            }
        }
        node.is_focusable()
    }
    let mut path = Vec::new();
    walk(node, pos, &mut path).then_some(path)
}

/// The largest [`Node::paint_overflow`] in the tree below and including `node`.
pub(crate) fn paint_overflow(node: &dyn Node) -> f32 {
    (0..node.child_count())
        .filter_map(|slot| node.child(slot))
        .map(paint_overflow)
        .fold(node.paint_overflow(), f32::max)
}
