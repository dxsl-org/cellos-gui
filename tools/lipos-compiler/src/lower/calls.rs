// SPDX-License-Identifier: MIT OR Apache-2.0
//! Calls: pure functions in values, raising callbacks, actions and a named
//! component's `pub fn`s; arguments are checked against the parameters.

use super::expr::{Lowered, Mode};
use super::handler::add_captures;
use super::ty::Ty;
use super::{Lower, Named};
use crate::syntax::ast::{Expr, ExprKind, Name};

/// A function's parameters and result (`None` for an action).
type Signature = (Vec<(String, Ty)>, Option<Ty>);

impl Lower<'_> {
    /// `name(args)` that is not a built-in: a pure function or a callback.
    pub(super) fn user_call(
        &mut self,
        e: &Expr,
        name: &Name,
        args: &[Expr],
        mode: Mode,
    ) -> Option<Lowered> {
        if let Some(cb) = self.callback(&name.text) {
            let (params, ret) = (cb.params.clone(), cb.ret.clone().unwrap_or(Ty::Unit));
            if mode != Mode::Handler {
                self.error(
                    e.span.clone(),
                    format!(
                        "callback `{}` runs code outside the component; raise it in a handler \
                         or an action function, not in a value",
                        name.text
                    ),
                );
                return None;
            }
            let (codes, parts) = self.args(e, name, args, &params, mode, true)?;
            let tuple = match codes.as_slice() {
                [one] => format!("({one},)"),
                _ => format!("({})", codes.join(", ")),
            };
            let refs: Vec<&Lowered> = parts.iter().collect();
            let mut l = Lowered::compound(format!("{}.call({tuple})", name.text), ret, &refs);
            l.captures.push(name.text.clone());
            l.atomic = true;
            l.owned = l.ty == Ty::Str;
            return Some(l);
        }
        let Some(i) = self.func(&name.text) else {
            self.error(
                name.span.clone(),
                format!(
                    "unknown function `{}`; expressions call the component's functions and \
                     callbacks, min, max, abs and clamp (Rust goes in `rust {{ .. }}`)",
                    name.text
                ),
            );
            return None;
        };
        let Some(ret) = self.funcs[i].ret.clone() else {
            self.error(
                e.span.clone(),
                format!(
                    "`{}` changes state and gives no value; call it as a statement in a \
                     handler: `{}(..);`",
                    name.text, name.text
                ),
            );
            return None;
        };
        let params = self.funcs[i].params.clone();
        let reads = self.ensure_pure(i);
        if mode == Mode::Fixed && !reads.is_empty() {
            self.error(
                e.span.clone(),
                format!(
                    "`{}` reads properties, which cannot be read here: this value is set once (to switch \
                     it, build each variant under `if`/`else`)",
                    name.text
                ),
            );
            return None;
        }
        let (mut codes, parts) = self.args(e, name, args, &params, mode, false)?;
        for var in &reads {
            codes.push(match mode {
                Mode::Handler => format!("&{var}.value()"),
                _ => var.clone(),
            });
        }
        let refs: Vec<&Lowered> = parts.iter().collect();
        let mut l = Lowered::compound(format!("{}({})", name.text, codes.join(", ")), ret, &refs);
        for var in reads {
            if !l.props.contains(&var) {
                l.props.push(var);
            }
        }
        l.atomic = true;
        l.owned = l.ty == Ty::Str;
        Some(l)
    }

    /// `obj.f(args)` in a value: a `pub fn` of a named component, read in a handler.
    pub(super) fn method_call(
        &mut self,
        e: &Expr,
        obj: &Name,
        f: &Name,
        args: &[Expr],
        mode: Mode,
    ) -> Option<Lowered> {
        if self.list_prop(obj).is_some() {
            self.error(
                e.span.clone(),
                format!(
                    "`{}.{}` edits a list; write it as a statement in a handler",
                    obj.text, f.text
                ),
            );
            return None;
        }
        let (params, ret) = self.component_fn(obj, f)?;
        let Some(ret) = ret else {
            self.error(
                e.span.clone(),
                format!(
                    "`{}.{}` changes state and gives no value; call it as a statement",
                    obj.text, f.text
                ),
            );
            return None;
        };
        if mode != Mode::Handler {
            self.error(
                e.span.clone(),
                format!(
                    "`{}.{}` is called in handlers; values read the component's properties",
                    obj.text, f.text
                ),
            );
            return None;
        }
        let (codes, parts) = self.args(e, f, args, &params, mode, false)?;
        let refs: Vec<&Lowered> = parts.iter().collect();
        let code = format!("{}.{}({})", obj.text, f.text, codes.join(", "));
        let mut l = Lowered::compound(code, ret, &refs);
        l.captures.push(obj.text.clone());
        l.atomic = true;
        l.owned = l.ty == Ty::Str;
        Some(l)
    }

    /// A call standing as a statement: an action, a callback, or a named
    /// component's action.
    pub(super) fn call_stmt(&mut self, e: &Expr, captures: &mut Vec<String>) -> Option<String> {
        let code = match &e.kind {
            ExprKind::Call(name, args)
                if self
                    .func(&name.text)
                    .is_some_and(|i| self.funcs[i].ret.is_none()) =>
            {
                let i = self.func(&name.text)?;
                self.ensure_action(i);
                let params = self.funcs[i].params.clone();
                let (codes, parts) = self.args(e, name, args, &params, Mode::Handler, true)?;
                parts.iter().for_each(|p| add_captures(captures, p));
                if !captures.contains(&name.text) {
                    captures.push(name.text.clone());
                }
                format!("{}({});", name.text, codes.join(", "))
            }
            ExprKind::Call(name, args) if self.callback(&name.text).is_some() => {
                let l = self.user_call(e, name, args, Mode::Handler)?;
                add_captures(captures, &l);
                format!("{};", l.code)
            }
            ExprKind::MethodCall(obj, f, args)
                if matches!(self.named(&obj.text), Some(Named::Popup)) =>
            {
                let params: Vec<(String, Ty)> = match f.text.as_str() {
                    "show" | "close" => Vec::new(),
                    "show_at" => vec![("x".into(), Ty::Float), ("y".into(), Ty::Float)],
                    _ => {
                        let message = self.member_error(obj, &f.text);
                        self.error(f.span.clone(), message);
                        return None;
                    }
                };
                let (codes, parts) = self.args(e, f, args, &params, Mode::Handler, false)?;
                parts.iter().for_each(|p| add_captures(captures, p));
                if !captures.contains(&obj.text) {
                    captures.push(obj.text.clone());
                }
                format!("{}.{}({});", obj.text, f.text, codes.join(", "))
            }
            ExprKind::MethodCall(obj, f, args)
                if f.text == "focus" && args.is_empty() && self.focus_var(&obj.text).is_some() =>
            {
                let var = self.focus_var(&obj.text).unwrap_or_default();
                if !captures.contains(&var) {
                    captures.push(var.clone());
                }
                format!("{var}.focus();")
            }
            ExprKind::MethodCall(obj, f, args) if self.list_prop(obj).is_some() => {
                self.list_edit(e, obj, f, args, captures)?
            }
            ExprKind::MethodCall(obj, f, args) => {
                let (params, ret) = self.component_fn(obj, f)?;
                if ret.is_some() {
                    self.error(
                        e.span.clone(),
                        format!(
                            "`{}.{}` computes a value; calling it alone does nothing",
                            obj.text, f.text
                        ),
                    );
                    return None;
                }
                let (codes, parts) = self.args(e, f, args, &params, Mode::Handler, false)?;
                parts.iter().for_each(|p| add_captures(captures, p));
                if !captures.contains(&obj.text) {
                    captures.push(obj.text.clone());
                }
                format!("{}.{}({});", obj.text, f.text, codes.join(", "))
            }
            ExprKind::Call(name, _) => {
                self.error(
                    e.span.clone(),
                    format!(
                        "`{}` computes a value; calling it alone does nothing",
                        name.text
                    ),
                );
                return None;
            }
            _ => unreachable!("the parser makes call statements of calls only"),
        };
        Some(code)
    }

    /// The parameters and result of `pub fn f` of the component `obj` names.
    fn component_fn(&mut self, obj: &Name, f: &Name) -> Option<Signature> {
        let Some(Named::Component(comp)) = self.named(&obj.text).cloned() else {
            let message = match self.named(&obj.text) {
                Some(Named::Widget(w)) if f.text == "focus" => format!(
                    "`{}` is a {}, which cannot take the focus; {} can",
                    obj.text,
                    w.name,
                    super::focus::FOCUSABLE.join(", ")
                ),
                Some(Named::Widget(w)) => {
                    format!(
                        "{} has no functions; only components do (and `.focus()` on elements \
                         that take the focus)",
                        w.name
                    )
                }
                _ => self.member_error(obj, &f.text),
            };
            self.error(obj.span.clone(), message);
            return None;
        };
        let found = self.ifaces[&comp]
            .fns
            .iter()
            .find(|s| s.name == f.text)
            .map(|s| (s.params.clone(), s.ret.clone()));
        if found.is_none() {
            self.error(
                f.span.clone(),
                format!("component `{comp}` has no `pub fn {}`", f.text),
            );
        }
        found
    }

    /// Arguments checked against `params`: text as `String` when `owned`,
    /// else as `&str`.
    pub(super) fn args(
        &mut self,
        e: &Expr,
        name: &Name,
        args: &[Expr],
        params: &[(String, Ty)],
        mode: Mode,
        owned: bool,
    ) -> Option<(Vec<String>, Vec<Lowered>)> {
        if args.len() != params.len() {
            self.error(
                e.span.clone(),
                format!(
                    "`{}` takes {} argument(s), not {}",
                    name.text,
                    params.len(),
                    args.len()
                ),
            );
            return None;
        }
        let mut codes = Vec::new();
        let mut parts = Vec::new();
        for (a, (_, ty)) in args.iter().zip(params) {
            let l = self.expr(a, mode)?;
            let code = self.coerce(&l, ty, &a.span)?;
            codes.push(match ty {
                Ty::Str if owned && !l.owned => format!("String::from({code})"),
                Ty::Str if owned => code,
                Ty::Struct(_) | Ty::Opaque(_) if !owned => match &l.place {
                    Some(p) => format!("&{p}"),
                    None => format!("&{}", l.operand()),
                },
                Ty::Str if !owned => format!("&{}", l.operand()),
                _ => code,
            });
            parts.push(l);
        }
        Some((codes, parts))
    }
}
