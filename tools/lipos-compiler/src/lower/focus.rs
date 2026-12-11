// SPDX-License-Identifier: MIT OR Apache-2.0
//! `name.focus();`: a named element that takes the keyboard focus gets a
//! `FocusHandle` (`<name>_focus`) when the component calls it.

use crate::syntax::ast::{Component, Element, ExprKind, FnBody, Node, Stmt};

/// Widgets with a `.focus_handle(&h)` builder method.
pub(crate) const FOCUSABLE: &[&str] = &[
    "TextEdit",
    "KeyArea",
    "Button",
    "Checkbox",
    "Slider",
    "Switch",
    "RadioGroup",
    "TabWidget",
];

/// The element names `comp` calls `.focus()` on.
pub(crate) fn focus_targets(comp: &Component) -> Vec<String> {
    let mut out = Vec::new();
    for f in &comp.functions {
        if let FnBody::Action(stmts) = &f.body {
            scan(stmts, &mut out);
        }
    }
    walk(&comp.body, &mut out);
    out
}

fn walk(nodes: &[Node], out: &mut Vec<String>) {
    for node in nodes {
        match node {
            Node::Element(el) => element(el, out),
            Node::For(f) => walk(&f.body, out),
            Node::If(i) => {
                walk(&i.then, out);
                if let Some(o) = &i.otherwise {
                    walk(o, out);
                }
            }
            Node::Slot(_) => {}
        }
    }
}

fn element(el: &Element, out: &mut Vec<String>) {
    for h in &el.handlers {
        scan(&h.body, out);
    }
    walk(&el.children, out);
}

fn scan(stmts: &[Stmt], out: &mut Vec<String>) {
    for s in stmts {
        if let Stmt::If {
            then, otherwise, ..
        } = s
        {
            scan(then, out);
            scan(otherwise, out);
        }
        if let Stmt::Call(e) = s {
            if let ExprKind::MethodCall(obj, f, args) = &e.kind {
                if f.text == "focus" && args.is_empty() && !out.contains(&obj.text) {
                    out.push(obj.text.clone());
                }
            }
        }
    }
}

impl super::Lower<'_> {
    /// The `FocusHandle` variable of named element `name`, if it has one.
    pub(super) fn focus_var(&self, name: &str) -> Option<String> {
        self.focus_vars
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    }
}
