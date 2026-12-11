// SPDX-License-Identifier: MIT OR Apache-2.0
//! Elements, `if` and `for` → builder expressions. Each element is one
//! builder call (see the widget table), so the output is what a person would
//! write with the Rust builder.

use super::element_checks::{flex_child, Item};
use super::emit::{block, call, chain, stack};
use super::widgets::{self, Call, Children, Kind, Slot, FLEX_CHILD};
use super::Lower;
use crate::syntax::ast::{Binding, Element, ExprKind, If, Node};

/// What `ui::column![..]` / `ui::row![..]` expand to, spelled out for children
/// built in steps.
const COLUMN: &str = "ui::FlexBox::column().hug()";
const ROW: &str = "ui::FlexBox::row().hug()";

fn with_children(hug: &str, children: String) -> String {
    chain(hug.to_string(), &[call(".with_children", &[children])])
}

impl Lower<'_> {
    /// One node for a list of them: several are stacked in a column.
    pub fn single(&mut self, nodes: &[Node]) -> String {
        self.single_item(nodes, false).code
    }

    pub(super) fn single_item(&mut self, nodes: &[Node], in_flex: bool) -> Item {
        match nodes {
            [only] => self.node(only, in_flex),
            many => Item {
                code: self.stack("ui::column![", COLUMN, many),
                flex: Vec::new(),
            },
        }
    }

    fn node(&mut self, node: &Node, in_flex: bool) -> Item {
        let code = match node {
            Node::Element(el) => return self.element(el, in_flex),
            Node::If(i) => return self.if_node(i, in_flex),
            Node::For(f) if self.is_dynamic(f) => {
                let repeat = self.repeat_call(f);
                chain(COLUMN.to_string(), &[repeat])
            }
            Node::For(_) | Node::Slot(_) => {
                let items = self.spread(node).unwrap_or_default();
                with_children(COLUMN, items)
            }
        };
        Item {
            code,
            flex: Vec::new(),
        }
    }

    /// The children a `for` or `slot;` stands for, as an iterator of nodes;
    /// `None` for a node that is one child.
    pub(super) fn spread(&mut self, node: &Node) -> Option<String> {
        match node {
            Node::For(f) => Some(self.for_iter(f)),
            Node::Slot(span) => {
                if !self.slotted {
                    self.error(span.clone(), "`slot;` belongs in a component's own tree");
                }
                Some("__lipos_slot".into())
            }
            _ => None,
        }
    }

    /// `macro![children]`; with a `for` or `slot;` among them,
    /// `hug.with_children(vec)` built in steps, or, with a `for` over a list
    /// property, `hug.child(..).repeat(..)`.
    fn stack(&mut self, open: &str, hug: &str, nodes: &[Node]) -> String {
        if nodes
            .iter()
            .any(|n| matches!(n, Node::For(f) if self.is_dynamic(f)))
        {
            let mut calls = Vec::new();
            for node in nodes {
                calls.push(match node {
                    Node::For(f) if self.is_dynamic(f) => self.repeat_call(f),
                    Node::For(_) | Node::Slot(_) => {
                        let items = self.spread(node).unwrap_or_default();
                        call(".with_children", &[items])
                    }
                    other => call(".child", &[self.node(other, false).code]),
                });
            }
            return chain(hug.to_string(), &calls);
        }
        if !nodes
            .iter()
            .any(|n| matches!(n, Node::For(_) | Node::Slot(_)))
        {
            let items: Vec<String> = nodes.iter().map(|n| self.node(n, false).code).collect();
            return stack(open, &items);
        }
        with_children(hug, self.children_vec(nodes))
    }

    /// A block building `Vec<Box<dyn Node>>` of `nodes`, `for` and `slot;`
    /// spread in place (a `for` over a list property is one column of rows).
    pub(super) fn children_vec(&mut self, nodes: &[Node]) -> String {
        let mut lines = vec!["let mut children: Vec<Box<dyn Node>> = Vec::new();".to_string()];
        for node in nodes {
            let dynamic = matches!(node, Node::For(f) if self.is_dynamic(f));
            match self.spread(node).filter(|_| !dynamic) {
                Some(items) => lines.push(format!("children.extend({items});")),
                None => lines.push(format!(
                    "children.push({}.into_node());",
                    self.node(node, false).code
                )),
            }
        }
        lines.push("children".into());
        block(&lines)
    }

    /// `When::new(cond, then).otherwise(..)`. In a flex box, the branches'
    /// flex child properties (`grow`…) become the `When`'s: they must agree,
    /// since the box sizes one item whichever branch shows.
    fn if_node(&mut self, i: &If, in_flex: bool) -> Item {
        let cond = self
            .reactive(&i.cond, Kind::Bool, false)
            .unwrap_or_else(|| "false".into());
        let then = self.scoped_item(&i.then, in_flex);
        let mut calls = Vec::new();
        if let Some(otherwise) = &i.otherwise {
            let other = self.scoped_item(otherwise, in_flex);
            let key = |it: &Item| -> Vec<(&str, String)> {
                it.flex.iter().map(|(s, c)| (s.name, c.clone())).collect()
            };
            if key(&then) != key(&other) {
                self.error(
                    i.span.clone(),
                    "the branches of this `if` set different flex child properties (`grow`, \
                     `align_self`…); the box sizes one item whichever branch shows, so give \
                     every branch the same ones",
                );
            }
            calls.push(call(".otherwise", &[other.code]));
        }
        Item {
            code: chain(call("ui::When::new", &[cond, then.code]), &calls),
            flex: then.flex,
        }
    }

    pub(super) fn element(&mut self, el: &Element, in_flex: bool) -> Item {
        if super::menus::MENU_PARTS.contains(&el.name.text.as_str()) {
            self.stray_menu_part(el);
            return Item {
                code: String::new(),
                flex: Vec::new(),
            };
        }
        if super::scope::is_popup(el) {
            self.error(
                el.name.span.clone(),
                "a PopupWindow goes inside the element it opens next to",
            );
            return Item {
                code: String::new(),
                flex: Vec::new(),
            };
        }
        let el = &*self.with_states(el);
        let (el, popups) = self.split_popups(el);
        let name = el.name.text.as_str();
        let anims = self.animations(&el, widgets::find(name));
        let mut item = self.element_body(&el, in_flex);
        item.code = self.animated(anims, item.code);
        item.code = self.with_popups(&popups, item.code);
        item
    }

    pub(super) fn element_body(&mut self, el: &Element, in_flex: bool) -> Item {
        let name = el.name.text.as_str();
        let Some(widget) = widgets::find(name) else {
            let code = self.component_use(el);
            let own: Vec<String> = self
                .ifaces
                .get(name)
                .map(|i| i.props.iter().map(|(n, _)| n.clone()).collect())
                .unwrap_or_default();
            let own: Vec<&str> = own.iter().map(String::as_str).collect();
            return Item {
                code: self.decorate(el, &own, code),
                flex: Vec::new(),
            };
        };
        let mut args: Vec<Option<String>> = Vec::new();
        let mut calls = Vec::new();
        let mut flex = Vec::new();
        self.check_bindings(el, widget, in_flex);
        // `ListView { for x in xs { .. } }`: rows built from the body.
        let rows = widget.name == "ListView" && !el.children.is_empty();
        for spec in widget.props {
            let binding = el.bindings.iter().find(|b| b.name.text == spec.name);
            if rows && matches!(spec.name, "items" | "item_heights") {
                if let Some(b) = binding {
                    self.error(
                        b.name.span.clone(),
                        format!(
                            "`{}` does not go with rows from a `for`: rows share one height \
                             (`item_height`) and come from the list",
                            spec.name
                        ),
                    );
                }
                continue;
            }
            if let Some(code) = self.member_slot(el, spec.name, spec.slot, binding) {
                match spec.call {
                    Call::Arg(_) => args.push(Some(code)),
                    Call::Method(m) => calls.push(call(&format!(".{m}"), &[code])),
                }
                continue;
            }
            match spec.call {
                Call::Arg(default) => args.push(match binding {
                    Some(b) => self.slot(b, spec.slot),
                    None if default.is_some() => default.map(String::from),
                    None => {
                        self.error(
                            el.name.span.clone(),
                            format!("{name} needs `{}`", spec.name),
                        );
                        None
                    }
                }),
                Call::Method(method) => {
                    if let Some(b) = binding {
                        calls.extend(self.method(b, spec.slot, method));
                    }
                }
            }
        }
        if in_flex {
            for spec in FLEX_CHILD {
                if let Some(b) = el.bindings.iter().find(|b| b.name.text == spec.name) {
                    if let Some(code) = self.slot(b, spec.slot) {
                        flex.push((spec, code));
                    }
                }
            }
        }
        calls.extend(self.handlers(el, widget));
        if let Some(var) = el.id.as_ref().and_then(|id| self.focus_var(&id.text)) {
            calls.push(call(".focus_handle", &[format!("&{var}")]));
        }
        let args: Vec<String> = args.into_iter().map(|a| a.unwrap_or_default()).collect();
        let base = match widget.children {
            Children::None if rows => self.list_rows(el),
            Children::None => {
                if let Some(child) = el.children.first() {
                    self.error(child.span(), format!("{name} holds no children"));
                }
                call(widget.builder, &args)
            }
            Children::One => {
                if el.children.is_empty() {
                    self.error(el.name.span.clone(), format!("{name} needs a child"));
                }
                let child = self.single(&el.children);
                call(widget.builder, &[args, vec![child]].concat())
            }
            Children::Stack(open) => {
                let hug = if open == "ui::row![" { ROW } else { COLUMN };
                self.stack(open, hug, &el.children)
            }
            Children::Flex => {
                let mut children = Vec::new();
                for node in &el.children {
                    children.push(match node {
                        Node::For(f) if self.is_dynamic(f) => self.repeat_call(f),
                        Node::For(_) | Node::Slot(_) => {
                            let items = self.spread(node).unwrap_or_default();
                            call(".with_children", &[items])
                        }
                        other => flex_child(self.node(other, true)),
                    });
                }
                calls.splice(0..0, children);
                widget.builder.to_string()
            }
            Children::Tabs => {
                let tabs = self.tabs(el);
                calls.splice(0..0, tabs);
                call(widget.builder, &args)
            }
            Children::Menu => {
                let entries = self.menu_entries(el);
                calls.splice(0..0, entries);
                call(widget.builder, &args)
            }
            Children::ContextMenu => call(widget.builder, &self.context_menu(el)),
            Children::Menus => call(widget.builder, &[self.menu_bar(el)]),
            Children::Grid => {
                let cells = self.grid_cells(el);
                calls.splice(0..0, cells);
                call(widget.builder, &args)
            }
            Children::Layers => {
                let layers: Vec<String> = el
                    .children
                    .iter()
                    .map(|n| call(".child", &[self.single(core::slice::from_ref(n))]))
                    .collect();
                calls.splice(0..0, layers);
                call(widget.builder, &args)
            }
            Children::Table => {
                let columns = self.table_columns(el);
                calls.splice(0..0, columns);
                call(widget.builder, &args)
            }
            Children::Two => {
                if el.children.len() != 2 {
                    self.error(el.name.span.clone(), format!("{name} holds two children"));
                }
                let panes: Vec<String> = el
                    .children
                    .iter()
                    .take(2)
                    .map(|n| self.single(core::slice::from_ref(n)))
                    .collect();
                call(widget.builder, &[panes, args].concat())
            }
        };
        let code = chain(base, &calls);
        Item {
            code: self.decorate(el, &super::brush::own_props(widget), code),
            flex,
        }
    }

    /// `.method(value)` calls for one property binding.
    fn method(&mut self, b: &Binding, slot: Slot, method: &str) -> Vec<String> {
        match slot {
            Slot::Flag => match b.value.kind {
                ExprKind::Bool(true) => vec![format!(".{method}()")],
                ExprKind::Bool(false) => Vec::new(),
                _ => {
                    self.error(b.value.span.clone(), "this is `true` or `false`");
                    Vec::new()
                }
            },
            Slot::Redraw => {
                let items: Vec<&crate::syntax::ast::Expr> = match &b.value.kind {
                    ExprKind::List(items) => items.iter().collect(),
                    _ => vec![&b.value],
                };
                let mut calls = Vec::new();
                for item in items {
                    match self.prop_name(item) {
                        // A list repaints on row edits too, not only a new model.
                        Some(p)
                            if matches!(
                                self.prop(&p).map(|q| &q.ty),
                                Some(super::Ty::Model(_))
                            ) =>
                        {
                            calls.push(format!(".{method}(&ModelRc::revision_of(&{p}))"))
                        }
                        Some(p) => calls.push(format!(".{method}(&{p})")),
                        None => self.error(item.span.clone(), "`redraw` lists properties"),
                    }
                }
                calls
            }
            _ => self
                .slot(b, slot)
                .map(|code| call(&format!(".{method}"), &[code]))
                .into_iter()
                .collect(),
        }
    }
}
