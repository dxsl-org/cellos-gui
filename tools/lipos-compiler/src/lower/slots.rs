// SPDX-License-Identifier: MIT OR Apache-2.0
//! `slot;`: where a component places its user's children, and what its
//! deferred tree builder holds.

use super::{Lower, Named};
use crate::syntax::ast::{Node, Span};

/// Every `slot;` in `body`, with whether it is inside a `for` body.
fn slots(body: &[Node]) -> Vec<(Span, bool)> {
    fn walk(nodes: &[Node], in_for: bool, out: &mut Vec<(Span, bool)>) {
        for node in nodes {
            match node {
                Node::Slot(span) => out.push((span.clone(), in_for)),
                Node::Element(el) => walk(&el.children, in_for, out),
                Node::For(f) => walk(&f.body, true, out),
                Node::If(i) => {
                    walk(&i.then, in_for, out);
                    if let Some(o) = &i.otherwise {
                        walk(o, in_for, out);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(body, false, &mut out);
    out
}

/// Whether a component body has a `slot;`.
pub(crate) fn has_slot(body: &[Node]) -> bool {
    !slots(body).is_empty()
}

/// A second `slot;`, or one inside a `for` body (it would place the same
/// children more than once).
pub(crate) fn slot_errors(body: &[Node]) -> Vec<(Span, String)> {
    let mut errors = Vec::new();
    for (i, (span, in_for)) in slots(body).into_iter().enumerate() {
        if i > 0 {
            errors.push((span, "a component has one `slot;`".to_string()));
        } else if in_for {
            errors.push((
                span,
                "`slot;` cannot be inside `for`: the children would be placed once per item"
                    .to_string(),
            ));
        }
    }
    errors
}

impl Lower<'_> {
    /// Every handle `new()` declares that a deferred tree builder needs:
    /// signals, callbacks, named components and actions.
    pub(super) fn root_handles(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let names = self
            .props
            .iter()
            .map(|p| p.var.clone())
            .chain(self.callbacks.iter().map(|c| c.name.clone()))
            .chain(
                self.named
                    .iter()
                    .filter(|(_, k)| matches!(k, Named::Component(_)))
                    .map(|(n, _)| n.clone()),
            )
            .chain(
                self.funcs
                    .iter()
                    .filter(|f| f.ret.is_none())
                    .map(|f| f.name.clone()),
            )
            .chain(self.focus_vars.iter().map(|(_, v)| v.clone()));
        for name in names {
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }
}
