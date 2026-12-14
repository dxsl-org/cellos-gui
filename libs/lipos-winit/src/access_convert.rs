// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lipos's accessibility tree and requests in AccessKit's terms.

use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo,
    TreeUpdate,
};
use lipos::access::{AccessAction, AccessNode, AccessRole, AccessUpdate};

/// The Lipos request for an AccessKit one, if Lipos answers it.
pub(crate) fn action(request: &ActionRequest) -> Option<AccessAction> {
    Some(match (request.action, &request.data) {
        (Action::Click, _) => AccessAction::Click,
        (Action::Focus, _) => AccessAction::Focus,
        (Action::ScrollIntoView, _) => AccessAction::ScrollIntoView,
        (Action::SetValue, Some(ActionData::Value(text))) => {
            AccessAction::SetValue(text.to_string())
        }
        _ => return None,
    })
}

/// `update` as AccessKit sees it. `full` adds the tree's description (the
/// first update after activation must have it).
pub(crate) fn tree_update(update: AccessUpdate, full: bool) -> TreeUpdate {
    let nodes = update
        .nodes
        .into_iter()
        .map(|entry| {
            let mut node = node(&entry.node);
            node.set_children(entry.children.into_iter().map(NodeId).collect::<Vec<_>>());
            (NodeId(entry.id), node)
        })
        .collect();
    let tree = full.then(|| {
        let mut tree = TreeInfo::new(NodeId(update.root));
        tree.toolkit_name = Some(String::from("Lipos"));
        tree.toolkit_version = Some(String::from(env!("CARGO_PKG_VERSION")));
        tree
    });
    TreeUpdate {
        nodes,
        tree,
        tree_id: TreeId::ROOT,
        focus: NodeId(update.focus),
    }
}

fn node(n: &AccessNode) -> Node {
    let mut node = Node::new(role(n));
    // A label's text is its value to AccessKit.
    if node.role() == Role::Label {
        node.set_value(n.label.as_str());
    } else if !n.label.is_empty() {
        node.set_label(n.label.as_str());
    }
    if let Some(value) = n.value.as_deref().filter(|_| !n.protected) {
        node.set_value(value);
    }
    if !n.description.is_empty() {
        node.set_description(n.description.as_str());
    }
    if !n.placeholder.is_empty() {
        node.set_placeholder(n.placeholder.as_str());
    }
    if n.level > 0 {
        node.set_level(usize::from(n.level));
    }
    if let Some(checked) = n.checked {
        node.set_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        });
    }
    if let Some(expanded) = n.expanded {
        node.set_expanded(expanded);
    }
    if let Some(selected) = n.selected {
        node.set_selected(selected);
    }
    if n.disabled {
        node.set_disabled();
    }
    if n.modal {
        node.set_modal();
    }
    if n.read_only {
        node.set_read_only();
    }
    let b = n.bounds;
    node.set_bounds(Rect {
        x0: f64::from(b.x),
        y0: f64::from(b.y),
        x1: f64::from(b.x + b.w),
        y1: f64::from(b.y + b.h),
    });
    node.add_action(Action::ScrollIntoView);
    if n.focusable {
        node.add_action(Action::Focus);
    }
    if n.clickable && !n.disabled {
        node.add_action(Action::Click);
    }
    if n.editable {
        node.add_action(Action::SetValue);
    }
    node
}

fn role(n: &AccessNode) -> Role {
    match n.role {
        Some(AccessRole::Window) => Role::Window,
        Some(AccessRole::Group) => Role::Group,
        Some(AccessRole::Button) => Role::Button,
        Some(AccessRole::CheckBox) => Role::CheckBox,
        Some(AccessRole::Switch) => Role::Switch,
        Some(AccessRole::TextInput) if n.protected => Role::PasswordInput,
        Some(AccessRole::TextInput) if n.multiline => Role::MultilineTextInput,
        Some(AccessRole::TextInput) => Role::TextInput,
        Some(AccessRole::Label) => Role::Label,
        // Table text runs row by row in its label: read as a paragraph.
        Some(AccessRole::Paragraph | AccessRole::Table) => Role::Paragraph,
        Some(AccessRole::Heading) => Role::Heading,
        Some(AccessRole::Code) => Role::Code,
        Some(AccessRole::List) => Role::List,
        Some(AccessRole::ListItem) => Role::ListItem,
        Some(AccessRole::Menu) => Role::Menu,
        Some(AccessRole::MenuItem) if n.checked.is_some() => Role::MenuItemCheckBox,
        Some(AccessRole::MenuItem) => Role::MenuItem,
        Some(AccessRole::Dialog) => Role::Dialog,
        Some(AccessRole::Image) => Role::Image,
        _ => Role::GenericContainer,
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
