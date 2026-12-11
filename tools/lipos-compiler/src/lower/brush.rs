// SPDX-License-Identifier: MIT OR Apache-2.0
//! Brushes: `linear_gradient(angle, colors…)` and the properties every element
//! takes for its box (background, corners, border, drop shadow, opacity,
//! clip), which wrap the element in `ui::Decoration`.

use super::expr::{Lowered, Mode};
use super::ty::Ty;
use super::widgets::{Call, Kind, PropSpec, Slot, Widget};
use super::Lower;
use crate::syntax::ast::{Element, Expr};

/// The box properties of every element, as `Decoration` methods.
pub(crate) const DECORATION: &[PropSpec] = &[
    deco("background", Kind::Brush),
    deco("border_radius", Kind::Float),
    deco("border_width", Kind::Float),
    deco("border_color", Kind::Color),
    deco("opacity", Kind::Float),
    deco("clip", Kind::Bool),
    deco("drop_shadow_color", Kind::Color),
    deco("drop_shadow_blur", Kind::Float),
    deco("drop_shadow_offset_x", Kind::Float),
    deco("drop_shadow_offset_y", Kind::Float),
    deco("enabled", Kind::Bool),
    deco("focusable", Kind::Bool),
    PropSpec {
        name: "padding",
        slot: Slot::Fixed(Kind::Float),
        call: Call::Method("padding"),
    },
    // Last: `Decoration::tooltip` returns the `Tooltip` around the rest.
    deco("tooltip", Kind::Str),
];

const fn deco(name: &'static str, kind: Kind) -> PropSpec {
    PropSpec {
        name,
        slot: Slot::Value(kind),
        call: Call::Method(name),
    }
}

/// Whether `name` is a box property an element whose own properties are
/// `own` does not define itself.
pub(crate) fn is_decoration(name: &str, own: &[&str]) -> bool {
    DECORATION.iter().any(|p| p.name == name) && !own.contains(&name)
}

/// The names of `widget`'s own properties.
pub(crate) fn own_props(widget: &Widget) -> Vec<&'static str> {
    widget.props.iter().map(|p| p.name).collect()
}

impl Lower<'_> {
    /// `linear_gradient(angle, c1, c2, …)`: stops evenly spaced.
    pub(super) fn linear_gradient(
        &mut self,
        e: &Expr,
        args: &[Expr],
        mode: Mode,
    ) -> Option<Lowered> {
        let [angle, colors @ ..] = args else {
            self.error(
                e.span.clone(),
                "`linear_gradient` takes an angle and colors",
            );
            return None;
        };
        if colors.len() < 2 {
            self.error(
                e.span.clone(),
                "`linear_gradient(angle, c1, c2, …)` takes at least two colors",
            );
            return None;
        }
        let a = self.expr(angle, mode)?;
        let a_code = self.coerce(&a, &Ty::Float, &angle.span)?;
        let mut parts = vec![a];
        let mut codes = Vec::new();
        for c in colors {
            let l = self.expr(c, mode)?;
            codes.push(self.coerce(&l, &Ty::Color, &c.span)?);
            parts.push(l);
        }
        let refs: Vec<&Lowered> = parts.iter().collect();
        let code = format!("Paint::linear({a_code}, [{}])", codes.join(", "));
        let mut l = Lowered::compound(code, Ty::Brush, &refs);
        l.atomic = true;
        Some(l)
    }

    /// `code` wrapped in `ui::Decoration` for the box properties `el` sets.
    pub(super) fn decorate(&mut self, el: &Element, own: &[&str], code: String) -> String {
        let mut calls = Vec::new();
        for spec in DECORATION {
            if !is_decoration(spec.name, own) {
                continue;
            }
            let Some(b) = el.bindings.iter().find(|b| b.name.text == spec.name) else {
                continue;
            };
            if let Some(value) = self.slot(b, spec.slot) {
                calls.push(super::emit::call(&format!(".{}", spec.name), &[value]));
            }
        }
        if calls.is_empty() {
            return code;
        }
        super::emit::chain(super::emit::call("ui::Decoration::new", &[code]), &calls)
    }
}

impl Lower<'_> {
    /// `round(x)`, `floor(x)`, `ceil(x)`: a number to the nearest, lower or
    /// higher int.
    pub(super) fn int_of(
        &mut self,
        e: &Expr,
        name: &crate::syntax::ast::Name,
        args: &[Expr],
        mode: Mode,
    ) -> Option<Lowered> {
        let [x] = args else {
            self.error(
                e.span.clone(),
                format!("`{}` takes 1 argument(s)", name.text),
            );
            return None;
        };
        let l = self.expr(x, mode)?;
        let code = self.coerce(&l, &Ty::Float, &x.span)?;
        let code = format!("math::{}({code})", name.text);
        let mut out = Lowered::compound(code, Ty::Int, &[&l]);
        out.atomic = true;
        Some(out)
    }
}
