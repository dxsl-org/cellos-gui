// SPDX-License-Identifier: MIT OR Apache-2.0
//! List properties in handlers: edits (`xs.push(e);`) and row reads (`xs[i]`).

use super::expr::{Lowered, Mode};
use super::handler::add_captures;
use super::ty::Ty;
use super::Lower;
use crate::syntax::ast::{Expr, Name};

impl Lower<'_> {
    /// The variable and row type of the list property `name`, if it is one.
    pub(super) fn list_prop(&self, name: &Name) -> Option<(String, Ty)> {
        if self.local(&name.text).is_some() || self.named(&name.text).is_some() {
            return None;
        }
        match self.prop(&name.text) {
            Some(p) => match &p.ty {
                Ty::Model(row) => Some((p.var.clone(), (**row).clone())),
                _ => None,
            },
            None => None,
        }
    }

    /// `xs.push(e);`, `xs.insert(i, e);`, `xs.remove(i);`, `xs.clear();`
    pub(super) fn list_edit(
        &mut self,
        e: &Expr,
        list: &Name,
        f: &Name,
        args: &[Expr],
        captures: &mut Vec<String>,
    ) -> Option<String> {
        let (var, row) = self.list_prop(list)?;
        let index = (String::from("index"), Ty::Int);
        let value = (String::from("value"), row);
        let params = match f.text.as_str() {
            "push" => vec![value],
            "insert" => vec![index, value],
            "remove" => vec![index],
            "clear" => Vec::new(),
            other => {
                self.error(
                    f.span.clone(),
                    format!("lists have push, insert, remove and clear, not `{other}`"),
                );
                return None;
            }
        };
        let (mut codes, parts) = self.args(e, f, args, &params, Mode::Handler, true)?;
        parts.iter().for_each(|p| add_captures(captures, p));
        if !captures.contains(&var) {
            captures.push(var.clone());
        }
        if matches!(f.text.as_str(), "insert" | "remove") {
            codes[0] = format!("({}) as usize", codes[0]);
        }
        Some(format!("{var}.value().{}({});", f.text, codes.join(", ")))
    }

    /// `xs[i]`: a copy of one row, read in a handler.
    pub(super) fn row_of(
        &mut self,
        e: &Expr,
        list: &Expr,
        index: &Expr,
        mode: Mode,
    ) -> Option<Lowered> {
        if mode != Mode::Handler {
            self.error(
                e.span.clone(),
                "a row is read with `xs[i]` in handlers; a value shows rows with `for`",
            );
            return None;
        }
        let base = self.expr(list, mode)?;
        let Ty::Model(row) = base.ty.clone() else {
            self.error(list.span.clone(), format!("{} has no rows", base.ty));
            return None;
        };
        let i = self.expr(index, mode)?;
        let i_code = self.coerce(&i, &Ty::Int, &index.span)?;
        let code = format!("{}.row(({i_code}) as usize)", base.operand());
        let mut l = Lowered::compound(code, *row, &[&base, &i]);
        l.atomic = true;
        l.owned = l.ty == Ty::Str;
        Some(l)
    }
}
