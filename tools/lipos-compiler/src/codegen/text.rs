//! `text:` bindings → the argument of `ui::text(..)`: a literal, the shared
//! string signal, a `map` of the one interpolated property, or a value
//! formatted once.

use super::emit::{desugar_prop_refs, rust_str};
use super::Ctx;
use crate::ast::{Binding, Expr, InterpPart, Literal};
use crate::eval::{compile_expr, eval_binding, ExprCtx, InterpolPart, TypedExpr};
use std::prelude::v1::*;

/// One piece of label text.
enum Piece {
    Lit(String),
    Var(String),
}

/// The argument of `ui::text(..)`, or an error to report.
pub(super) fn text_arg(ctx: &Ctx, binding: Option<&Binding>) -> Result<String, String> {
    let Some(binding) = binding else {
        return Ok(rust_str(""));
    };
    let pieces = match &binding.value {
        Expr::Literal(Literal::Str(s)) => Some(vec![Piece::Lit(s.clone())]),
        Expr::Raw(raw) => typed_pieces(ctx, eval_binding(&raw.text, "", "")),
        Expr::SelfProp(name) | Expr::Ident(name) => Some(vec![Piece::Var(name.clone())]),
        Expr::Interpolated(parts) => parts
            .iter()
            .map(|p| match p {
                InterpPart::Lit(s) => Some(Piece::Lit(s.clone())),
                InterpPart::Expr(e) => match e.as_ref() {
                    Expr::Ident(n) | Expr::SelfProp(n) => Some(Piece::Var(n.clone())),
                    _ => None,
                },
            })
            .collect::<Option<Vec<_>>>(),
        other => {
            let expr = compile_expr(other, ExprCtx::BuildFn);
            return Ok(format!("alloc::string::ToString::to_string(&{expr})"));
        }
    };
    let Some(pieces) = pieces else {
        let raw = match &binding.value {
            Expr::Raw(raw) => desugar_prop_refs(raw.text.trim()),
            _ => {
                return Err(format!(
                    "only property names can be interpolated in text at line {}",
                    binding.span.line
                ))
            }
        };
        return Ok(format!("alloc::string::ToString::to_string(&({raw}))"));
    };
    pieces_arg(ctx, &pieces, binding.span.line)
}

/// Pieces of an evaluated string, or `None` for a non-text expression.
fn typed_pieces(ctx: &Ctx, typed: TypedExpr) -> Option<Vec<Piece>> {
    match typed {
        TypedExpr::StringLit(s) => Some(vec![Piece::Lit(s)]),
        TypedExpr::Interpolated(parts) => Some(
            parts
                .into_iter()
                .map(|p| match p {
                    InterpolPart::Literal(s) => Piece::Lit(s),
                    InterpolPart::Var(v) => Piece::Var(v),
                })
                .collect(),
        ),
        TypedExpr::Ident(name) if ctx.prop(&name).is_some() => Some(vec![Piece::Var(name)]),
        _ => None,
    }
}

/// Properties map their signal so the label follows them; other names
/// (`for` loop variables) are plain values, formatted once.
fn pieces_arg(ctx: &Ctx, pieces: &[Piece], line: u32) -> Result<String, String> {
    let mut props: Vec<&str> = Vec::new();
    let mut locals: Vec<&str> = Vec::new();
    for piece in pieces {
        if let Piece::Var(v) = piece {
            let names = if ctx.prop(v).is_some() {
                &mut props
            } else {
                &mut locals
            };
            if !names.contains(&v.as_str()) {
                names.push(v);
            }
        }
    }
    let format = || rust_str(&format_string(pieces));
    match (props.as_slice(), locals.as_slice()) {
        ([], []) => Ok(rust_str(
            &pieces
                .iter()
                .map(|p| match p {
                    Piece::Lit(s) => s.as_str(),
                    Piece::Var(_) => "",
                })
                .collect::<String>(),
        )),
        ([], [local]) if pieces.len() == 1 => {
            Ok(format!("alloc::string::ToString::to_string({local})"))
        }
        ([], _) => Ok(format!("alloc::format!({})", format())),
        ([prop], []) if pieces.len() == 1 && ctx.prop_ty(prop) == Some("string") => {
            Ok(format!("&{prop}"))
        }
        ([prop], []) => Ok(format!("{prop}.map(|{prop}| alloc::format!({}))", format())),
        ([prop], [local, ..]) => Err(format!(
            "text at line {line} mixes property {prop} with {local}; a label follows at most \
             one property, derive a single signal in Rust instead"
        )),
        (many, _) => Err(format!(
            "text at line {line} interpolates {}; only one property per text is supported, \
             derive a single signal in Rust instead",
            many.join(", ")
        )),
    }
}

/// A `format!` string with each name inlined as `{name}`.
fn format_string(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Lit(s) => s.replace('{', "{{").replace('}', "}}"),
            Piece::Var(v) => format!("{{{v}}}"),
        })
        .collect()
}
