//! `Canvas { paint: draw; width: 200px; redraw: self.data; }` →
//! `ui::drawing(super::draw).width(200.0).redraw_on(&data)`.

use super::binding::{f32_arg, value_arg, Kind};
use super::emit::call;
use super::{flex::raw_text, Ctx};
use crate::ast::Element;
use std::prelude::v1::*;

/// The canvas builder call; pushes its modifiers to `calls`.
pub(super) fn canvas(
    ctx: &Ctx,
    elem: &Element,
    calls: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> String {
    let get = |name: &str| elem.bindings.iter().find(|b| b.property == name);
    for prop in ["width", "height"] {
        if let Some(b) = get(prop) {
            calls.push(format!(".{prop}({})", f32_arg(b)));
        }
    }
    if let Some(b) = get("redraw") {
        match value_arg(ctx, Some(b), Kind::F32) {
            arg if arg.starts_with('&') => calls.push(format!(".redraw_on({arg})")),
            _ => errors.push(format!(
                "Canvas redraw at line {} must name a property",
                b.span.line
            )),
        }
    }
    let paint = match get("paint").map(|b| raw_text(&b.value)) {
        // A bare name is a function of the module that includes the component.
        Some(name) if is_ident(&name) => format!("super::{name}"),
        Some(path) if !path.is_empty() => path,
        _ => {
            errors.push(format!(
                "Canvas at line {} needs `paint: <fn(&mut RenderCtx, Rect)>`",
                elem.span.line
            ));
            "|_, _| {}".to_string()
        }
    };
    call("ui::drawing", &[paint])
}

pub(super) fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(|c: char| c.is_ascii_digit())
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}
