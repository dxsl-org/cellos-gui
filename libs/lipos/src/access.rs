// SPDX-License-Identifier: MIT OR Apache-2.0
//! Accessibility: what screen readers and other assistive technology see.
//!
//! Each node describes itself in [`Node::accessibility`](crate::node::Node::accessibility);
//! a node that sets no role (and takes no focus) is transparent: its children
//! hang from its nearest described ancestor. The app builds the tree only
//! once an adapter asks for it ([`App::access_tree`](crate::App::access_tree)),
//! then sends just the nodes that changed
//! ([`App::access_update`](crate::App::access_update)). Requests from the
//! assistive technology come back through
//! [`App::access_action`](crate::App::access_action).
//!
//! Ids are stable for as long as the node keeps its place: each one derives
//! from its parent's and its child slot, or the key its parent gives it
//! ([`Node::child_access`](crate::node::Node::child_access)), so a
//! [`MessageList`](crate::widgets::MessageList) row keeps its id while it
//! scrolls through recycled slots.

extern crate alloc;
use alloc::{string::String, vec::Vec};

use crate::layout::Rect;

/// What a node is, for assistive technology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AccessRole {
    /// The window; the root of every tree.
    Window,
    /// A container with a meaning of its own (a document, a toolbar).
    Group,
    /// Pressing it does something.
    Button,
    /// Checked or not, with a label.
    CheckBox,
    /// On or off.
    Switch,
    /// Editable text ([`AccessNode::value`] is the text).
    TextInput,
    /// Static text, its text the label.
    Label,
    /// A paragraph of a document.
    Paragraph,
    /// A heading; [`AccessNode::level`] is its level, 1 to 6.
    Heading,
    /// A code block.
    Code,
    /// A list; its items are [`ListItem`](Self::ListItem)s.
    List,
    /// One item of a list.
    ListItem,
    /// A menu; its items are [`MenuItem`](Self::MenuItem)s.
    Menu,
    /// One command of a menu.
    MenuItem,
    /// A dialog; [`AccessNode::modal`] when it blocks the window.
    Dialog,
    /// A picture; the label is its text alternative.
    Image,
    /// A table; its text is in the label, a row per line.
    Table,
    /// A dividing line.
    Separator,
}

/// One node's description. [`Node::accessibility`](crate::node::Node::accessibility)
/// fills it in; the app sets `bounds` from the node's own and adds focus
/// and scrolling, which every node supports.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct AccessNode {
    /// `None`: transparent, its children belong to its parent.
    pub role: Option<AccessRole>,
    /// What it is called or, for text, what it says.
    pub label: String,
    /// The value of a control (a text field's text); never set when `protected`.
    pub value: Option<String>,
    /// Longer help, read after the label.
    pub description: String,
    /// What an empty text field shows in place of text.
    pub placeholder: String,
    /// Heading level, 1 to 6; 0 for anything else.
    pub level: u8,
    /// Checked (a check box, a switch, a checked menu item).
    pub checked: Option<bool>,
    /// Open or closed (a menu that opens a submenu).
    pub expanded: Option<bool>,
    /// Selected among its siblings.
    pub selected: Option<bool>,
    /// Cannot be used now.
    pub disabled: bool,
    /// Hides its value (a password field).
    pub protected: bool,
    /// Blocks the rest of the window while open (a dialog).
    pub modal: bool,
    /// Text that may span lines.
    pub multiline: bool,
    /// Text that can be read but not changed.
    pub read_only: bool,
    /// Takes the keyboard focus. The app sets it from
    /// [`Node::is_focusable`](crate::node::Node::is_focusable).
    pub focusable: bool,
    /// Answers [`AccessAction::Click`].
    pub clickable: bool,
    /// Answers [`AccessAction::SetValue`].
    pub editable: bool,
    /// Where it is, in the window's pixels. For the node itself the app
    /// fills it in; parts give their own, in the node's coordinates.
    pub bounds: Rect,
    /// Pieces the node draws itself but are separate to a reader (a menu's
    /// items, a document's blocks). Requests for one carry its index as
    /// [`AccessRequest::part`]. Parts have no parts of their own.
    pub parts: Vec<AccessNode>,
}

impl AccessNode {
    /// A description with `role` and `label`, everything else unset.
    pub fn new(role: AccessRole, label: impl Into<String>) -> Self {
        Self {
            role: Some(role),
            label: label.into(),
            ..Self::default()
        }
    }
}

/// What assistive technology asks a node to do.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum AccessAction {
    /// Take the keyboard focus.
    Focus,
    /// Do what a click does.
    Click,
    /// Replace the value (a text field's text).
    SetValue(String),
    /// Scroll its scrolling ancestors until it shows.
    ScrollIntoView,
}

/// An [`AccessAction`] for one node, delivered as
/// [`Event::Access`](crate::event::Event::Access) to that node only.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessRequest {
    /// What to do.
    pub action: AccessAction,
    /// Which of the node's [`parts`](AccessNode::parts), or the node itself.
    pub part: Option<usize>,
}

/// One node of an [`AccessUpdate`].
#[derive(Clone, Debug, PartialEq)]
pub struct AccessEntry {
    /// The node's stable id.
    pub id: u64,
    /// Its description (`parts` moved into `children`).
    pub node: AccessNode,
    /// Its children's ids, in reading order.
    pub children: Vec<u64>,
}

/// Nodes that are new or changed since the last update (every node, for
/// [`App::access_tree`](crate::App::access_tree)). A node missing from the
/// new tree is gone when its parent's `children` stop naming it.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessUpdate {
    /// New and changed nodes.
    pub nodes: Vec<AccessEntry>,
    /// The root's id ([`AccessRole::Window`]).
    pub root: u64,
    /// The node with the keyboard focus, or the root.
    pub focus: u64,
}

/// The root's id.
pub const ROOT_ID: u64 = 1;

/// The id of the child of `parent` at `slot`, or with `key` when its parent
/// gives one; part `index` of a node is `part(parent, index)`.
pub(crate) fn child_id(parent: u64, slot: usize, key: Option<u64>) -> u64 {
    match key {
        Some(key) => mix(parent, 0x4b45_5900, key),
        None => mix(parent, 0x534c_4f54, slot as u64),
    }
}

/// The id of part `index` of node `node`.
pub(crate) fn part_id(node: u64, index: usize) -> u64 {
    mix(node, 0x5041_5254, index as u64)
}

/// The id of overlay layer `index`'s top node.
pub(crate) fn overlay_id(index: usize) -> u64 {
    mix(ROOT_ID, 0x4f56_4552, index as u64)
}

/// A 64-bit mix of `a`, a tag and `b` (SplitMix64 finaliser): deterministic,
/// so ids are the same from one build to the next. Never `ROOT_ID` or 0.
fn mix(a: u64, tag: u64, b: u64) -> u64 {
    let mut z = a
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(tag.rotate_left(32) ^ b);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    if z <= ROOT_ID {
        z + 2
    } else {
        z
    }
}
