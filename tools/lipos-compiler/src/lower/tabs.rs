// SPDX-License-Identifier: MIT OR Apache-2.0
//! `TabWidget { Tab { title: ..; page } .. }`: each `Tab` becomes a
//! `.tab(title, page)` call.

use super::widgets::{Kind, Slot};
use super::Lower;
use crate::syntax::ast::{Element, Node};

impl Lower<'_> {
    pub(super) fn tabs(&mut self, el: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        for node in &el.children {
            let Node::Element(tab) = node else {
                self.error(
                    node.span(),
                    "a `TabWidget` holds `Tab { title: ..; .. }` elements, written out one by one",
                );
                continue;
            };
            if tab.name.text != "Tab" {
                self.error(
                    tab.name.span.clone(),
                    format!(
                        "a `TabWidget` holds `Tab {{ title: ..; .. }}` elements, not `{}`: put it \
                         inside a `Tab`",
                        tab.name.text
                    ),
                );
                continue;
            }
            if let Some(h) = tab.handlers.first() {
                self.error(
                    h.name.span.clone(),
                    "a `Tab` takes no handlers; the `TabWidget` has `changed`",
                );
            }
            let mut title = None;
            for b in &tab.bindings {
                if b.name.text == "title" {
                    title = self.slot(b, Slot::Value(Kind::Str));
                } else {
                    self.error(
                        b.name.span.clone(),
                        format!("`Tab` has no property `{}`; it takes title", b.name.text),
                    );
                }
            }
            if !tab.bindings.iter().any(|b| b.name.text == "title") {
                self.error(tab.name.span.clone(), "Tab needs `title`");
            }
            if tab.children.is_empty() {
                self.error(tab.name.span.clone(), "Tab needs a child: the page");
                continue;
            }
            let page = self.scoped(&tab.children);
            calls.push(super::emit::call(
                ".tab",
                &[title.unwrap_or_default(), page],
            ));
        }
        calls
    }
}
