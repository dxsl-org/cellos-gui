// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generic walks over a `Node` tree, through `child_count`/`child`/`child_mut`.
//!
//! A node is addressed by its path: the child slot index at each level, from
//! the tree's root (the empty path).

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};

use crate::dirty::DirtyRegion;
use crate::layout::{LayoutCx, Point, Rect};
use crate::math::Affine;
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
    let inner = node
        .child_region(region)
        .unwrap_or_else(|| Rc::clone(region));
    for slot in 0..node.child_count() {
        if let Some(child) = node.child_mut(slot) {
            path.push(slot);
            subscribe_paths(child, &inner, path, out);
            path.pop();
        }
    }
}

/// The region the node at `path` reports to: `root_region`, or a
/// transformed ancestor's.
pub(crate) fn region_at(root: &dyn Node, path: &[usize], root_region: &DirtyRegion) -> DirtyRegion {
    let (mut node, mut region) = (root, Rc::clone(root_region));
    for &slot in path {
        if let Some(inner) = node.child_region(&region) {
            region = inner;
        }
        match node.child(slot) {
            Some(child) => node = child,
            None => break,
        }
    }
    region
}

/// Subscribe every node of the tree, parents before children.
pub(crate) fn subscribe_tree(
    node: &mut dyn Node,
    region: &DirtyRegion,
    out: &mut Vec<SubscriptionHandle>,
) {
    out.extend(node.collect_dirty_handles(Rc::clone(region)));
    let inner = node
        .child_region(region)
        .unwrap_or_else(|| Rc::clone(region));
    for slot in 0..node.child_count() {
        if let Some(child) = node.child_mut(slot) {
            subscribe_tree(child, &inner, out);
        }
    }
}

/// The bounds of the node at `path`, in `root`'s coordinates: through the
/// transforms of its ancestors, the bounding box of where it is drawn.
pub(crate) fn bounds_in_root(root: &dyn Node, path: &[usize]) -> Option<Rect> {
    let node = node_at(root, path)?;
    Some(to_root(root, path).map_rect(node.bounds()))
}

/// How coordinates of the node at `path` map into `root`'s: the product of
/// its ancestors' transforms (identity when none is transformed).
pub(crate) fn to_root(root: &dyn Node, path: &[usize]) -> Affine {
    let (mut node, mut to_root) = (root, Affine::IDENTITY);
    for &slot in path {
        if let Some(t) = node.transform() {
            to_root = to_root.then(t);
        }
        match node.child(slot) {
            Some(child) => node = child,
            None => break,
        }
    }
    to_root
}

/// Every focusable node with its bounds, in tab order (tree pre-order).
/// Bounds are in the root's coordinates (`to_root` maps `node`'s there):
/// under a transformed node, the bounding box of the transformed bounds.
pub(crate) fn focusables(node: &dyn Node, to_root: Affine) -> Vec<(NodePath, Rect)> {
    fn walk(
        node: &dyn Node,
        to_root: Affine,
        path: &mut NodePath,
        out: &mut Vec<(NodePath, Rect)>,
    ) {
        if node.is_focusable() {
            out.push((path.clone(), to_root.map_rect(node.bounds())));
        }
        if !node.children_focusable() {
            return;
        }
        let to_root = node.transform().map_or(to_root, |t| to_root.then(t));
        for slot in 0..node.child_count() {
            if let Some(child) = node.child(slot) {
                path.push(slot);
                walk(child, to_root, path, out);
                path.pop();
            }
        }
    }
    let mut out = Vec::new();
    walk(node, to_root, &mut Vec::new(), &mut out);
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
        // Children of a transformed node are hit where they are drawn.
        let inner = match node.transform() {
            Some(t) => t.invert().map(|inv| inv.map_point(pos)),
            None => Some(pos),
        };
        for slot in (0..children).rev() {
            if let (Some(child), Some(inner)) = (node.child(slot), inner) {
                path.push(slot);
                if walk(child, inner, path) {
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
