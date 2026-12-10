//! Property bindings → builder arguments.
//!
//! Parity with the Rust builder: a property reference passes the shared signal
//! (`&count`), a literal passes a constant, interpolated text maps its source
//! signal, and an expression is evaluated once when the component is built.

use super::emit::{call, desugar_prop_refs, f32_lit, rust_str};
use super::Ctx;
use crate::ast::{Binding, BindingMode, CallbackBinding, Expr, InterpPart, Literal};
use crate::eval::{compile_expr, eval_binding, eval_callback, AugOp, ExprCtx, TypedExpr};
use std::prelude::v1::*;

/// The Rust type a value widget's property takes.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    F32,
    Bool,
    Str,
    Items,
}

/// The property a binding refers to (`self.count`, `count`), if it names one.
fn prop_ref(ctx: &Ctx, value: &Expr) -> Option<String> {
    let name = match value {
        Expr::SelfProp(name) | Expr::Ident(name) => name.clone(),
        Expr::Raw(raw) => {
            let desugared = desugar_prop_refs(raw.text.trim());
            let inner = desugared.strip_prefix('*')?.strip_suffix(".get()")?;
            inner.to_string()
        }
        _ => return None,
    };
    ctx.prop(&name).map(|_| name)
}

/// The argument for a value widget's main property: the shared signal for a
/// property reference, otherwise a constant of `kind`.
pub(super) fn value_arg(ctx: &Ctx, binding: Option<&Binding>, kind: Kind) -> String {
    let Some(binding) = binding else {
        return match kind {
            Kind::F32 => "0.0".into(),
            Kind::Bool => "false".into(),
            Kind::Str => rust_str(""),
            Kind::Items => "alloc::vec::Vec::<alloc::string::String>::new()".into(),
        };
    };
    if let Some(prop) = prop_ref(ctx, &binding.value) {
        return format!("&{prop}");
    }
    match (&binding.value, kind) {
        (Expr::Literal(Literal::Int(n)), Kind::F32) => f32_lit(*n as f32),
        (Expr::Literal(Literal::Float(f)), Kind::F32) => f32_lit(*f as f32),
        (Expr::Literal(Literal::Str(s)), _) => rust_str(s),
        (Expr::Raw(raw), _) => match eval_binding(&raw.text, "", "") {
            TypedExpr::IntLit(n) if matches!(kind, Kind::F32) => f32_lit(n as f32),
            TypedExpr::LengthLit(f) => f32_lit(f),
            TypedExpr::StringLit(s) => rust_str(&s),
            _ => desugar_prop_refs(raw.text.trim()),
        },
        (other, _) => compile_expr(other, ExprCtx::BuildFn),
    }
}

/// A numeric builder argument (`padding: 16px`, `item_height: 20.5`).
pub(super) fn f32_arg(binding: &Binding) -> String {
    match &binding.value {
        Expr::Literal(Literal::Int(n)) => f32_lit(*n as f32),
        Expr::Literal(Literal::Float(f)) => f32_lit(*f as f32),
        Expr::Raw(raw) => match eval_binding(&raw.text, &binding.property, "") {
            TypedExpr::IntLit(n) => f32_lit(n as f32),
            TypedExpr::LengthLit(f) => f32_lit(f),
            _ => desugar_prop_refs(raw.text.trim()),
        },
        other => compile_expr(other, ExprCtx::BuildFn),
    }
}

/// A colour builder argument (`color: #00ff00`).
pub(super) fn color_arg(binding: &Binding) -> String {
    match &binding.value {
        Expr::Raw(raw) => match eval_binding(&raw.text, "color", "") {
            TypedExpr::ColorLit { r, g, b } => format!("Color::rgb({r}, {g}, {b})"),
            _ => desugar_prop_refs(raw.text.trim()),
        },
        other => compile_expr(other, ExprCtx::BuildFn),
    }
}

/// Plain text of a binding that must be a string literal, if it is one.
pub(super) fn literal_str(binding: &Binding) -> Option<String> {
    match &binding.value {
        Expr::Literal(Literal::Str(s)) => Some(s.clone()),
        Expr::Raw(raw) => match eval_binding(&raw.text, "", "") {
            TypedExpr::StringLit(s) => Some(s),
            _ => None,
        },
        Expr::Interpolated(parts) => parts
            .iter()
            .map(|p| match p {
                InterpPart::Lit(s) => Some(s.as_str()),
                InterpPart::Expr(_) => None,
            })
            .collect(),
        _ => None,
    }
}

impl Ctx<'_> {
    /// The `.on_click(..)` argument for a `clicked => { .. }` handler: a
    /// `move` closure over clones of the properties the body mentions.
    pub(super) fn click_handler(&self, callbacks: &[CallbackBinding]) -> Option<String> {
        let clicked = callbacks.iter().find(|c| c.name == "clicked")?;
        // `eval_callback` recognises `<name> += <int>`; anything else is Rust.
        let body = match eval_callback(&clicked.body) {
            TypedExpr::AugAssign { name, op, rhs } if self.prop(&name).is_some() => {
                let op = match op {
                    AugOp::Add => "+=",
                    AugOp::Sub => "-=",
                    AugOp::Mul => "*=",
                    AugOp::Div => "/=",
                };
                let rhs = match (*rhs, self.prop_ty(&name)) {
                    (TypedExpr::IntLit(n), Some("float" | "length")) => f32_lit(n as f32),
                    (TypedExpr::IntLit(n), _) => n.to_string(),
                    _ => unreachable!("eval_callback matches integer right-hand sides only"),
                };
                format!("{name}.update(|n| *n {op} {rhs})")
            }
            _ => format!("{{ {} }}", desugar_prop_refs(clicked.body.trim())),
        };
        let captured: Vec<&str> = self
            .props
            .iter()
            .map(|p| p.name.as_str())
            .filter(|p| mentions(&body, p))
            .collect();
        if captured.is_empty() {
            return Some(format!("move || {body}"));
        }
        let mut lines: Vec<String> = captured
            .iter()
            .map(|p| format!("let {p} = {p}.clone();"))
            .collect();
        lines.push(format!("move || {body}"));
        Some(format!(
            "{{\n{}\n}}",
            super::emit::indent(&lines.join("\n"))
        ))
    }
}

/// Whether `code` uses the identifier `name` (as a whole word).
fn mentions(code: &str, name: &str) -> bool {
    code.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| word == name)
}

impl Ctx<'_> {
    /// `builder(arg)` for a widget showing one value; `@=` needs a property,
    /// because the widget writes its edits back into that signal.
    pub(super) fn value_widget(
        &self,
        builder: &str,
        binding: Option<&Binding>,
        kind: Kind,
        errors: &mut Vec<String>,
    ) -> String {
        let arg = value_arg(self, binding, kind);
        if let Some(b) = binding.filter(|b| b.mode == BindingMode::TwoWay) {
            let editable =
                matches!(kind, Kind::F32 | Kind::Bool | Kind::Str) && builder != "ui::progress";
            if !editable {
                errors.push(format!(
                    "two-way binding (@=) at line {} works only on TextEdit, Slider and CheckBox",
                    b.span.line
                ));
            } else if !arg.starts_with('&') {
                errors.push(format!(
                    "two-way binding (@=) at line {} needs a property to write back to",
                    b.span.line
                ));
            }
        }
        call(builder, &[arg])
    }
}
