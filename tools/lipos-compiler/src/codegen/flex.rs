//! `FlexBox` / `HFlex` / `VFlex` → `ui::flex_row()` / `ui::flex_column()`
//! with one `.child(..)` per child and the flex modifiers.

use super::binding::f32_arg;
use super::Ctx;
use crate::ast::{Element, Expr, Literal};
use crate::eval::{compile_expr, ExprCtx};
use std::prelude::v1::*;

const FLEX: &str = "lipos::node_widgets::flex_box";

/// Maps a `.lps` keyword to an enum variant name; `""` when unknown.
type Variant = fn(&str) -> &'static str;

/// The flex builder; pushes children and modifiers to `calls`.
pub(super) fn flex(ctx: &Ctx, elem: &Element, calls: &mut Vec<String>) -> String {
    let get = |name: &str| elem.bindings.iter().find(|b| b.property == name);
    for child in &elem.children {
        calls.push(super::emit::call(".child", &[ctx.child(child)]));
    }
    for prop in ["gap", "padding"] {
        if let Some(b) = get(prop) {
            calls.push(format!(".{prop}({})", f32_arg(b)));
        }
    }
    if let Some(b) = get("wrap") {
        match raw_text(&b.value).as_str() {
            "wrap" | "Wrap" | "true" => calls.push(".wrap()".into()),
            "wrap_reverse" | "WrapReverse" => {
                calls.push(format!(".wrap_mode({FLEX}::FlexWrap::WrapReverse)"))
            }
            _ => {}
        }
    }
    let variants: [(&str, &str, Variant); 3] = [
        ("align_content", "AlignContent", align_content),
        ("align_items", "AlignItems", align_items),
        ("justify", "Justify", justify),
    ];
    for (prop, ty, variant) in variants {
        if let Some(v) = get(prop).map(|b| variant(&raw_text(&b.value))) {
            if !v.is_empty() {
                calls.push(format!(".{prop}({FLEX}::{ty}::{v})"));
            }
        }
    }
    if elem.name == "VFlex" {
        "ui::flex_column()".into()
    } else {
        "ui::flex_row()".into()
    }
}

/// The source text of a keyword-like binding value (`center`, `draw_chart`).
pub(super) fn raw_text(value: &Expr) -> String {
    match value {
        Expr::Ident(name) => name.clone(),
        Expr::Literal(Literal::Str(s)) => s.clone(),
        // `space-evenly` parses as a subtraction; a keyword has no spaces or
        // parentheses, so drop what the expression printer adds.
        Expr::Raw(raw) => raw.text.split_whitespace().collect(),
        other => compile_expr(other, ExprCtx::BuildFn)
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '(' | ')'))
            .collect(),
    }
}

fn align_content(s: &str) -> &'static str {
    match s {
        "start" | "Start" => "Start",
        "end" | "End" => "End",
        "center" | "Center" => "Center",
        "stretch" | "Stretch" => "Stretch",
        "space_between" | "SpaceBetween" | "space-between" => "SpaceBetween",
        "space_around" | "SpaceAround" | "space-around" => "SpaceAround",
        _ => "",
    }
}

fn align_items(s: &str) -> &'static str {
    match s {
        "start" | "Start" => "Start",
        "end" | "End" => "End",
        "center" | "Center" => "Center",
        "stretch" | "Stretch" => "Stretch",
        _ => "",
    }
}

fn justify(s: &str) -> &'static str {
    match s {
        "start" | "Start" => "Start",
        "end" | "End" => "End",
        "center" | "Center" => "Center",
        "space_between" | "SpaceBetween" | "space-between" => "SpaceBetween",
        "space_around" | "SpaceAround" | "space-around" => "SpaceAround",
        "space_evenly" | "SpaceEvenly" | "space-evenly" => "SpaceEvenly",
        _ => "",
    }
}
