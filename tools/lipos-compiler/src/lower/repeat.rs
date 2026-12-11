// SPDX-License-Identifier: MIT OR Apache-2.0
//! `for` loops. Over a list literal: children built once. `for x[i] in xs`
//! over a list property: rows built from the model, one
//! closure call per row (`FlexBox::repeat`, `ListView::rows`). The row and its
//! index are signals, so a changed row updates in place.

use super::emit::{call, chain};
use super::expr::Mode;
use super::handler::capturing;
use super::ty::Ty;
use super::{Conv, Lower, Named, Prop, RowOf};
use crate::syntax::ast::{Element, ExprKind, For, Node};

/// The index closure parameter when the loop names none.
const ROW: &str = "__lipos_row";

impl Lower<'_> {
    /// Whether `f` goes over a list property (rows follow the model) rather
    /// than a list literal (built once).
    pub(super) fn is_dynamic(&self, f: &For) -> bool {
        self.model_of(f).is_some()
    }

    /// The model signal variable and row type `f` goes over.
    fn model_of(&self, f: &For) -> Option<(String, Ty)> {
        let key = match &f.iter.kind {
            ExprKind::Name(n) if self.local(n).is_none() => n.clone(),
            ExprKind::SelfProp(n) => n.clone(),
            ExprKind::Member(o, m) => format!("{}.{}", o.text, m.text),
            _ => return None,
        };
        let p = self.prop(&key)?;
        match &p.ty {
            Ty::Model(row) => Some((p.var.clone(), (**row).clone())),
            _ => None,
        }
    }

    /// `.repeat(&xs, move |x, i| row)`
    pub(super) fn repeat_call(&mut self, f: &For) -> String {
        let (model, closure) = self.row_closure(f);
        call(".repeat", &[format!("&{model}"), closure])
    }

    /// `ui::ListView::rows(&xs, move |x, i| row)`: the one `for` in a
    /// `ListView` body.
    pub(super) fn list_rows(&mut self, el: &Element) -> String {
        match el.children.as_slice() {
            [Node::For(f)] if self.is_dynamic(f) => {
                let (model, closure) = self.row_closure(f);
                call("ui::ListView::rows", &[format!("&{model}"), closure])
            }
            _ => {
                self.error(
                    el.children[0].span(),
                    "a ListView's rows come from one `for` over a list property",
                );
                "ui::ListView::new(Vec::<String>::new())".into()
            }
        }
    }

    /// The model variable and the row-building closure, which captures
    /// clones of the handles its body uses.
    fn row_closure(&mut self, f: &For) -> (String, String) {
        let (model, row) = self.model_of(f).expect("checked by is_dynamic");
        let index = f
            .index
            .as_ref()
            .map_or(ROW, |i| i.text.as_str())
            .to_string();
        let props = self.props.len();
        let mut bound = vec![&f.var];
        bound.extend(&f.index);
        for name in &bound {
            if self.taken(&name.text) {
                self.error(
                    name.span.clone(),
                    format!("`{}` is already a name here", name.text),
                );
            }
        }
        self.props.push(Prop {
            name: f.var.text.clone(),
            var: f.var.text.clone(),
            ty: row.clone(),
            conv: Conv::Plain,
            row: Some(RowOf {
                model: model.clone(),
                index: index.clone(),
            }),
        });
        if let Some(i) = &f.index {
            self.props.push(Prop {
                name: i.text.clone(),
                var: i.text.clone(),
                ty: Ty::Int,
                conv: Conv::Plain,
                row: None,
            });
        }
        let body = self.scoped(&f.body);
        self.props.truncate(props);
        let captures = self.held_words(&body);
        let closure = format!(
            "move |{}: Signal<{}>, {index}: Signal<i32>| {body}",
            f.var.text,
            row.rust()
        );
        (model, capturing(&captures, closure))
    }

    /// The handles in scope that `code` names: what a closure built here
    /// must capture by clone.
    pub(super) fn held_words(&self, code: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let code = without_strings(code);
        for word in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            let held = match self.local(word) {
                Some(l) => l.is_loop,
                None => {
                    self.props.iter().any(|p| p.var == word)
                        || self.callback(word).is_some()
                        || self.focus_vars.iter().any(|(_, v)| v == word)
                        || matches!(self.named(word), Some(Named::Component(_) | Named::Popup))
                }
            };
            if held && !out.iter().any(|c| c == word) {
                out.push(word.to_string());
            }
        }
        out
    }

    /// An iterator of the loop's nodes: `[..].into_iter().map(|v| node)`.
    pub(super) fn for_iter(&mut self, f: &For) -> String {
        if let ExprKind::Name(n) | ExprKind::SelfProp(n) = &f.iter.kind {
            let ty = self
                .prop(n)
                .filter(|_| self.local(n).is_none())
                .map(|p| p.ty.clone());
            if let Some(ty) = ty {
                // A list property would have been a `repeat`.
                self.error(
                    f.iter.span.clone(),
                    format!("`for` goes over a list, not {ty}"),
                );
                return "core::iter::empty()".into();
            }
        }
        let Some(iter) = self.expr(&f.iter, Mode::Fixed) else {
            return "core::iter::empty()".into();
        };
        let item = match &iter.ty {
            Ty::List(item) => (**item).clone(),
            Ty::Rust => Ty::Rust,
            other => {
                self.error(
                    f.iter.span.clone(),
                    format!("`for` goes over a list, not {other}"),
                );
                return "core::iter::empty()".into();
            }
        };
        self.push_local(&f.var, item, true);
        if let Some(index) = &f.index {
            self.push_local(index, Ty::Int, true);
        }
        let body = self.scoped(&f.body);
        if f.index.is_some() {
            self.locals.pop();
        }
        self.locals.pop();
        let closure = match &f.index {
            Some(i) => format!(
                "|({i}, {})| {{\n    let {i} = {i} as i32;\n    {body}.into_node()\n}}",
                f.var.text,
                i = i.text
            ),
            None => format!("|{}| {body}.into_node()", f.var.text),
        };
        let iter = if f.index.is_some() {
            format!("{}.into_iter().enumerate()", iter.operand())
        } else {
            format!("{}.into_iter()", iter.operand())
        };
        chain(iter, &[call(".map", &[closure])])
    }
}

/// `code` with the text inside string literals blanked, so words in them do
/// not count as names (inline `format!` arguments are closure parameters).
fn without_strings(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let (mut quoted, mut escaped) = (false, false);
    for c in code.chars() {
        match (quoted, escaped, c) {
            (true, true, _) => escaped = false,
            (true, false, '\\') => escaped = true,
            (_, false, '"') => quoted = !quoted,
            _ => {}
        }
        out.push(if quoted && c != '"' { ' ' } else { c });
    }
    out
}
