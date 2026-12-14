// SPDX-License-Identifier: MIT OR Apache-2.0
use accesskit::{Action, ActionData, ActionRequest, NodeId, Role, Toggled, TreeId};
use lipos::access::{AccessAction, AccessEntry, AccessNode, AccessRole, AccessUpdate, ROOT_ID};
use lipos::layout::Rect;

use super::{action, tree_update};

fn entry(id: u64, node: AccessNode, children: Vec<u64>) -> AccessEntry {
    AccessEntry { id, node, children }
}

#[test]
fn access_update_converts_roles() {
    let mut field = AccessNode::new(AccessRole::TextInput, "");
    field.value = Some(String::from("hunter2"));
    field.protected = true;
    field.editable = true;
    field.focusable = true;
    let mut check = AccessNode::new(AccessRole::CheckBox, "Notify");
    check.checked = Some(true);
    check.clickable = true;
    check.bounds = Rect::new(10.0, 20.0, 30.0, 40.0);
    let mut item = AccessNode::new(AccessRole::MenuItem, "Wrap");
    item.checked = Some(false);
    item.clickable = true;
    item.disabled = true;
    let update = AccessUpdate {
        nodes: vec![
            entry(
                ROOT_ID,
                AccessNode::new(AccessRole::Window, "Chat"),
                vec![2, 3, 4, 5],
            ),
            entry(2, field, vec![]),
            entry(3, check, vec![]),
            entry(4, AccessNode::new(AccessRole::Label, "Hello"), vec![]),
            entry(5, item, vec![]),
        ],
        root: ROOT_ID,
        focus: 2,
    };
    let tree = tree_update(update, true);
    assert_eq!(tree.tree.as_ref().map(|t| t.root), Some(NodeId(ROOT_ID)));
    assert_eq!((tree.tree_id, tree.focus), (TreeId::ROOT, NodeId(2)));
    let node = |id: u64| &tree.nodes.iter().find(|(n, _)| *n == NodeId(id)).unwrap().1;

    let root = node(ROOT_ID);
    assert_eq!((root.role(), root.label()), (Role::Window, Some("Chat")));
    assert_eq!(
        root.children(),
        [NodeId(2), NodeId(3), NodeId(4), NodeId(5)]
    );

    let field = node(2);
    assert_eq!(field.role(), Role::PasswordInput);
    assert_eq!(field.value(), None, "a password never leaves the field");
    assert!(field.supports_action(Action::SetValue) && field.supports_action(Action::Focus));

    let check = node(3);
    assert_eq!(
        (check.role(), check.label()),
        (Role::CheckBox, Some("Notify"))
    );
    assert_eq!(check.toggled(), Some(Toggled::True));
    assert!(check.supports_action(Action::Click));
    let b = check.bounds().unwrap();
    assert_eq!((b.x0, b.y0, b.x1, b.y1), (10.0, 20.0, 40.0, 60.0));

    let label = node(4);
    assert_eq!((label.role(), label.value()), (Role::Label, Some("Hello")));

    let item = node(5);
    assert_eq!(item.role(), Role::MenuItemCheckBox);
    assert!(item.is_disabled() && !item.supports_action(Action::Click));
}

#[test]
fn incremental_updates_leave_the_tree_info_out() {
    let update = AccessUpdate {
        nodes: vec![entry(7, AccessNode::new(AccessRole::Label, "x"), vec![])],
        root: ROOT_ID,
        focus: ROOT_ID,
    };
    assert!(tree_update(update, false).tree.is_none());
}

#[test]
fn requests_become_lipos_actions() {
    let request = |action, data| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(9),
        data,
    };
    assert_eq!(
        action(&request(Action::Click, None)),
        Some(AccessAction::Click)
    );
    let text = Some(ActionData::Value("hi".into()));
    assert_eq!(
        action(&request(Action::SetValue, text)),
        Some(AccessAction::SetValue(String::from("hi")))
    );
    assert_eq!(action(&request(Action::SetValue, None)), None, "no value");
    assert_eq!(action(&request(Action::Expand, None)), None);
}
