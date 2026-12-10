//! Text documents: `RichText { spans: f; }` → `ui::rich_text(super::f())` and
//! `Markdown { text: self.doc; }` → `ui::markdown(&doc)`.

use super::binding::{color_arg, f32_arg, value_arg, Kind};
use super::canvas::is_ident;
use super::emit::call;
use super::Ctx;
use crate::ast::{BindingMode, Element, Expr};
use crate::eval::{compile_expr, ExprCtx};
use std::prelude::v1::*;

/// `ui::rich_text(..)`; spans come from Rust (`.lps` has no span type): a bare
/// name calls that function of the including module, a call or path is used
/// as written. Properties and a missing `spans` are reported.
pub(super) fn rich_text(
    ctx: &Ctx,
    elem: &Element,
    calls: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> String {
    let get = |name: &str| elem.bindings.iter().find(|b| b.property == name);
    if let Some(b) = get("line_spacing") {
        calls.push(format!(".line_spacing({})", f32_arg(b)));
    }
    if let Some(b) = get("color") {
        calls.push(format!(".color({})", color_arg(b)));
    }
    let empty = "alloc::vec::Vec::<TextSpan>::new()".to_string();
    let Some(b) = get("spans") else {
        errors.push(format!(
            "RichText at line {} needs `spans: <fn() -> Vec<TextSpan>>`",
            elem.span.line
        ));
        return call("ui::rich_text", &[empty]);
    };
    let spans = match &b.value {
        Expr::Ident(name) if ctx.prop(name).is_none() && is_ident(name) => {
            format!("super::{name}()")
        }
        Expr::Raw(raw) if is_ident(raw.text.trim()) && ctx.prop(raw.text.trim()).is_none() => {
            format!("super::{}()", raw.text.trim())
        }
        Expr::FnCall(..) => compile_expr(&b.value, ExprCtx::BuildFn),
        Expr::Raw(raw) if !raw.text.contains("self") => raw.text.trim().to_string(),
        _ => {
            errors.push(format!(
                "RichText spans at line {} must name a Rust function returning Vec<TextSpan>",
                b.span.line
            ));
            empty
        }
    };
    call("ui::rich_text", &[spans])
}

/// `ui::markdown(..)` over a string property or literal.
pub(super) fn markdown(
    ctx: &Ctx,
    elem: &Element,
    calls: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> String {
    let get = |name: &str| elem.bindings.iter().find(|b| b.property == name);
    if let Some(b) = get("font_scale") {
        calls.push(format!(".font_scale({})", f32_arg(b)));
    }
    let text = get("text");
    if let Some(b) = text.filter(|b| b.mode == BindingMode::TwoWay) {
        errors.push(format!(
            "two-way binding (@=) at line {} works only on TextEdit, Slider and CheckBox",
            b.span.line
        ));
    }
    call("ui::markdown", &[value_arg(ctx, text, Kind::Str)])
}
