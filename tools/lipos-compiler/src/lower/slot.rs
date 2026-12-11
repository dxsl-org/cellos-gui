// SPDX-License-Identifier: MIT OR Apache-2.0
//! A widget property's binding → the code its builder call takes, by the
//! property's [`Slot`].

use super::expr::{Lowered, Mode};
use super::ty::Ty;
use super::widgets::{Kind, Slot};
use super::{Conv, Lower};
use crate::syntax::ast::{Binding, Expr, ExprKind};

impl Kind {
    pub fn ty(self) -> Ty {
        match self {
            Kind::Int => Ty::Int,
            Kind::Float => Ty::Float,
            Kind::Str => Ty::Str,
            Kind::Bool => Ty::Bool,
            Kind::Color => Ty::Color,
            Kind::Brush => Ty::Brush,
            Kind::KeyEvent => Ty::Struct(String::from(super::types::KEY_EVENT)),
            Kind::Count => Ty::Int,
            Kind::Date => Ty::Struct(String::from("Date")),
            Kind::Time => Ty::Struct(String::from("Time")),
            Kind::StrList => Ty::List(Box::new(Ty::Str)),
        }
    }
}

/// The type and holding of a widget property the widget writes back, which
/// is what a named element exposes as a member (`input.text`).
pub(crate) fn exposed(slot: Slot) -> Option<(Ty, Conv)> {
    match slot {
        Slot::Bound(kind) | Slot::Signal(kind) | Slot::Out(kind) => Some((kind.ty(), Conv::Plain)),
        Slot::Index => Some((Ty::Int, Conv::Index)),
        _ => None,
    }
}

impl Lower<'_> {
    /// The builder code for `binding` of a property taking `slot`, or `None`
    /// after reporting why it does not fit.
    pub fn slot(&mut self, binding: &Binding, slot: Slot) -> Option<String> {
        if let Some(code) = self.slot_override(binding) {
            return Some(code);
        }
        let value = &binding.value;
        if binding.two_way && matches!(slot, Slot::Index) {
            self.error(
                binding.name.span.clone(),
                format!(
                    "`{0}` is an index the widget keeps (-1 for none) and cannot be shared with \
                     `@=`; name the element (`as rows`) and read or set `rows.{0}`",
                    binding.name.text
                ),
            );
            return None;
        }
        if binding.two_way && !matches!(slot, Slot::Bound(_) | Slot::Signal(_) | Slot::Out(_)) {
            self.error(
                binding.name.span.clone(),
                format!(
                    "`{}` cannot be bound with `@=`: the widget does not write it back",
                    binding.name.text
                ),
            );
            return None;
        }
        match slot {
            Slot::Index => self
                .fixed(value, &Ty::Int)
                .map(|v| format!("Signal::new(usize::try_from({v}).ok())")),
            Slot::Value(kind) => self.reactive(value, kind, false),
            Slot::Bound(kind) if binding.two_way => {
                self.shared(value, kind).map(|p| format!("&{p}"))
            }
            Slot::Bound(kind) => self.reactive(value, kind, true),
            Slot::Signal(kind) | Slot::Out(kind) if binding.two_way => {
                self.shared(value, kind).map(|p| format!("{p}.clone()"))
            }
            Slot::Out(_) => {
                self.error(
                    binding.name.span.clone(),
                    format!(
                        "the widget sets `{0}`: share a property with it (`{0} @= p;`), or name the \
                         element and read `name.{0}`",
                        binding.name.text
                    ),
                );
                None
            }
            Slot::Signal(kind) => {
                if let Some(p) = self.prop_name(value) {
                    self.error(
                        value.span.clone(),
                        format!(
                            "the widget writes `{}` back: share `{p}` with `@=`, or give a \
                             starting value",
                            binding.name.text
                        ),
                    );
                    return None;
                }
                let v = self.fixed_kind(value, kind)?;
                Some(format!("Signal::new({})", owned(&v, kind)))
            }
            // Builders take `impl Into<String>`, so text stays a `&str` here.
            Slot::Fixed(kind) => self.fixed_kind(value, kind).map(|v| match kind {
                Kind::StrList => owned(&v, kind),
                _ => v,
            }),
            Slot::Length => match &value.kind {
                ExprKind::Name(k) if k == "fill" => Some("Length::Fill".into()),
                ExprKind::Name(k) if k == "shrink" => Some("Length::Shrink".into()),
                _ => self.fixed(value, &Ty::Float),
            },
            Slot::Enum(ty, variants) => {
                let keyword = match &value.kind {
                    ExprKind::Name(k) => variants.iter().find(|(kw, _)| kw == k),
                    _ => None,
                };
                if keyword.is_none() {
                    let options: Vec<&str> = variants.iter().map(|(k, _)| *k).collect();
                    self.error(
                        value.span.clone(),
                        format!("expected one of: {}", options.join(", ")),
                    );
                }
                keyword.map(|(_, variant)| format!("{ty}::{variant}"))
            }
            Slot::Function => self.rust_item(value, false),
            Slot::RustValue => self.rust_item(value, true),
            Slot::Rows => self.table_rows(value),
            Slot::Asset(kind) => self.asset(value, kind),
            // The element emits these: they are not one argument.
            Slot::Flag | Slot::Redraw => {
                unreachable!("flags and redraw are emitted by the element")
            }
        }
    }

    /// The property `e` names exactly, if any.
    pub fn prop_name(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::SelfProp(n) => self.prop(n).map(|_| n.clone()),
            ExprKind::Name(n) if self.local(n).is_none() => self.prop(n).map(|_| n.clone()),
            _ => None,
        }
    }

    /// The property a two-way binding shares; it must have the slot's type.
    pub(super) fn shared(&mut self, e: &Expr, kind: Kind) -> Option<String> {
        let Some(p) = self.prop_name(e) else {
            self.error(e.span.clone(), "`@=` shares a property: write its name");
            return None;
        };
        let ty = self.prop(&p).map(|p| p.ty.clone())?;
        if ty != kind.ty() {
            self.error(
                e.span.clone(),
                format!("`{p}` is {ty}; this binding needs {}", kind.ty()),
            );
            return None;
        }
        Some(p)
    }

    fn fixed_kind(&mut self, e: &Expr, kind: Kind) -> Option<String> {
        if kind == Kind::StrList {
            if let Some(code) = self.rust_list(e) {
                return Some(code);
            }
        }
        let l = self.expr(e, Mode::Fixed)?;
        let code = self.coerce(&l, &kind.ty(), &e.span)?;
        Some(match kind {
            Kind::Count if !l.int_literal => format!("usize::try_from({code}).unwrap_or(0)"),
            _ => code,
        })
    }

    /// A value that follows the properties it reads: the shared signal for a
    /// bare property, a constant when it reads none, else a `map` of them.
    /// `copy` gives a bare property's widget its own signal (the widget writes
    /// into it, and must not write into the property).
    pub fn reactive(&mut self, e: &Expr, kind: Kind, copy: bool) -> Option<String> {
        if kind == Kind::StrList {
            if let Some(code) = self.rust_list(e) {
                return Some(code);
            }
        }
        let l = self.expr(e, Mode::Reactive)?;
        if l.rust && !l.props.is_empty() {
            self.error(
                e.span.clone(),
                "a binding with `rust { .. }` cannot also read properties; read the signals \
                 inside the block (`rust { count.map(..) }`)",
            );
            return None;
        }
        let want = kind.ty();
        if let Some(p) = l.prop_ref.as_ref().filter(|_| l.ty == want) {
            let body = if want.is_copy() {
                format!("*{p}")
            } else {
                format!("{p}.clone()")
            };
            return Some(if copy {
                format!("{p}.map(|{p}| {body})")
            } else {
                format!("&{p}")
            });
        }
        let code = self.coerce(&l, &want, &e.span)?;
        if l.props.is_empty() {
            return Some(if kind == Kind::StrList {
                owned(&code, kind)
            } else {
                code
            });
        }
        let body = match kind {
            Kind::Str if !l.owned => format!("String::from({code})"),
            Kind::StrList => owned(&code, kind),
            _ => code,
        };
        Some(mapped(&l, &body))
    }

    /// A Rust item in a `Function`/`RustValue` slot: `name`, `a::b`, or
    /// `rust { .. }`; a value slot calls the function.
    pub(super) fn rust_item(&mut self, e: &Expr, call: bool) -> Option<String> {
        let path = match &e.kind {
            ExprKind::Name(n) if self.prop(n).is_none() && self.local(n).is_none() => n.clone(),
            ExprKind::Path(p) => p.join("::"),
            ExprKind::Rust(span) => {
                return Some(format!("{{ {} }}", self.src[span.clone()].trim()))
            }
            _ => {
                self.error(
                    e.span.clone(),
                    "this takes the name of a Rust function (`name` or `module::name`) or a \
                     `rust { .. }` block",
                );
                return None;
            }
        };
        Some(if call { format!("{path}()") } else { path })
    }

    /// A string list given as a Rust function or block.
    fn rust_list(&mut self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Name(n) if self.prop(n).is_none() && self.local(n).is_none() => {
                self.rust_item(e, true)
            }
            ExprKind::Path(_) | ExprKind::Rust(_) => self.rust_item(e, true),
            _ => None,
        }
    }
}

/// Owned text for a builder that takes `String`/`Vec<String>`: a literal
/// array of `&str` becomes a `Vec<String>`.
fn owned(code: &str, kind: Kind) -> String {
    match kind {
        Kind::StrList if code.starts_with('[') => format!("Vec::from({code}.map(String::from))"),
        Kind::Str => format!("String::from({code})"),
        _ => code.to_string(),
    }
}

/// `props[0].zip(&props[1])…map(|pattern| body)`, cloning the loop variables
/// the closure captures.
pub(crate) fn mapped(l: &Lowered, body: &str) -> String {
    let mut receiver = l.props[0].clone();
    let mut pattern = l.props[0].clone();
    for p in &l.props[1..] {
        receiver = format!("{receiver}.zip(&{p})");
        pattern = format!("({pattern}, {p})");
    }
    if l.loops.is_empty() {
        return format!("{receiver}.map(|{pattern}| {body})");
    }
    let mut lines: Vec<String> = l
        .loops
        .iter()
        .map(|v| format!("let {v} = {v}.clone();"))
        .collect();
    lines.push(format!("{receiver}.map(move |{pattern}| {body})"));
    super::emit::block(&lines)
}
