// SPDX-License-Identifier: MIT
//! Generic walks over a `ViNode` tree, through `child_count`/`child`/`child_mut`.
//!
//! A node is addressed by its path: the child slot index at each level, from
//! the tree's root (the empty path).

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};

use crate::dirty::DirtyRegion;
use crate::layout::{LayoutCx, Point, Rect};
use crate::node::ViNode;
use crate::signal::SubscriptionHandle;

/// Child slot indices from a tree's root to one node.
pub(crate) type NodePath = Vec<usize>;

/// The node at `path` below `node`, if every slot on the way is filled.
pub(crate) fn node_at_mut<'a>(
    mut node: &'a mut dyn ViNode,
    path: &[usize],
) -> Option<&'a mut dyn ViNode> {
    for &slot in path {
        node = node.child_mut(slot)?;
    }
    Some(node)
}

/// Serve pending in-place layouts (`ViNode::layout_in_place`) in the tree.
pub(crate) fn layout_in_place(node: &mut dyn ViNode, cx: &mut LayoutCx<'_>) {
    if node.layout_in_place(cx) {
        return;
    }
    for slot in 0..node.child_count() {
        if let Some(child) = node.child_mut(slot) {
            layout_in_place(child, cx);
        }
    }
}

/// Subscribe every node of the tree, parents before children.
pub(crate) fn subscribe_tree(
    node: &mut dyn ViNode,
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
pub(crate) fn focusables(node: &dyn ViNode) -> Vec<(NodePath, Rect)> {
    fn walk(node: &dyn ViNode, path: &mut NodePath, out: &mut Vec<(NodePath, Rect)>) {
        if node.is_focusable() {
            out.push((path.clone(), node.bounds()));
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
pub(crate) fn focusable_at(node: &dyn ViNode, pos: Point) -> Option<NodePath> {
    fn walk(node: &dyn ViNode, pos: Point, path: &mut NodePath) -> bool {
        if !node.bounds().contains(pos) {
            return false;
        }
        for slot in (0..node.child_count()).rev() {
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
