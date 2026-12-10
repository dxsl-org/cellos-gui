// SPDX-License-Identifier: MIT OR Apache-2.0
//! Element checks: unknown or repeated properties, uses of other components,
//! and flex children with their item properties.

use super::emit::{call, chain};
use super::widgets::{self, Call, Widget, FLEX_CHILD};
use super::Lower;
use crate::syntax::ast::{Element, Node};

/// A node with the flex child properties it was given.
pub(super) struct Item {
    pub code: String,
    pub flex: Vec<(&'static super::widgets::PropSpec, String)>,
}

impl Lower<'_> {
    /// Reports bindings the widget does not take, and repeated ones.
    pub(super) fn check_bindings(&mut self, el: &Element, widget: &Widget, in_flex: bool) {
        for (i, b) in el.bindings.iter().enumerate() {
            let name = b.name.text.as_str();
            if el.bindings[..i].iter().any(|e| e.name.text == name) {
                self.error(b.name.span.clone(), format!("`{name}` is set twice"));
                continue;
            }
            let known = widget.props.iter().any(|p| p.name == name)
                || (in_flex && FLEX_CHILD.iter().any(|p| p.name == name));
            if known {
                continue;
            }
            let hint = match widgets::rename_hint(name) {
                Some(new) if widget.props.iter().any(|p| p.name == new) => {
                    format!("; did you mean `{new}`?")
                }
                _ if FLEX_CHILD.iter().any(|p| p.name == name) => {
                    "; flex child properties work inside FlexRow and FlexColumn".into()
                }
                _ => {
                    let names: Vec<&str> = widget.props.iter().map(|p| p.name).collect();
                    if names.is_empty() {
                        format!("; {} takes no properties", widget.name)
                    } else {
                        format!("; it takes {}", names.join(", "))
                    }
                }
            };
            self.error(
                b.name.span.clone(),
                format!("{} has no property `{name}`{hint}", widget.name),
            );
        }
    }
    /// Another component of the file, or an error for an unknown name.
    pub(super) fn component_use(&mut self, el: &Element) -> String {
        let name = &el.name.text;
        if *name == self.current {
            self.error(
                el.name.span.clone(),
                format!("component `{name}` cannot contain itself"),
            );
            return "ui::column![]".into();
        }
        if !self.components.contains(name) {
            let message = match widgets::rename_hint(name) {
                Some(new) => format!("unknown widget `{name}`; did you mean `{new}`?"),
                None if widgets::rust_only(name) => {
                    format!("{name} is not available in .lps; build it in Rust (lipos::widgets)")
                }
                None => format!("unknown widget `{name}`"),
            };
            self.error(el.name.span.clone(), message);
            return "ui::column![]".into();
        }
        if let Some(span) = el
            .bindings
            .first()
            .map(|b| b.name.span.clone())
            .or_else(|| el.handlers.first().map(|h| h.name.span.clone()))
            .or_else(|| el.children.first().map(Node::span))
        {
            self.error(
                span,
                format!("`{name}` is a component: it takes no bindings, handlers or children here; set its fields from Rust"),
            );
        }
        format!("{name}::new()")
    }
}

/// A flex child: `.child(node)`, or `.item(FlexItem..)` with its properties.
pub(super) fn flex_child(item: Item) -> String {
    if item.flex.is_empty() {
        return call(".child", &[item.code]);
    }
    let grow = item.flex.iter().find(|(s, _)| s.name == "grow");
    let base = match grow {
        Some((_, g)) => call("FlexItem::grow", &[item.code.clone(), g.clone()]),
        None => call("FlexItem::fixed", std::slice::from_ref(&item.code)),
    };
    let calls: Vec<String> = item
        .flex
        .iter()
        .filter_map(|(spec, code)| match spec.call {
            Call::Method(m) if !m.is_empty() => {
                Some(call(&format!(".{m}"), std::slice::from_ref(code)))
            }
            _ => None,
        })
        .collect();
    call(".item", &[chain(base, &calls)])
}
