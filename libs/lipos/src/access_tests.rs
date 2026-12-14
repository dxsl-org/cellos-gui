// SPDX-License-Identifier: MIT OR Apache-2.0
//! The accessibility tree: what it says, when it is built, what updates
//! carry and what requests do.

extern crate alloc;
use alloc::{boxed::Box, collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use crate::access::{AccessAction, AccessEntry, AccessNode, AccessRole, AccessUpdate};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::prelude::*;
use crate::render_ctx::RenderCtx;
use crate::testing::Harness;
use crate::widgets::{Checkbox, Dialog, TextEdit};

/// The tree as the adapter holds it: every update merged in.
#[derive(Default)]
pub(crate) struct Mirror {
    pub(crate) nodes: BTreeMap<u64, AccessEntry>,
    pub(crate) root: u64,
    pub(crate) focus: u64,
}

impl Mirror {
    pub(crate) fn apply(&mut self, update: AccessUpdate) -> usize {
        let n = update.nodes.len();
        (self.root, self.focus) = (update.root, update.focus);
        for entry in update.nodes {
            self.nodes.insert(entry.id, entry);
        }
        n
    }

    pub(crate) fn find(&self, role: AccessRole, label: &str) -> u64 {
        self.reachable()
            .into_iter()
            .find(|id| {
                let n = &self.nodes[id].node;
                n.role == Some(role) && n.label == label
            })
            .unwrap_or_else(|| panic!("no {role:?} {label:?} in\n{}", self.snapshot()))
    }

    /// Ids reachable from the root (what an adapter keeps).
    pub(crate) fn reachable(&self) -> Vec<u64> {
        let mut out = Vec::new();
        let mut stack = alloc::vec![self.root];
        while let Some(id) = stack.pop() {
            out.push(id);
            stack.extend(self.nodes[&id].children.iter().rev());
        }
        out
    }

    /// One line per node: indentation, role, label and set states.
    pub(crate) fn snapshot(&self) -> String {
        fn line(m: &Mirror, id: u64, depth: usize, out: &mut String) {
            let e = &m.nodes[&id];
            let n = &e.node;
            out.push_str(&format!(
                "{:1$}{2:?} {3:?}",
                "",
                depth * 2,
                n.role.unwrap(),
                n.label
            ));
            let flags = [
                (n.focusable, "focusable"),
                (n.clickable, "clickable"),
                (n.editable, "editable"),
                (n.protected, "protected"),
                (n.modal, "modal"),
            ];
            for (on, name) in flags {
                if on {
                    out.push_str(&format!(" {name}"));
                }
            }
            if let Some(v) = &n.value {
                out.push_str(&format!(" value={v:?}"));
            }
            if let Some(c) = n.checked {
                out.push_str(&format!(" checked={c}"));
            }
            out.push('\n');
            for child in &e.children {
                line(m, *child, depth + 1, out);
            }
        }
        let mut out = String::new();
        line(self, self.root, 0, &mut out);
        out
    }
}

pub(crate) fn activate(h: &mut Harness) -> Mirror {
    h.frame();
    let mut m = Mirror::default();
    m.apply(h.app().access_tree());
    m
}

/// Apply the update after the last frame, if any; the number of nodes it had.
pub(crate) fn sync(h: &mut Harness, m: &mut Mirror) -> usize {
    h.frame();
    h.app().access_update().map_or(0, |u| m.apply(u))
}

#[test]
fn access_tree_snapshot_sample_ui() {
    let text = Signal::new(String::from("hi"));
    let secret = Signal::new(String::from("hunter2"));
    let mut h = Harness::new(
        crate::column![
            Text::new("Chat"),
            Button::new("&Send"),
            Checkbox::new(true).label("Notify"),
            TextEdit::new(&text).placeholder("Message"),
            TextEdit::new(&secret).password(true),
        ],
        (300, 300),
    );
    let m = activate(&mut h);
    assert_eq!(
        m.snapshot(),
        "Window \"\"\n\
         \x20 Label \"Chat\"\n\
         \x20 Button \"Send\" focusable clickable\n\
         \x20 CheckBox \"Notify\" focusable clickable checked=true\n\
         \x20 TextInput \"\" focusable editable value=\"hi\"\n\
         \x20 TextInput \"\" focusable editable protected\n"
    );
}

#[test]
fn text_edit_describes_its_placeholder() {
    let text = Signal::new(String::new());
    let mut h = Harness::new(TextEdit::new(&text).placeholder("Message"), (200, 40));
    let m = activate(&mut h);
    let id = m.nodes[&m.root].children[0];
    assert_eq!(m.nodes[&id].node.placeholder, "Message");
}

/// Counts how often it is described.
struct Probe(Rc<Cell<u32>>, Rect);

impl Node for Probe {
    fn layout(&mut self, c: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.1 = Rect::new(c.origin.x, c.origin.y, c.max.w, 20.0);
        Size::new(c.max.w, 20.0)
    }
    fn bounds(&self) -> Rect {
        self.1
    }
    fn paint(&self, _cx: &mut RenderCtx<'_>) {}
    fn event(&mut self, _e: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }
    fn accessibility(&self, node: &mut AccessNode) {
        self.0.set(self.0.get() + 1);
        *node = AccessNode::new(AccessRole::Label, "probe");
    }
}

#[test]
fn no_tree_built_until_activation() {
    let described = Rc::new(Cell::new(0));
    let mut h = Harness::new(Probe(described.clone(), Rect::ZERO), (100, 40));
    h.frame();
    h.click(10.0, 10.0);
    h.frame();
    assert!(h.app().access_update().is_none());
    assert_eq!(described.get(), 0);
    h.app().access_tree();
    assert_eq!(described.get(), 1);
    // Deactivated: nothing is built again.
    h.app().access_deactivate();
    h.click(10.0, 10.0);
    assert!(h.app().access_update().is_none());
    assert_eq!(described.get(), 1);
}

#[test]
fn only_dirty_nodes_in_update() {
    let status = Signal::new(String::from("Typing"));
    let mut h = Harness::new(
        crate::column![Text::new("Title"), Text::new(&status), Button::new("Send")],
        (200, 120),
    );
    let mut m = activate(&mut h);
    assert_eq!(sync(&mut h, &mut m), 0, "an idle frame sends nothing");
    status.set(String::from("Sent"));
    assert_eq!(sync(&mut h, &mut m), 1);
    m.find(AccessRole::Label, "Sent");
}

#[test]
fn access_click_activates_button() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let mut h = Harness::new(
        Button::new("Go").on_clicked(move || c.set(c.get() + 1)),
        (100, 40),
    );
    let m = activate(&mut h);
    let id = m.find(AccessRole::Button, "Go");
    assert!(h.app().access_action(id, AccessAction::Click));
    assert_eq!(clicks.get(), 1);
    assert!(
        !h.app().access_action(12345, AccessAction::Click),
        "no such node"
    );
}

#[test]
fn access_set_value_updates_text_edit() {
    let text = Signal::new(String::from("old"));
    let mut h = Harness::new(TextEdit::new(&text), (200, 40));
    let mut m = activate(&mut h);
    let id = m.nodes[&m.root].children[0];
    let value = AccessAction::SetValue(String::from("new text"));
    assert!(h.app().access_action(id, value));
    assert_eq!(*text.get(), "new text");
    sync(&mut h, &mut m);
    assert_eq!(m.nodes[&id].node.value.as_deref(), Some("new text"));
}

#[test]
fn access_focus_moves_keyboard_focus() {
    let text = Signal::new(String::new());
    let mut h = Harness::new(
        crate::column![Button::new("A"), TextEdit::new(&text)],
        (200, 80),
    );
    let mut m = activate(&mut h);
    let field = m.nodes[&m.root].children[1];
    assert_eq!(m.focus, m.root);
    assert!(h.app().access_action(field, AccessAction::Focus));
    sync(&mut h, &mut m);
    assert_eq!(m.focus, field);
    h.type_text("x");
    assert_eq!(*text.get(), "x");
}

#[test]
fn bounds_are_window_pixels() {
    let mut h = Harness::with_scale(Button::new("Go"), (200, 80), 2.0);
    let m = activate(&mut h);
    let id = m.find(AccessRole::Button, "Go");
    assert_eq!(
        m.nodes[&m.root].node.bounds,
        Rect::new(0.0, 0.0, 200.0, 80.0)
    );
    let b = m.nodes[&id].node.bounds;
    let mut one = Harness::new(Button::new("Go"), (100, 40));
    let m1 = activate(&mut one);
    let b1 = m1.nodes[&m1.find(AccessRole::Button, "Go")].node.bounds;
    assert_eq!((b.w, b.h), (b1.w * 2.0, b1.h * 2.0));
}

#[test]
fn a_modal_dialog_blocks_requests_below_it() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let mut h = Harness::new(
        Button::new("Send").on_clicked(move || c.set(c.get() + 1)),
        (400, 300),
    );
    h.app().push_modal(Dialog::new("Wait").button("OK", || {}));
    let m = activate(&mut h);
    let send = m.find(AccessRole::Button, "Send");
    assert!(!h.app().access_action(send, AccessAction::Click));
    assert_eq!(clicks.get(), 0);
}

#[test]
fn set_value_keeps_a_one_line_field_on_one_line() {
    let text = Signal::new(String::new());
    let mut h = Harness::new(TextEdit::new(&text), (200, 40));
    let m = activate(&mut h);
    let id = m.nodes[&m.root].children[0];
    let value = AccessAction::SetValue(String::from("a\nb\rc"));
    assert!(h.app().access_action(id, value));
    assert_eq!(*text.get(), "a b c");
}

#[test]
fn the_window_name_is_the_root_label() {
    let mut h = Harness::new(Text::new("x"), (100, 40));
    h.app().set_access_name("Chat");
    let mut m = activate(&mut h);
    assert_eq!(m.nodes[&m.root].node.label, "Chat");
    h.app().set_access_name("Chat (2)");
    assert_eq!(sync(&mut h, &mut m), 1);
    assert_eq!(m.nodes[&m.root].node.label, "Chat (2)");
}

/// Two transparent children its `child_access` gives one key.
struct SameKeys(Vec<Box<dyn Node>>, Rect);

impl Node for SameKeys {
    fn layout(&mut self, c: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let mut y = c.origin.y;
        for child in &mut self.0 {
            let mut cc = c;
            cc.origin.y = y;
            y += child.layout(cc, cx).h;
        }
        self.1 = Rect::new(c.origin.x, c.origin.y, c.max.w, y - c.origin.y);
        Size::new(c.max.w, y - c.origin.y)
    }
    fn bounds(&self) -> Rect {
        self.1
    }
    fn paint(&self, _cx: &mut RenderCtx<'_>) {}
    fn event(&mut self, _e: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }
    fn child_count(&self) -> usize {
        self.0.len()
    }
    fn child(&self, i: usize) -> Option<&dyn Node> {
        self.0.get(i).map(|c| &**c)
    }
    fn child_mut(&mut self, i: usize) -> Option<&mut dyn Node> {
        self.0.get_mut(i).map(|c| &mut **c as &mut dyn Node)
    }
    fn child_access(&self, _i: usize, _node: &mut AccessNode) -> Option<u64> {
        Some(7)
    }
}

#[test]
fn children_with_one_key_still_get_their_own_ids() {
    let column = || -> Box<dyn Node> { Box::new(crate::column![Text::new("a")]) };
    let mut h = Harness::new(
        SameKeys(alloc::vec![column(), column()], Rect::ZERO),
        (100, 80),
    );
    let m = activate(&mut h);
    let ids = m.reachable();
    let unique: alloc::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "{}", m.snapshot());
    assert_eq!(ids.len(), 3, "the window and two labels");
}
