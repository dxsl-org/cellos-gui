// SPDX-License-Identifier: MIT OR Apache-2.0
//! `PopupWindow as menu { content }` inside an element: the element becomes a
//! `ui::PopupAnchor` that opens `content` next to it when `menu.show()` (or
//! `menu.show_at(x, y)`) runs; `menu` is the `PopupHandle`.

use std::borrow::Cow;

use super::emit::call;
use super::handler::capturing;
use super::scope::is_popup;
use super::Lower;
use crate::syntax::ast::{Element, Node};

impl Lower<'_> {
    /// `el` without its `PopupWindow` children, and those children.
    pub(super) fn split_popups<'e>(&self, el: &'e Element) -> (Cow<'e, Element>, Vec<Element>) {
        let popup_child = |n: &Node| matches!(n, Node::Element(c) if is_popup(c));
        if !el.children.iter().any(popup_child) {
            return (Cow::Borrowed(el), Vec::new());
        }
        let mut rest = el.clone();
        let mut popups = Vec::new();
        rest.children.retain(|n| match n {
            Node::Element(c) if is_popup(c) => {
                popups.push(c.clone());
                false
            }
            _ => true,
        });
        (Cow::Owned(rest), popups)
    }

    /// `code` as the anchor of `popups`.
    pub(super) fn with_popups(&mut self, popups: &[Element], code: String) -> String {
        if popups.is_empty() {
            return code;
        }
        let mut calls = Vec::new();
        for p in popups {
            if let Some(b) = p.bindings.first() {
                self.error(b.name.span.clone(), "a PopupWindow takes no properties");
            }
            if let Some(h) = p.handlers.first() {
                self.error(h.name.span.clone(), "a PopupWindow takes no handlers");
            }
            let Some(id) = &p.id else {
                self.error(
                    p.name.span.clone(),
                    "name the PopupWindow (`PopupWindow as menu { .. }`) to open it with \
                     `menu.show()`",
                );
                continue;
            };
            if p.children.is_empty() {
                self.error(
                    p.name.span.clone(),
                    "PopupWindow needs a child: what it shows",
                );
                continue;
            }
            let body = self.scoped(&p.children);
            let captures = self.held_words(&body);
            let content = capturing(&captures, format!("move || {body}"));
            calls.push(call(".popup", &[format!("&{}", id.text), content]));
        }
        super::emit::chain(call("ui::PopupAnchor::new", &[code]), &calls)
    }
}
