// SPDX-License-Identifier: MIT OR Apache-2.0
//! Assignment statements: a property, a member of a named element, a field
//! inside either (`me.name = "Bob";`), a row of a list (`xs[i] = e;`), or the
//! row a `for` over a list binds (`t.done = true;`), which writes the model.

use super::emit::block;
use super::expr::Mode;
use super::handler::add_captures;
use super::ty::Ty;
use super::{Conv, Lower, RowOf};
use crate::syntax::ast::{AssignOp, Expr, Name, Target};

/// Where an assignment writes.
enum Dest {
    /// A signal: `var.set(..)` / `var.update(..)`.
    Signal(String),
    /// A row of a model: read it, change it, set it back.
    Row {
        model: String,
        /// The row's position, as `usize` code.
        at: String,
        /// The row as it is now.
        current: String,
    },
}

impl Lower<'_> {
    pub(super) fn assign(
        &mut self,
        target: &Target,
        op: AssignOp,
        value: &Expr,
        captures: &mut Vec<String>,
    ) -> Option<String> {
        let path = &target.path;
        let (dest, mut ty, conv, fields) = match &target.index {
            Some(index) => self.list_row(target, index, captures)?,
            None => self.signal_dest(target, captures)?,
        };
        let mut place = String::new();
        for f in fields {
            let Some(fty) = self
                .types
                .fields(&ty)
                .and_then(|fs| fs.iter().find(|(n, _)| *n == f.text))
                .map(|(_, t)| t.clone())
            else {
                let message = match &ty {
                    Ty::Struct(_) => format!("{ty} has no field `{}`", f.text),
                    other => format!("{other} has no fields"),
                };
                self.error(f.span.clone(), message);
                return None;
            };
            place = format!("{place}.{}", f.text);
            ty = fty;
        }
        let what = path
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>()
            .join(".");
        if conv == Conv::Count {
            self.error(target.span.clone(), format!("`{what}` is read only"));
            return None;
        }
        if op != AssignOp::Set && (!ty.is_numeric() || conv == Conv::Index) {
            self.error(
                target.span.clone(),
                format!("`{what}` is {ty}; `+=` and `-=` take numbers"),
            );
            return None;
        }
        let l = self.expr(value, Mode::Handler)?;
        if l.rust && !l.props.is_empty() {
            self.error(
                value.span.clone(),
                "a `rust { .. }` value cannot also read properties",
            );
            return None;
        }
        let mut code = self.coerce(&l, &ty, &value.span)?;
        if ty == Ty::Str && !l.owned {
            code = format!("String::from({code})");
        }
        if conv == Conv::Index {
            code = format!("usize::try_from({code}).ok()");
        }
        add_captures(captures, &l);
        let sym = match op {
            AssignOp::Set => "=",
            AssignOp::Add => "+=",
            AssignOp::Sub => "-=",
        };
        Some(match dest {
            Dest::Signal(var) => {
                let write = |value: &str| match (op, place.is_empty()) {
                    (AssignOp::Set, true) => format!("{var}.set({value});"),
                    (_, true) => format!("{var}.update(|n| *n {sym} {value});"),
                    (_, false) => format!("{var}.update(|v| v{place} {sym} {value});"),
                };
                // A value read from a signal is computed before the write borrows it.
                if l.props.is_empty() {
                    write(&code)
                } else {
                    let name = if op == AssignOp::Set {
                        "value"
                    } else {
                        "delta"
                    };
                    format!("{{\n    let {name} = {code};\n    {}\n}}", write(name))
                }
            }
            Dest::Row { model, at, current } => {
                let change = if place.is_empty() && op == AssignOp::Set {
                    "let row = value;".to_string()
                } else {
                    format!("let mut row = {current};\nrow{place} {sym} value;")
                };
                block(&[
                    format!("let value = {code};"),
                    format!("let at = {at};"),
                    change,
                    format!("{model}.value().set(at, row);"),
                ])
            }
        })
    }

    /// A property or member (and the fields after it), or the row of a `for`.
    fn signal_dest<'t>(
        &mut self,
        target: &'t Target,
        captures: &mut Vec<String>,
    ) -> Option<(Dest, Ty, Conv, &'t [Name])> {
        let path = &target.path;
        // `input.text` (a member), else `count` (a property), then fields.
        let member = (path.len() >= 2)
            .then(|| format!("{}.{}", path[0].text, path[1].text))
            .filter(|k| self.prop(k).is_some());
        let (key, fields) = match member {
            Some(k) => (k, &path[2..]),
            None => (path[0].text.clone(), &path[1..]),
        };
        let found = self
            .prop(&key)
            .filter(|_| key.contains('.') || self.local(&key).is_none())
            .map(|p| (p.var.clone(), p.ty.clone(), p.conv, p.row.clone()));
        let Some((var, ty, conv, row)) = found else {
            let message = match path.as_slice() {
                [o, m, ..] if self.named(&o.text).is_some() || self.prop(&o.text).is_none() => {
                    self.member_error(o, &m.text)
                }
                _ => format!(
                    "`{key}` is not a property; only properties, members of named elements, \
                     list rows and their fields can be assigned"
                ),
            };
            self.error(target.span.clone(), message);
            return None;
        };
        push(captures, &var);
        let dest = match row {
            Some(RowOf { model, index }) => {
                push(captures, &model);
                push(captures, &index);
                Dest::Row {
                    at: format!("{index}.value() as usize"),
                    current: format!("{var}.value()"),
                    model,
                }
            }
            None => Dest::Signal(var),
        };
        Some((dest, ty, conv, fields))
    }

    /// `xs[i]` and the fields after it: a row of the list property `xs`.
    fn list_row<'t>(
        &mut self,
        target: &'t Target,
        index: &Expr,
        captures: &mut Vec<String>,
    ) -> Option<(Dest, Ty, Conv, &'t [Name])> {
        let list = &target.path[0];
        let found = self
            .prop(&list.text)
            .filter(|_| self.local(&list.text).is_none())
            .map(|p| (p.var.clone(), p.ty.clone()));
        let Some((var, Ty::Model(row))) = found else {
            self.error(
                list.span.clone(),
                format!(
                    "`{}` is not a list property; only lists take `[index]`",
                    list.text
                ),
            );
            return None;
        };
        let i = self.expr(index, Mode::Handler)?;
        let i_code = self.coerce(&i, &Ty::Int, &index.span)?;
        add_captures(captures, &i);
        push(captures, &var);
        let at = format!("({i_code}) as usize");
        let dest = Dest::Row {
            current: format!("{var}.value().row(at)"),
            model: var,
            at,
        };
        Some((dest, *row, Conv::Plain, &target.path[1..]))
    }
}

fn push(captures: &mut Vec<String>, name: &str) {
    if !captures.iter().any(|c| c == name) {
        captures.push(name.to_string());
    }
}
