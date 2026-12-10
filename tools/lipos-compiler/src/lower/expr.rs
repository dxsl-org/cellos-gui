// SPDX-License-Identifier: MIT OR Apache-2.0
//! Typed expressions → Rust expressions.
//!
//! Where a value is read decides what a property reference means:
//! - [`Mode::Fixed`]: the value is computed once while the tree is built;
//!   properties cannot be read (the value would not follow them).
//! - [`Mode::Reactive`]: the code is the body of a `map` closure whose
//!   parameters are the read properties' values (`&T`); the slot follows them.
//! - [`Mode::Handler`]: the code runs in an event handler and reads each
//!   property's current value.

use super::emit::{f32_lit, rust_str};
use super::ty::Ty;
use super::Lower;
use crate::syntax::ast::{Expr, ExprKind, Span, StrPart};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Fixed,
    Reactive,
    Handler,
}

#[derive(Debug, Clone)]
pub(crate) struct Lowered {
    pub code: String,
    pub ty: Ty,
    /// Properties read, in first-use order.
    pub props: Vec<String>,
    /// Loop variables read.
    pub loops: Vec<String>,
    /// An integer literal, which becomes a float literal where one is needed.
    pub int_literal: bool,
    /// Safe as an operand without parentheses.
    pub atomic: bool,
    /// A name `format!` can capture inline (`{count}`).
    pub inline: Option<String>,
    /// The expression is exactly this property (`count` / `self.count`).
    pub prop_ref: Option<String>,
    /// It holds a `rust { .. }` block.
    pub rust: bool,
    /// A string that is already a `String` (not a `&str`).
    pub owned: bool,
}

impl Lowered {
    pub(super) fn leaf(code: String, ty: Ty) -> Self {
        Self {
            code,
            ty,
            props: Vec::new(),
            loops: Vec::new(),
            int_literal: false,
            atomic: true,
            inline: None,
            prop_ref: None,
            rust: false,
            owned: false,
        }
    }

    /// The code, parenthesized unless it is atomic.
    pub fn operand(&self) -> String {
        if self.atomic {
            self.code.clone()
        } else {
            format!("({})", self.code)
        }
    }

    fn absorb(&mut self, other: &Lowered) {
        for p in &other.props {
            if !self.props.contains(p) {
                self.props.push(p.clone());
            }
        }
        for l in &other.loops {
            if !self.loops.contains(l) {
                self.loops.push(l.clone());
            }
        }
        self.rust |= other.rust;
    }

    pub(super) fn compound(code: String, ty: Ty, parts: &[&Lowered]) -> Self {
        let mut out = Self::leaf(code, ty);
        out.atomic = false;
        for p in parts {
            out.absorb(p);
        }
        out
    }
}

impl Lower<'_> {
    /// `e` computed once while building, as a value of `want`.
    pub fn fixed(&mut self, e: &Expr, want: &Ty) -> Option<String> {
        let l = self.expr(e, Mode::Fixed)?;
        self.coerce(&l, want, &e.span)
    }

    /// The code of `l` as a value of `want`: an int becomes a float where a
    /// float is expected; anything else must match.
    pub fn coerce(&mut self, l: &Lowered, want: &Ty, span: &Span) -> Option<String> {
        match (&l.ty, want) {
            (a, b) if a == b => Some(l.code.clone()),
            (Ty::Rust, _) | (_, Ty::Rust) => Some(l.code.clone()),
            (Ty::Int, Ty::Float) if l.int_literal => Some(format!("{}.0", l.code)),
            (Ty::Int, Ty::Float) => Some(format!("({} as f32)", l.operand())),
            (Ty::List(a), Ty::List(b)) if **a == Ty::Int && **b == Ty::Float => {
                Some(format!("{}.map(|v| v as f32)", l.code))
            }
            (have, _) => {
                self.error(span.clone(), format!("expected {want}, found {have}"));
                None
            }
        }
    }

    pub fn expr(&mut self, e: &Expr, mode: Mode) -> Option<Lowered> {
        let lit = |code: String, ty| Some(Lowered::leaf(code, ty));
        match &e.kind {
            ExprKind::Int(n) => {
                let mut l = Lowered::leaf(n.to_string(), Ty::Int);
                l.int_literal = true;
                Some(l)
            }
            ExprKind::Float(f) | ExprKind::Px(f) => lit(f32_lit(*f), Ty::Float),
            ExprKind::Bool(b) => lit(b.to_string(), Ty::Bool),
            ExprKind::Color([r, g, b, 255]) => lit(format!("Color::rgb({r}, {g}, {b})"), Ty::Color),
            ExprKind::Color([r, g, b, a]) => {
                lit(format!("Color::rgba({r}, {g}, {b}, {a})"), Ty::Color)
            }
            ExprKind::Str(parts) => self.string(parts, mode),
            ExprKind::Name(name) | ExprKind::SelfProp(name) => self.name(e, name, mode),
            ExprKind::Path(_) => {
                self.error(
                    e.span.clone(),
                    "a Rust path names a function, where a widget expects one (`paint: \
                     draw::chart;`); for a Rust value write `rust { .. }`",
                );
                None
            }
            ExprKind::Call(name, args) => self.call(e, name, args, mode),
            ExprKind::Unary(op, inner) => self.unary(e, *op, inner, mode),
            ExprKind::Binary(a, op, b) => self.binary(e, a, *op, b, mode),
            ExprKind::Ternary(c, a, b) => self.ternary(c, a, b, mode),
            ExprKind::List(items) => self.list(items, mode),
            ExprKind::Rust(span) => {
                let mut l =
                    Lowered::leaf(format!("{{ {} }}", self.src[span.clone()].trim()), Ty::Rust);
                l.rust = true;
                Some(l)
            }
        }
    }

    fn name(&mut self, e: &Expr, name: &str, mode: Mode) -> Option<Lowered> {
        let self_prop = matches!(e.kind, ExprKind::SelfProp(_));
        if let Some(local) = self.local(name).filter(|_| !self_prop) {
            let mut l = Lowered::leaf(name.to_string(), local.ty.clone());
            l.inline = Some(name.to_string());
            if local.is_loop {
                l.loops.push(name.to_string());
            }
            return Some(l);
        }
        let Some(prop) = self.prop(name) else {
            let message = if self_prop {
                format!("this component has no property `{name}`")
            } else {
                format!("unknown name `{name}`: not a property or variable")
            };
            self.error(e.span.clone(), message);
            return None;
        };
        let ty = prop.ty.clone();
        let code = match (mode, ty.is_copy()) {
            (Mode::Fixed, _) => {
                self.error(
                    e.span.clone(),
                    format!(
                        "property `{name}` cannot be read here: this value is set once, when \
                         the widget is built, and would not follow it"
                    ),
                );
                return None;
            }
            (Mode::Reactive, true) => format!("*{name}"),
            (Mode::Reactive, false) => format!("{name}.as_str()"),
            (Mode::Handler, true) => format!("*{name}.get()"),
            (Mode::Handler, false) => format!("{name}.get().clone()"),
        };
        let mut l = Lowered::leaf(code, ty);
        l.props.push(name.to_string());
        l.prop_ref = Some(name.to_string());
        if mode == Mode::Reactive {
            l.inline = Some(name.to_string());
        }
        Some(l)
    }

    fn string(&mut self, parts: &[StrPart], mode: Mode) -> Option<Lowered> {
        if let [StrPart::Lit(s)] = parts {
            return Some(Lowered::leaf(rust_str(s), Ty::Str));
        }
        let mut format = String::new();
        let mut args = Vec::new();
        let mut pieces = Vec::new();
        for part in parts {
            match part {
                StrPart::Lit(s) => format.push_str(&s.replace('{', "{{").replace('}', "}}")),
                StrPart::Expr(e) => {
                    let l = self.expr(e, mode)?;
                    if !l.ty.is_display() {
                        self.error(e.span.clone(), format!("{} cannot be shown as text", l.ty));
                        return None;
                    }
                    match &l.inline {
                        Some(name) => format.push_str(&format!("{{{name}}}")),
                        None => {
                            format.push_str("{}");
                            args.push(l.code.clone());
                        }
                    }
                    pieces.push(l);
                }
            }
        }
        let mut call = vec![rust_str(&format)];
        call.extend(args);
        let code = format!("format!({})", call.join(", "));
        let refs: Vec<&Lowered> = pieces.iter().collect();
        let mut l = Lowered::compound(code, Ty::Str, &refs);
        l.atomic = true;
        l.owned = true;
        Some(l)
    }
}
