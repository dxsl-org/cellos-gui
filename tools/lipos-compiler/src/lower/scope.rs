// SPDX-License-Identifier: MIT OR Apache-2.0
//! Element names (`TextEdit as input`) and the scopes they live in.
//!
//! A scope is the component body, a `for` body or an `if`/`else` branch. Its
//! names are declared before its tree, so they can be used anywhere in it,
//! also before the element; a nested scope sees the names around it.
//!
//! Each exposed member of a named widget is one `Signal`, `<name>_<member>`,
//! that the widget is built on; `@=` makes the member the shared property
//! itself. A named component is one handle, `let name = Comp::new();`, with
//! one variable per `pub` property.

use super::emit::block;
use super::expr::Mode;
use super::slot::{exposed, mapped};
use super::ty::Ty;
use super::widgets::{self, Slot};
use super::{names, Conv, Lower, Named, Prop};
use crate::syntax::ast::{Element, Node};

/// Every element name declared inside a `for` body, an `if` branch or a
/// `PopupWindow`.
pub(crate) fn hidden_names(body: &[Node]) -> Vec<String> {
    fn walk(nodes: &[Node], nested: bool, out: &mut Vec<String>) {
        for node in nodes {
            match node {
                Node::Element(el) => {
                    if let (Some(id), true) = (&el.id, nested) {
                        out.push(id.text.clone());
                    }
                    walk(&el.children, nested || is_popup(el), out);
                }
                Node::For(f) => walk(&f.body, true, out),
                Node::If(i) => {
                    walk(&i.then, true, out);
                    if let Some(o) = &i.otherwise {
                        walk(o, true, out);
                    }
                }
                Node::Slot(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(body, false, &mut out);
    out
}

/// The named elements of one scope: in its nodes and their children, not in
/// nested `for` bodies, `if` branches or `PopupWindow` contents.
fn named_elements(nodes: &[Node]) -> Vec<&Element> {
    fn walk<'n>(nodes: &'n [Node], out: &mut Vec<&'n Element>) {
        for node in nodes {
            if let Node::Element(el) = node {
                if el.id.is_some() {
                    out.push(el);
                }
                if !is_popup(el) {
                    walk(&el.children, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(nodes, &mut out);
    out
}

/// A `PopupWindow`: its content is built each time it opens, in a scope of
/// its own.
pub(crate) fn is_popup(el: &Element) -> bool {
    el.name.text == "PopupWindow"
}

impl Lower<'_> {
    /// The component body's declarations, and the lines binding named
    /// elements' members to their values (run after functions are declared).
    pub(super) fn root_scope(&mut self, body: &[Node]) -> (Vec<String>, Vec<String>) {
        let elements = named_elements(body);
        let declared = self.declare(&elements);
        let bound = self.bind_members(&elements);
        (declared, bound)
    }

    /// `nodes` as one node, with their scope's names declared first.
    pub(super) fn scoped(&mut self, nodes: &[Node]) -> String {
        self.scoped_item(nodes, false).code
    }

    /// `scoped`, keeping the flex child properties of a lone element when it
    /// is a flex box's child (an `if` branch there).
    pub(super) fn scoped_item(
        &mut self,
        nodes: &[Node],
        in_flex: bool,
    ) -> super::element_checks::Item {
        let (props, named) = (self.props.len(), self.named.len());
        let elements = named_elements(nodes);
        let mut lines = self.declare(&elements);
        lines.extend(self.bind_members(&elements));
        let mut item = self.single_item(nodes, in_flex);
        self.props.truncate(props);
        self.named.truncate(named);
        if !lines.is_empty() {
            lines.push(item.code);
            item.code = block(&lines);
        }
        item
    }

    /// Brings each element name and member into scope; the `let` lines.
    fn declare(&mut self, elements: &[&Element]) -> Vec<String> {
        let mut lines = Vec::new();
        for el in elements {
            let Some(id) = &el.id else { continue };
            names::check_rust_name(self, id);
            if self.taken(&id.text) {
                self.error(
                    id.span.clone(),
                    format!("`{}` is already a name here", id.text),
                );
                continue;
            }
            if is_popup(el) {
                // The name is the handle: `menu.show()`.
                lines.push(format!("let {} = PopupHandle::new();", id.text));
                self.named.push((id.text.clone(), Named::Popup));
                continue;
            }
            if let Some(widget) = widgets::find(&el.name.text) {
                self.named.push((id.text.clone(), Named::Widget(widget)));
                if super::focus::FOCUSABLE.contains(&widget.name)
                    && self.focus_targets.contains(&id.text)
                {
                    let var = self.member_var(el, "focus");
                    lines.push(format!("let {var} = FocusHandle::new();"));
                    self.focus_vars.push((id.text.clone(), var));
                }
                for spec in widget.props {
                    let Some((ty, conv)) = exposed(spec.slot) else {
                        continue;
                    };
                    let binding = el.bindings.iter().find(|b| b.name.text == spec.name);
                    let shared = binding
                        .filter(|b| b.two_way)
                        .and_then(|b| self.prop_name(&b.value));
                    let var = match shared {
                        // `@=`: the member is the shared property (checked
                        // when the element is built).
                        Some(p) => p,
                        None => {
                            let var = self.member_var(el, spec.name);
                            let held = match conv {
                                Conv::Index => "Option<usize>".to_string(),
                                Conv::Plain | Conv::Count => ty.rust(),
                            };
                            let zero = match conv {
                                Conv::Index => "None",
                                Conv::Plain | Conv::Count => ty.zero(),
                            };
                            lines.push(format!("let {var}: Signal<{held}> = Signal::new({zero});"));
                            var
                        }
                    };
                    self.props.push(Prop {
                        name: format!("{}.{}", id.text, spec.name),
                        var,
                        ty,
                        conv,
                        row: None,
                    });
                }
            } else if self.ifaces.contains_key(&el.name.text) && el.name.text != self.current {
                let comp = el.name.text.clone();
                self.named
                    .push((id.text.clone(), Named::Component(comp.clone())));
                lines.push(format!("let {} = {comp}::new();", id.text));
                let props = self.ifaces[&comp].props.clone();
                for (name, ty) in props {
                    let var = self.member_var(el, &name);
                    lines.push(format!("let {var} = {}.{name}.clone();", id.text));
                    self.props.push(Prop {
                        name: format!("{}.{name}", id.text),
                        var,
                        ty,
                        conv: Conv::Plain,
                        row: None,
                    });
                }
            }
        }
        lines
    }

    /// `<id>_<member>`, reporting a clash with a name already in scope.
    fn member_var(&mut self, el: &Element, member: &str) -> String {
        let id = el.id.as_ref().map_or("", |n| n.text.as_str());
        let var = format!("{id}_{member}");
        if self.taken(&var) {
            let span = el
                .id
                .as_ref()
                .map_or(el.name.span.clone(), |n| n.span.clone());
            self.error(
                span,
                format!("`{id}.{member}` is held in `{var}`, which is already a name here"),
            );
        }
        var
    }

    /// The lines giving named widgets' members the values bound with `:`.
    fn bind_members(&mut self, elements: &[&Element]) -> Vec<String> {
        let mut lines = Vec::new();
        for el in elements {
            let (Some(id), Some(widget)) = (&el.id, widgets::find(&el.name.text)) else {
                continue;
            };
            for spec in widget.props {
                let Some((ty, conv)) = exposed(spec.slot) else {
                    continue;
                };
                let Some(b) = el.bindings.iter().find(|b| b.name.text == spec.name) else {
                    continue;
                };
                if b.two_way {
                    continue;
                }
                let Some(var) = self
                    .prop(&format!("{}.{}", id.text, spec.name))
                    .map(|p| p.var.clone())
                else {
                    continue;
                };
                if conv == Conv::Index {
                    if let Some(v) = self.fixed(&b.value, &Ty::Int) {
                        lines.push(format!("{var}.set(usize::try_from({v}).ok());"));
                    }
                    continue;
                }
                lines.extend(self.set_or_follow(&var, &b.value, &ty));
            }
        }
        lines
    }

    /// `target.set(value);` for a value reading no signal, else
    /// `target.follow(..);` so the signal `target` names keeps following it.
    pub(super) fn set_or_follow(
        &mut self,
        target: &str,
        value: &crate::syntax::ast::Expr,
        ty: &Ty,
    ) -> Option<String> {
        let l = self.expr(value, Mode::Reactive)?;
        if l.rust && !l.props.is_empty() {
            self.error(
                value.span.clone(),
                "a binding with `rust { .. }` cannot also read properties",
            );
            return None;
        }
        let code = self.coerce(&l, ty, &value.span)?;
        let code = if *ty == Ty::Str && !l.owned {
            format!("String::from({code})")
        } else {
            code
        };
        Some(if l.props.is_empty() {
            format!("{target}.set({code});")
        } else if let Some(p) = l.prop_ref.as_ref().filter(|_| l.ty == *ty) {
            format!("{target}.follow(&{p});")
        } else {
            format!("{target}.follow({});", mapped(&l, &code))
        })
    }

    /// The code a named widget's exposed property takes: the member's
    /// signal. `None` when the element is not named, the property is not a
    /// member or it is shared with `@=` (built as any `@=` binding).
    pub(super) fn member_slot(
        &self,
        el: &Element,
        name: &str,
        slot: Slot,
        binding: Option<&crate::syntax::ast::Binding>,
    ) -> Option<String> {
        let id = el.id.as_ref()?;
        exposed(slot)?;
        if binding.is_some_and(|b| b.two_way) {
            return None;
        }
        let var = &self.prop(&format!("{}.{name}", id.text))?.var;
        Some(match slot {
            Slot::Bound(_) => format!("&{var}"),
            _ => format!("{var}.clone()"),
        })
    }
}
