// SPDX-License-Identifier: MIT OR Apache-2.0
//! One build of the accessibility tree: every layer walked once, each node
//! described, transparent ones folded into their parent.

extern crate alloc;
use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec,
    vec::Vec,
};

use super::Layer;
use crate::access::{child_id, overlay_id, part_id, AccessEntry, AccessNode, AccessRole, ROOT_ID};
use crate::layout::Rect;
use crate::math::Affine;
use crate::node::Node;
use crate::tree::NodePath;

/// Where requests for a node go: the node at `path` in `layer`, or one of
/// its parts (`area`: where the part is, in the node's coordinates).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Target {
    pub layer: Layer,
    pub path: NodePath,
    pub part: Option<(usize, Rect)>,
}

struct Item {
    node: AccessNode,
    children: Vec<u64>,
    target: Target,
}

pub(super) struct Built {
    items: BTreeMap<u64, Item>,
    pub focus: u64,
}

impl Built {
    pub(super) fn entries(&self) -> Vec<AccessEntry> {
        self.items.iter().map(entry).collect()
    }

    /// Entries that are new or differ from `old`'s.
    pub(super) fn changed_since(&self, old: &Built) -> Vec<AccessEntry> {
        self.items
            .iter()
            .filter(|(id, item)| {
                old.items
                    .get(id)
                    .is_none_or(|o| o.node != item.node || o.children != item.children)
            })
            .map(entry)
            .collect()
    }

    pub(super) fn target(&self, id: u64) -> Option<&Target> {
        self.items.get(&id).map(|item| &item.target)
    }
}

fn entry((id, item): (&u64, &Item)) -> AccessEntry {
    AccessEntry {
        id: *id,
        node: item.node.clone(),
        children: item.children.clone(),
    }
}

/// Build the tree of `layers` (the root tree, then the overlays bottom up).
/// `focus` is the focused node, `window` the window in layout units and
/// `name` its name; bounds are scaled by `scale` to window pixels.
pub(super) fn build(
    layers: &[(Layer, &dyn Node)],
    focus: Option<(Layer, &[usize])>,
    (window, name): (Rect, &str),
    scale: f32,
) -> Built {
    let mut b = Builder {
        items: BTreeMap::new(),
        layer: Layer::Root,
        focus_at: focus,
        focus: ROOT_ID,
        scale,
    };
    let mut top = Vec::new();
    let mut path = NodePath::new();
    for &(layer, node) in layers {
        b.layer = layer;
        let id = match layer {
            Layer::Root => child_id(ROOT_ID, 0, None),
            Layer::Overlay(i) => overlay_id(i),
        };
        let mut desc = AccessNode::default();
        node.accessibility(&mut desc);
        b.visit(
            node,
            desc,
            id,
            &mut path,
            Affine::IDENTITY,
            &mut top,
            ROOT_ID,
        );
    }
    let mut root = AccessNode::new(AccessRole::Window, name);
    root.bounds = b.scaled(window);
    let target = Target {
        layer: Layer::Root,
        path: NodePath::new(),
        part: None,
    };
    b.items.insert(
        ROOT_ID,
        Item {
            node: root,
            children: top,
            target,
        },
    );
    Built {
        items: b.items,
        focus: b.focus,
    }
}

struct Builder<'f> {
    items: BTreeMap<u64, Item>,
    layer: Layer,
    focus_at: Option<(Layer, &'f [usize])>,
    focus: u64,
    scale: f32,
}

impl Builder<'_> {
    fn scaled(&self, r: Rect) -> Rect {
        let s = self.scale;
        Rect::new(r.x * s, r.y * s, r.w * s, r.h * s)
    }

    fn target(&self, path: &NodePath, part: Option<(usize, Rect)>) -> Target {
        Target {
            layer: self.layer,
            path: path.clone(),
            part,
        }
    }

    /// Add the node at `path`, described by `desc`, with id `id`, to `out`
    /// (or, when transparent, its described descendants). `owner` is the
    /// nearest described ancestor, which takes the focus of a transparent node.
    #[allow(clippy::too_many_arguments)]
    fn visit(
        &mut self,
        node: &dyn Node,
        mut desc: AccessNode,
        id: u64,
        path: &mut NodePath,
        to_root: Affine,
        out: &mut Vec<u64>,
        owner: u64,
    ) {
        let focused = self.focus_at == Some((self.layer, path.as_slice()));
        desc.focusable = node.is_focusable();
        if desc.role.is_none() && !desc.focusable {
            if focused {
                self.focus = owner;
            }
            self.children(node, id, path, to_root, out, owner);
            return;
        }
        desc.role.get_or_insert(AccessRole::Group);
        desc.bounds = self.scaled(to_root.map_rect(node.bounds()));
        let mut kids = Vec::new();
        for (i, mut part) in core::mem::take(&mut desc.parts).into_iter().enumerate() {
            part.parts.clear();
            part.focusable = false;
            let area = part.bounds;
            part.bounds = self.scaled(to_root.map_rect(area));
            let pid = part_id(id, i);
            kids.push(pid);
            let target = self.target(path, Some((i, area)));
            self.items.insert(
                pid,
                Item {
                    node: part,
                    children: vec![],
                    target,
                },
            );
        }
        self.children(node, id, path, to_root, &mut kids, id);
        if focused {
            self.focus = id;
        }
        out.push(id);
        let target = self.target(path, None);
        self.items.insert(
            id,
            Item {
                node: desc,
                children: kids,
                target,
            },
        );
    }

    fn children(
        &mut self,
        node: &dyn Node,
        id: u64,
        path: &mut NodePath,
        to_root: Affine,
        out: &mut Vec<u64>,
        owner: u64,
    ) {
        let inner = node.transform().map_or(to_root, |t| to_root.then(t));
        let all: Vec<usize>;
        let slots = match node.access_order() {
            Some(order) => order,
            None => {
                all = (0..node.child_count()).collect();
                &all
            }
        };
        let mut keys = BTreeSet::new();
        for &slot in slots {
            let Some(child) = node.child(slot) else {
                continue;
            };
            if child.is_collapsed() {
                continue;
            }
            let mut desc = AccessNode::default();
            child.accessibility(&mut desc);
            // Two children with one key: the second goes by its slot.
            let key = node
                .child_access(slot, &mut desc)
                .filter(|k| keys.insert(*k));
            let cid = child_id(id, slot, key);
            path.push(slot);
            self.visit(child, desc, cid, path, inner, out, owner);
            path.pop();
        }
    }
}
