// SPDX-License-Identifier: MIT OR Apache-2.0
//! Handlers (`clicked => { count += 1; }`) → `move` closures for the builder's
//! callback, capturing clones of the signals and handles they touch. Action
//! functions share the statement lowering.

use super::emit::{block, call};
use super::expr::Mode;
use super::ty::Ty;
use super::widgets::{Args, Widget};
use super::{Lower, Named};
use crate::syntax::ast::{Element, Handler, Span, Stmt};

impl Lower<'_> {
    /// The `.on_x(closure)` calls for a widget element's handlers.
    pub fn handlers(&mut self, el: &Element, widget: &Widget) -> Vec<String> {
        let mut calls = Vec::new();
        for (i, h) in el.handlers.iter().enumerate() {
            let name = h.name.text.as_str();
            if el.handlers[..i].iter().any(|o| o.name.text == name) {
                self.error(
                    h.name.span.clone(),
                    format!("handler `{name}` is set twice"),
                );
                continue;
            }
            let Some(spec) = widget.handlers.iter().find(|s| s.name == name) else {
                let known: Vec<&str> = widget.handlers.iter().map(|s| s.name).collect();
                let renamed = match (widget.name, name) {
                    ("TouchArea", "clicked") => Some("tapped"),
                    ("TextEdit", "accepted") => Some("submitted"),
                    ("Slider", "moved") => Some("changed"),
                    _ => None,
                };
                let hint = if let Some(new) = renamed {
                    format!("did you mean `{new}`?")
                } else if known.is_empty() {
                    format!("{} has no handlers", widget.name)
                } else {
                    format!("it has {}", known.join(", "))
                };
                self.error(
                    h.name.span.clone(),
                    format!("{} has no handler `{name}`; {hint}", widget.name),
                );
                continue;
            };
            let params: Vec<Ty> = spec.params.iter().map(|k| k.ty()).collect();
            let ret = spec.ret.map(|k| k.ty());
            // A handler that returns something returns `false` unless it says.
            let defaulted;
            let h = match &ret {
                Some(_) if !h.body.iter().any(|s| matches!(s, Stmt::Return(_))) => {
                    defaulted = returning_false(h);
                    &defaulted
                }
                _ => h,
            };
            if let Some(closure) = self.closure(h, &params, spec.args, ret.as_ref()) {
                calls.push(call(&format!(".{}", spec.method), &[closure]));
            }
        }
        calls
    }

    /// A handler's closure: `params` are the types it is called with, `ret`
    /// the type its final `return` gives (a component callback's result).
    pub(super) fn closure(
        &mut self,
        h: &Handler,
        params: &[Ty],
        args: Args,
        ret: Option<&Ty>,
    ) -> Option<String> {
        let names: Vec<String> = match &h.params {
            None => Vec::new(),
            Some(given) if given.len() == params.len() => {
                given.iter().map(|p| p.text.clone()).collect()
            }
            Some(_) => {
                self.error(
                    h.name.span.clone(),
                    format!("`{}` takes {} parameter(s)", h.name.text, params.len()),
                );
                return None;
            }
        };
        let scope = self.locals.len();
        if let Some(given) = &h.params {
            for (p, ty) in given.iter().zip(params) {
                self.push_local(p, ty.clone(), false);
            }
        }
        let mut captures: Vec<String> = Vec::new();
        let lines = self.body(&h.body, ret, &h.name.span, &mut captures);
        self.locals.truncate(scope);

        let (pattern, prelude) = closure_params(args, params, &names);
        Some(capturing(
            &captures,
            format!("move |{pattern}| {}", tail(prelude, lines)),
        ))
    }

    /// Statements in order; with `ret`, the last one must be `return e;` and
    /// becomes the tail expression.
    pub(super) fn body(
        &mut self,
        stmts: &[Stmt],
        ret: Option<&Ty>,
        at: &Span,
        captures: &mut Vec<String>,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        for (i, stmt) in stmts.iter().enumerate() {
            let line = match stmt {
                Stmt::Return(value) => match ret {
                    None => {
                        self.error(
                            value.span.clone(),
                            "`return` gives a component callback its result; this code \
                             returns nothing",
                        );
                        None
                    }
                    Some(_) if i + 1 != stmts.len() => {
                        self.error(
                            value.span.clone(),
                            "`return` ends the handler: it must be the last statement",
                        );
                        None
                    }
                    Some(ty) => self.returned(value, ty, captures),
                },
                Stmt::Call(e) => self.call_stmt(e, captures),
                Stmt::Rust(span) => Some(self.rust_stmt(span, captures)),
                Stmt::Assign { target, op, value } => self.assign(target, *op, value, captures),
                Stmt::If {
                    cond,
                    then,
                    otherwise,
                } => self.if_stmt(cond, then, otherwise, at, captures),
            };
            lines.extend(line);
        }
        if let Some(ty) = ret {
            if !stmts.iter().any(|s| matches!(s, Stmt::Return(_))) {
                self.error(
                    at.clone(),
                    format!("this handler must end with `return value;` giving {ty}"),
                );
            }
        }
        lines
    }

    fn returned(
        &mut self,
        value: &crate::syntax::ast::Expr,
        ty: &Ty,
        captures: &mut Vec<String>,
    ) -> Option<String> {
        let l = self.expr(value, Mode::Handler)?;
        let code = self.coerce(&l, ty, &value.span)?;
        add_captures(captures, &l);
        Some(if *ty == Ty::Str && !l.owned {
            format!("String::from({code})")
        } else {
            code
        })
    }

    fn rust_stmt(&mut self, span: &Span, captures: &mut Vec<String>) -> String {
        let text = self.src[span.clone()].trim();
        self.rust_captures(text, captures);
        format!("{{ {text} }}")
    }

    /// Adds the properties, callbacks, functions, components and loop items
    /// Rust text names to a closure's captures.
    pub(super) fn rust_captures(&self, text: &str, captures: &mut Vec<String>) {
        for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            let is_loop = self.local(word).is_some_and(|l| l.is_loop);
            let held = self.local(word).is_none()
                && (self.props.iter().any(|p| p.var == word)
                    || self.callback(word).is_some()
                    || self.func(word).is_some()
                    || matches!(self.named(word), Some(Named::Component(_) | Named::Popup)));
            if (is_loop || held) && !captures.iter().any(|c| c == word) {
                captures.push(word.to_string());
            }
        }
    }
}

/// Adds what code `l` reads or calls to a closure's captures.
pub(super) fn add_captures(captures: &mut Vec<String>, l: &super::expr::Lowered) {
    for name in l.props.iter().chain(&l.loops).chain(&l.captures) {
        if !captures.contains(name) {
            captures.push(name.clone());
        }
    }
}

/// `{ let a = a.clone(); closure }`, or the closure alone.
pub(super) fn capturing(captures: &[String], closure: String) -> String {
    if captures.is_empty() {
        return closure;
    }
    let mut outer: Vec<String> = captures
        .iter()
        .map(|c| format!("let {c} = {c}.clone();"))
        .collect();
    outer.push(closure);
    block(&outer)
}

/// A closure body: one expression, or a block.
pub(super) fn tail(prelude: Vec<String>, lines: Vec<String>) -> String {
    match (prelude.is_empty(), lines.as_slice()) {
        (true, [one]) => one.trim_end_matches(';').to_string(),
        _ => block(&[prelude, lines].concat()),
    }
}

/// The closure's parameter pattern, and the lines turning the builder's
/// arguments into the handler's parameters.
pub(super) fn closure_params(args: Args, params: &[Ty], names: &[String]) -> (String, Vec<String>) {
    let unnamed = || vec!["_"; params.len()].join(", ");
    match (args, names) {
        (_, []) => (unnamed(), Vec::new()),
        (Args::Direct, names) => (names.join(", "), Vec::new()),
        // Text arrives owned (`String`); the handler reads it as `&str`.
        (Args::Owned, names) => {
            let prelude = names
                .iter()
                .zip(params)
                .filter(|(_, ty)| **ty == Ty::Str)
                .map(|(n, _)| format!("let {n} = {n}.as_str();"))
                .collect();
            (names.join(", "), prelude)
        }
        (Args::Index, [index, ..]) => (
            names.join(", "),
            vec![format!("let {index} = {index} as i32;")],
        ),
        (Args::Point, [x, y]) => (
            "__lipos_point".into(),
            vec![format!(
                "let ({x}, {y}) = (__lipos_point.x, __lipos_point.y);"
            )],
        ),
        _ => (unnamed(), Vec::new()),
    }
}

/// `h` with `return false;` at its end.
fn returning_false(h: &Handler) -> Handler {
    use crate::syntax::ast::{Expr, ExprKind};
    let mut h = h.clone();
    h.body.push(Stmt::Return(Expr {
        kind: ExprKind::Bool(false),
        span: h.name.span.clone(),
    }));
    h
}

impl Lower<'_> {
    /// `if cond { .. } else { .. }` among a handler's statements.
    fn if_stmt(
        &mut self,
        cond: &crate::syntax::ast::Expr,
        then: &[Stmt],
        otherwise: &[Stmt],
        at: &Span,
        captures: &mut Vec<String>,
    ) -> Option<String> {
        if let Some(Stmt::Return(v)) = then
            .iter()
            .chain(otherwise)
            .find(|s| matches!(s, Stmt::Return(_)))
        {
            self.error(
                v.span.clone(),
                "`return` is the handler's last statement, outside any `if`: compute the \
                 result in a conditional (`return c ? a : b;`)",
            );
            return None;
        }
        let l = self.expr(cond, Mode::Handler)?;
        let c = self.coerce(&l, &Ty::Bool, &cond.span)?;
        add_captures(captures, &l);
        let then = self.body(then, None, at, captures);
        let mut code = format!("if {c} {}", block(&then));
        if !otherwise.is_empty() {
            let other = self.body(otherwise, None, at, captures);
            code = format!("{code} else {}", block(&other));
        }
        Some(code)
    }
}
