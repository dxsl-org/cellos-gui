// SPDX-License-Identifier: MIT OR Apache-2.0
//! `states { .. }` and `animate p { .. }` inside an element.
//!
//! States become one conditional binding per property they set (the first
//! true state wins, else the element's own binding). An animated property is
//! bound to an `Animated` that follows the binding's value, and the element is
//! wrapped in `ui::Animate` so the app runs it.

use std::borrow::Cow;

use super::brush::DECORATION;
use super::ty::Ty;
use super::widgets::{Kind, Slot, Widget};
use super::Lower;
use crate::syntax::ast::{Binding, Element, Expr, ExprKind};

const EASINGS: &[&str] = &["linear", "ease_in", "ease_out", "ease_in_out"];

/// The variable and setup of one animated property.
pub(super) struct Anim {
    var: String,
    setup: String,
}

impl Lower<'_> {
    /// `el` with its states folded into its bindings (borrowed when it has none).
    pub(super) fn with_states<'e>(&mut self, el: &'e Element) -> Cow<'e, Element> {
        if el.states.is_empty() {
            return Cow::Borrowed(el);
        }
        let mut out = el.clone();
        out.states.clear();
        let mut props: Vec<&Binding> = Vec::new();
        for (i, s) in el.states.iter().enumerate() {
            if el.states[..i].iter().any(|o| o.name.text == s.name.text) {
                self.error(
                    s.name.span.clone(),
                    format!("state `{}` is declared twice", s.name.text),
                );
            }
            for b in &s.bindings {
                if b.two_way {
                    self.error(
                        b.name.span.clone(),
                        "a state sets values with `:`, not `@=`",
                    );
                } else if !props.iter().any(|p| p.name.text == b.name.text) {
                    props.push(b);
                }
            }
        }
        for p in props {
            let Some(base) = out.bindings.iter_mut().find(|b| b.name.text == p.name.text) else {
                self.error(
                    p.name.span.clone(),
                    format!(
                        "a state sets `{0}`; give `{0}` its own value outside the states too",
                        p.name.text
                    ),
                );
                continue;
            };
            let mut value = base.value.clone();
            for s in el.states.iter().rev() {
                if let Some(b) = s.bindings.iter().find(|b| b.name.text == p.name.text) {
                    let span = b.value.span.clone();
                    value = Expr {
                        kind: ExprKind::Ternary(
                            Box::new(s.when.clone()),
                            Box::new(b.value.clone()),
                            Box::new(value),
                        ),
                        span,
                    };
                }
            }
            base.value = value;
        }
        Cow::Owned(out)
    }

    /// Set up `el`'s animations: each animated binding's slot code becomes the
    /// animation's signal (see [`Lower::slot`]).
    pub(super) fn animations(&mut self, el: &Element, widget: Option<&Widget>) -> Vec<Anim> {
        let mut out = Vec::new();
        for a in &el.animations {
            let name = a.prop.text.as_str();
            let own = widget.and_then(|w| w.props.iter().find(|p| p.name == name));
            let spec = own.or_else(|| DECORATION.iter().find(|p| p.name == name));
            let kind = match spec.map(|s| s.slot) {
                Some(Slot::Value(k @ (Kind::Float | Kind::Color | Kind::Brush))) => k,
                Some(Slot::Fixed(_)) => {
                    self.error(
                        a.prop.span.clone(),
                        format!(
                            "`{name}` is set once on this widget, so it cannot be animated; \
                             float, length, color and brush properties that follow values can"
                        ),
                    );
                    continue;
                }
                _ => {
                    self.error(
                        a.prop.span.clone(),
                        format!(
                            "`{name}` cannot be animated; float, length, color and brush \
                             properties that follow values can"
                        ),
                    );
                    continue;
                }
            };
            let Some(b) = el.bindings.iter().find(|b| b.name.text == name) else {
                self.error(
                    a.prop.span.clone(),
                    format!("`animate {name}` needs a binding of `{name}` on the element"),
                );
                continue;
            };
            let follow = if kind == Kind::Brush {
                Kind::Color
            } else {
                kind
            };
            let Some(target) = self.reactive(&b.value, follow, false) else {
                continue;
            };
            let ms = match &a.duration {
                Some(Expr {
                    kind: ExprKind::Int(n),
                    ..
                }) if u32::try_from(*n).is_ok() => n.to_string(),
                Some(d) => match self.fixed(d, &Ty::Int) {
                    Some(code) => format!("u32::try_from({code}).unwrap_or(0)"),
                    None => continue,
                },
                None => "250".into(),
            };
            let easing = match &a.easing {
                Some(e) if EASINGS.contains(&e.text.as_str()) => e.text.clone(),
                Some(e) => {
                    self.error(
                        e.span.clone(),
                        format!("easing is one of: {}", EASINGS.join(", ")),
                    );
                    continue;
                }
                None => "ease_in_out".into(),
            };
            let var = format!("__lipos_anim_{}", self.anim_count);
            self.anim_count += 1;
            let shown = if kind == Kind::Brush {
                format!("{var}.signal().map(|c| Paint::from(*c))")
            } else {
                format!("{var}.signal()")
            };
            self.slot_overrides.push((b.name.span.start, shown));
            out.push(Anim {
                setup: format!("let {var} = Animated::new({target}, {ms}, easing::{easing});"),
                var,
            });
        }
        out
    }

    /// `code` inside `ui::Animate` running `anims`.
    pub(super) fn animated(&mut self, anims: Vec<Anim>, code: String) -> String {
        if anims.is_empty() {
            return code;
        }
        let mut lines: Vec<String> = anims.iter().map(|a| a.setup.clone()).collect();
        let withs: String = anims.iter().map(|a| format!(".with(&{})", a.var)).collect();
        lines.push(format!("ui::Animate::new({code}){withs}"));
        super::emit::block(&lines)
    }

    /// The code an animation put in place of `binding`'s own.
    pub(super) fn slot_override(&self, binding: &Binding) -> Option<String> {
        let at = binding.name.span.start;
        self.slot_overrides
            .iter()
            .find(|(s, _)| *s == at)
            .map(|(_, c)| c.clone())
    }
}
