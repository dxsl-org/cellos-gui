// SPDX-License-Identifier: MIT OR Apache-2.0
//! `a.b` in expressions: members of named elements, enum variants and struct
//! fields; and struct values `Type { field: value }`.

use super::expr::{Lowered, Mode};
use super::ty::Ty;
use super::{Lower, Named};
use crate::syntax::ast::{Expr, ExprKind, Name};

impl Lower<'_> {
    /// `obj.member`: a member of a named element, a variant of an enum, or a
    /// field of a struct value.
    pub(super) fn member(
        &mut self,
        e: &Expr,
        obj: &Name,
        member: &Name,
        mode: Mode,
    ) -> Option<Lowered> {
        let key = format!("{}.{}", obj.text, member.text);
        if self.prop(&key).is_some() {
            return self.read_signal(e, &key, mode);
        }
        if self.named(&obj.text).is_none() && self.types.variants(&obj.text).is_some() {
            return self.variant(obj, member);
        }
        if self.named(&obj.text).is_none()
            && (self.prop(&obj.text).is_some() || self.local(&obj.text).is_some())
        {
            let base = Expr {
                kind: ExprKind::Name(obj.text.clone()),
                span: obj.span.clone(),
            };
            let base = self.expr(&base, mode)?;
            return self.field(base, member);
        }
        let message = self.member_error(obj, &member.text);
        self.error(e.span.clone(), message);
        None
    }

    /// `Status.Online`
    fn variant(&mut self, ty: &Name, variant: &Name) -> Option<Lowered> {
        let variants = self
            .types
            .variants(&ty.text)
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        if variants.contains(&variant.text) {
            if !self.types.visible.contains(&ty.text) {
                self.error(ty.span.clone(), super::types::unknown_type(&ty.text));
                return None;
            }
            let code = format!("{}::{}", ty.text, variant.text);
            return Some(Lowered::leaf(code, Ty::Enum(ty.text.clone())));
        }
        let message = match variants
            .iter()
            .find(|v| v.eq_ignore_ascii_case(&variant.text))
        {
            Some(v) => format!(
                "`{}` has no variant `{}`; did you mean `{}.{v}`?",
                ty.text, variant.text, ty.text
            ),
            None => format!(
                "`{}` has no variant `{}`; it has {}",
                ty.text,
                variant.text,
                variants.join(", ")
            ),
        };
        self.error(variant.span.clone(), message);
        None
    }

    /// `base.field` of a struct value.
    pub(super) fn field(&mut self, base: Lowered, field: &Name) -> Option<Lowered> {
        let Some(fields) = self.types.fields(&base.ty).map(<[_]>::to_vec) else {
            let message = match &base.ty {
                Ty::Opaque(n) => format!("`{n}` is an `extern type`; .lipos cannot read into it"),
                other => format!("{other} has no fields"),
            };
            self.error(field.span.clone(), message);
            return None;
        };
        let Some(ty) = fields
            .iter()
            .find(|(n, _)| *n == field.text)
            .map(|(_, t)| t.clone())
        else {
            let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
            let message = format!(
                "{} has no field `{}`; it has {}",
                base.ty,
                field.text,
                names.join(", ")
            );
            self.error(field.span.clone(), message);
            return None;
        };
        let f = &field.text;
        let (code, place, owned) = match &base.place {
            // Borrowed in place: read the field without cloning the struct.
            Some(p) => {
                let at = format!("{p}.{f}");
                match &ty {
                    Ty::Str => (format!("{at}.as_str()"), None, false),
                    Ty::Struct(_) | Ty::Opaque(_) => (format!("{at}.clone()"), Some(at), false),
                    _ => (at, None, false),
                }
            }
            // An owned value: move the field out of it.
            None => (format!("{}.{f}", base.operand()), None, ty == Ty::Str),
        };
        let mut l = Lowered::compound(code, ty, &[&base]);
        l.atomic = true;
        l.place = place;
        l.owned = owned;
        Some(l)
    }

    /// `Type { field: value, .. }`; fields left out take their default.
    pub(super) fn struct_value(
        &mut self,
        name: &Name,
        given: &[(Name, Expr)],
        mode: Mode,
    ) -> Option<Lowered> {
        let ty = match self.types.resolve(&name.text) {
            Some(ty @ Ty::Struct(_)) => ty,
            Some(other) => {
                self.error(
                    name.span.clone(),
                    format!("{other} is not a struct; only structs are built with `{{ .. }}`"),
                );
                return None;
            }
            None => {
                self.error(name.span.clone(), super::types::unknown_type(&name.text));
                return None;
            }
        };
        let fields = self
            .types
            .fields(&ty)
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        let mut inits = Vec::new();
        let mut parts = Vec::new();
        for (i, (f, value)) in given.iter().enumerate() {
            if given[..i].iter().any(|(o, _)| o.text == f.text) {
                self.error(f.span.clone(), format!("field `{}` is given twice", f.text));
                continue;
            }
            let Some((_, fty)) = fields.iter().find(|(n, _)| *n == f.text) else {
                let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
                self.error(
                    f.span.clone(),
                    format!(
                        "{ty} has no field `{}`; it has {}",
                        f.text,
                        names.join(", ")
                    ),
                );
                continue;
            };
            let l = self.expr(value, mode)?;
            let code = self.coerce(&l, fty, &value.span)?;
            let code = if *fty == Ty::Str && !l.owned {
                format!("String::from({code})")
            } else {
                code
            };
            inits.push(format!("{}: {code}", f.text));
            parts.push(l);
        }
        if given.len() < fields.len() {
            inits.push("..Default::default()".into());
        }
        let code = if inits.is_empty() {
            format!("{} {{}}", name.text)
        } else {
            format!("{} {{ {} }}", name.text, inits.join(", "))
        };
        let refs: Vec<&Lowered> = parts.iter().collect();
        let mut l = Lowered::compound(code, ty, &refs);
        l.atomic = true;
        Some(l)
    }

    /// Why `obj.member` names nothing.
    pub(super) fn member_error(&self, obj: &Name, member: &str) -> String {
        let o = obj.text.as_str();
        match self.named(o) {
            Some(Named::Widget(w)) => {
                let members: Vec<&str> = w
                    .props
                    .iter()
                    .filter(|p| super::slot::exposed(p.slot).is_some())
                    .map(|p| p.name)
                    .collect();
                if members.is_empty() {
                    format!("{} has no members to read or set", w.name)
                } else {
                    format!(
                        "{} has no member `{member}`; it has {}",
                        w.name,
                        members.join(", ")
                    )
                }
            }
            Some(Named::Component(c)) => {
                format!("`{member}` is not a `pub property` of component `{c}`")
            }
            Some(Named::Popup) => format!(
                "a PopupWindow has no members; call `{o}.show()`, `{o}.show_at(x, y)` or \
                 `{o}.close()`"
            ),
            None if self.hidden.iter().any(|h| h == o) => format!(
                "`{o}` is declared inside a `for` body or an `if` branch and is only visible there"
            ),
            None if self.prop(o).is_some() || self.local(o).is_some() => {
                format!("`{o}` is a value, not a named element; it has no members")
            }
            None if o == "root" => format!("the component itself is `self`: write `self.{member}`"),
            None => format!("unknown element name `{o}`; name an element with `Element as {o}`"),
        }
    }
}
