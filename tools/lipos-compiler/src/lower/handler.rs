// SPDX-License-Identifier: MIT OR Apache-2.0
//! Handlers (`clicked => { count += 1; }`) → `move` closures for the builder's
//! callback, capturing clones of the signals they touch.

use super::emit::{block, call};
use super::expr::Mode;
use super::ty::Ty;
use super::widgets::{Args, HandlerSpec, Widget};
use super::Lower;
use crate::syntax::ast::{AssignOp, Element, Handler, Stmt};

impl Lower<'_> {
    /// The `.on_x(closure)` calls for an element's handlers.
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
                let hint = if known.is_empty() {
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
            if let Some(closure) = self.handler(h, spec) {
                calls.push(call(&format!(".{}", spec.method), &[closure]));
            }
        }
        calls
    }

    fn handler(&mut self, h: &Handler, spec: &HandlerSpec) -> Option<String> {
        let names: Vec<String> = match &h.params {
            None => Vec::new(),
            Some(params) if params.len() == spec.params.len() => {
                params.iter().map(|p| p.text.clone()).collect()
            }
            Some(_) => {
                self.error(
                    h.name.span.clone(),
                    format!("`{}` takes {} parameter(s)", spec.name, spec.params.len()),
                );
                return None;
            }
        };
        let scope = self.locals.len();
        if let Some(params) = &h.params {
            for (p, kind) in params.iter().zip(spec.params) {
                self.push_local(p, kind.ty(), false);
            }
        }
        let mut captures: Vec<String> = Vec::new();
        let mut lines = Vec::new();
        for stmt in &h.body {
            if let Some(line) = self.stmt(stmt, &mut captures) {
                lines.push(line);
            }
        }
        self.locals.truncate(scope);

        let (pattern, prelude) = params(spec, &names);
        let body = match (prelude.is_empty(), lines.as_slice()) {
            (true, [one]) => one.trim_end_matches(';').to_string(),
            _ => block(&[prelude, lines].concat()),
        };
        let closure = format!("move |{pattern}| {body}");
        if captures.is_empty() {
            return Some(closure);
        }
        let mut outer: Vec<String> = captures
            .iter()
            .map(|c| format!("let {c} = {c}.clone();"))
            .collect();
        outer.push(closure);
        Some(block(&outer))
    }

    /// One statement, adding the names it uses to `captures`.
    fn stmt(&mut self, stmt: &Stmt, captures: &mut Vec<String>) -> Option<String> {
        let mut capture = |name: &str| {
            if !captures.iter().any(|c| c == name) {
                captures.push(name.to_string());
            }
        };
        let (target, op, value) = match stmt {
            Stmt::Rust(span) => {
                let text = self.src[span.clone()].trim();
                for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
                    let is_loop = self.local(word).is_some_and(|l| l.is_loop);
                    if is_loop || (self.prop(word).is_some() && self.local(word).is_none()) {
                        capture(word);
                    }
                }
                return Some(format!("{{ {text} }}"));
            }
            Stmt::Assign { target, op, value } => (target, *op, value),
        };
        let Some(prop) = self
            .prop(&target.text)
            .filter(|_| self.local(&target.text).is_none())
        else {
            self.error(
                target.span.clone(),
                format!(
                    "`{}` is not a property; only properties can be assigned",
                    target.text
                ),
            );
            return None;
        };
        let (name, ty) = (prop.name.clone(), prop.ty.clone());
        if op != AssignOp::Set && !ty.is_numeric() {
            self.error(
                target.span.clone(),
                format!("`{name}` is {ty}; `+=` and `-=` take numbers"),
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
        capture(&name);
        for p in l.props.iter().chain(&l.loops) {
            capture(p);
        }
        // A value read from a signal is computed before the write borrows it.
        let reads = !l.props.is_empty();
        let line = match op {
            AssignOp::Set if reads => {
                format!("{{\n    let value = {code};\n    {name}.set(value);\n}}")
            }
            AssignOp::Set => format!("{name}.set({code});"),
            AssignOp::Add | AssignOp::Sub => {
                let sym = if op == AssignOp::Add { "+=" } else { "-=" };
                if reads {
                    format!(
                        "{{\n    let delta = {code};\n    {name}.update(|n| *n {sym} delta);\n}}"
                    )
                } else {
                    format!("{name}.update(|n| *n {sym} {code});")
                }
            }
        };
        Some(line)
    }
}

/// The closure's parameter pattern, and the lines turning the builder's
/// arguments into the handler's parameters.
fn params(spec: &HandlerSpec, names: &[String]) -> (String, Vec<String>) {
    let unnamed = || vec!["_"; spec.params.len()].join(", ");
    match (spec.args, names) {
        (_, []) => (unnamed(), Vec::new()),
        (Args::Direct, names) => (names.join(", "), Vec::new()),
        (Args::Index, [index]) => (
            index.clone(),
            vec![format!("let {index} = {index} as i32;")],
        ),
        (Args::Point, [x, y]) => (
            "__lps_point".into(),
            vec![format!("let ({x}, {y}) = (__lps_point.x, __lps_point.y);")],
        ),
        _ => (unnamed(), Vec::new()),
    }
}
