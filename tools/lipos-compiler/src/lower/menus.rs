// SPDX-License-Identifier: MIT OR Apache-2.0
//! Menus: `Menu { MenuItem { .. } MenuSeparator { } Menu { title: ..; .. } }`
//! inside a `ContextMenuArea` (with the area's child) or a `MenuBar`. Each
//! `MenuItem` is `.item(..)`, each `MenuSeparator` `.separator()` and each
//! nested `Menu` `.submenu(..)`.

use super::emit::call;
use super::Lower;
use crate::syntax::ast::{Element, Node};

/// Elements that only exist inside a menu.
pub(crate) const MENU_PARTS: &[&str] = &["Menu", "MenuItem", "MenuSeparator"];

const ITEM_PROPS: &[&str] = &["title", "shortcut", "enabled", "checked"];

impl Lower<'_> {
    /// Where a menu part goes, when it is used anywhere else.
    pub(super) fn stray_menu_part(&mut self, el: &Element) {
        let message = match el.name.text.as_str() {
            "Menu" => {
                "a `Menu` goes inside a `ContextMenuArea`, a `MenuBar` or another `Menu`".into()
            }
            other => format!("`{other}` goes inside a `Menu`"),
        };
        self.error(el.name.span.clone(), message);
    }

    /// The entries of `menu`: `.item(..)`, `.separator()`, `.submenu(..)`.
    pub(super) fn menu_entries(&mut self, menu: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        for node in &menu.children {
            let Node::Element(e) = node else {
                self.error(
                    node.span(),
                    "a `Menu` holds `MenuItem`, `MenuSeparator` and `Menu` elements, written out \
                     one by one",
                );
                continue;
            };
            match e.name.text.as_str() {
                "MenuItem" => {
                    for b in &e.bindings {
                        if !ITEM_PROPS.contains(&b.name.text.as_str()) {
                            self.error(
                                b.name.span.clone(),
                                format!(
                                    "`MenuItem` has no property `{}`; it takes {}",
                                    b.name.text,
                                    ITEM_PROPS.join(", ")
                                ),
                            );
                        }
                    }
                    let item = self.element_body(e, false).code;
                    calls.push(call(".item", &[item]));
                }
                "MenuSeparator" => {
                    if !e.bindings.is_empty() || !e.handlers.is_empty() || !e.children.is_empty() {
                        self.error(e.name.span.clone(), "a `MenuSeparator` takes nothing");
                    }
                    calls.push(".separator()".into());
                }
                "Menu" => {
                    if !e.bindings.iter().any(|b| b.name.text == "title") {
                        self.error(e.name.span.clone(), "a submenu needs `title`");
                    }
                    let sub = self.element_body(e, false).code;
                    calls.push(call(".submenu", &[sub]));
                }
                other => self.error(
                    e.name.span.clone(),
                    format!(
                        "a `Menu` holds `MenuItem`, `MenuSeparator` and `Menu` elements, not \
                         `{other}`"
                    ),
                ),
            }
        }
        calls
    }

    /// `ContextMenuArea { Menu { .. } child }`: the child and the menu.
    pub(super) fn context_menu(&mut self, el: &Element) -> [String; 2] {
        let (menus, rest): (Vec<&Node>, Vec<&Node>) = el
            .children
            .iter()
            .partition(|n| matches!(n, Node::Element(e) if e.name.text == "Menu"));
        if menus.len() != 1 {
            self.error(
                el.name.span.clone(),
                "a `ContextMenuArea` holds one `Menu` (its menu) and the area\x27s child",
            );
        }
        if rest.is_empty() {
            self.error(
                el.name.span.clone(),
                "ContextMenuArea needs a child: the area",
            );
        }
        let menu = match menus.first() {
            Some(Node::Element(m)) => self.element_body(m, false).code,
            _ => String::new(),
        };
        let rest: Vec<Node> = rest.into_iter().cloned().collect();
        [self.single(&rest), menu]
    }

    /// `MenuBar { Menu { title: ..; .. } .. }`: the menus, as an array.
    pub(super) fn menu_bar(&mut self, el: &Element) -> String {
        let mut menus = Vec::new();
        for node in &el.children {
            match node {
                Node::Element(m) if m.name.text == "Menu" => {
                    if !m.bindings.iter().any(|b| b.name.text == "title") {
                        self.error(m.name.span.clone(), "a menu of a `MenuBar` needs `title`");
                    }
                    menus.push(self.element_body(m, false).code);
                }
                other => self.error(
                    other.span(),
                    "a `MenuBar` holds `Menu { title: ..; .. }` elements, written out one by one",
                ),
            }
        }
        format!("[{}]", menus.join(", "))
    }
}
