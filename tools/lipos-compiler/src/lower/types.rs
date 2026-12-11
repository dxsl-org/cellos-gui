// SPDX-License-Identifier: MIT OR Apache-2.0
//! Struct, enum and extern types: the definitions a file can see (its own and
//! those it imports), their checks, and the Rust emitted for its own.

use std::collections::{HashMap, HashSet};

use super::emit::{indent, list};
use super::ty::Ty;
use crate::syntax::ast::{File, Name, TypeKind};

#[derive(Clone)]
pub(crate) enum TypeDef {
    Struct(Vec<(String, Ty)>),
    Enum(Vec<String>),
    Opaque,
}

/// The types of one file: every definition its values may carry (imported
/// ones included, also those it does not name), and the names it may write.
#[derive(Clone, Default)]
pub(crate) struct Types {
    pub defs: HashMap<String, TypeDef>,
    pub visible: HashSet<String>,
}

impl Types {
    /// The type a declaration names, if the file can see it.
    pub fn resolve(&self, name: &str) -> Option<Ty> {
        if let Some(row) = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
            // Lists of lists are not in this version.
            return match self.resolve(row)? {
                Ty::Model(_) => None,
                row => Some(Ty::Model(Box::new(row))),
            };
        }
        if let Some(ty) = Ty::from_decl(name) {
            return Some(ty);
        }
        if !self.visible.contains(name) {
            return BUILT_IN
                .contains(&name)
                .then(|| Ty::Struct(name.to_string()));
        }
        Some(match self.defs.get(name)? {
            TypeDef::Struct(_) => Ty::Struct(name.to_string()),
            TypeDef::Enum(_) => Ty::Enum(name.to_string()),
            TypeDef::Opaque => Ty::Opaque(name.to_string()),
        })
    }

    pub fn fields(&self, ty: &Ty) -> Option<&[(String, Ty)]> {
        match (ty, ty_name(ty).and_then(|n| self.defs.get(n))) {
            (Ty::Struct(_), Some(TypeDef::Struct(fields))) => Some(fields),
            (Ty::Struct(n), None) if n == KEY_EVENT => Some(key_event_fields()),
            (Ty::Struct(n), None) if n == "Date" => Some(date_fields()),
            (Ty::Struct(n), None) if n == "Time" => Some(time_fields()),
            _ => None,
        }
    }

    pub fn variants(&self, name: &str) -> Option<&[String]> {
        match self.defs.get(name) {
            Some(TypeDef::Enum(v)) => Some(v),
            _ => None,
        }
    }
}

fn ty_name(ty: &Ty) -> Option<&str> {
    match ty {
        Ty::Struct(n) | Ty::Enum(n) | Ty::Opaque(n) => Some(n),
        _ => None,
    }
}

/// Adds `file`'s own type declarations to `types`; returns the problems as
/// `(span, message)`.
pub(crate) fn declare(file: &File, types: &mut Types) -> Vec<(crate::syntax::ast::Span, String)> {
    let mut errors = Vec::new();
    for t in &file.types {
        if types.visible.contains(&t.name.text) {
            errors.push((
                t.name.span.clone(),
                format!("`{}` is declared twice", t.name.text),
            ));
            continue;
        }
        types.visible.insert(t.name.text.clone());
        // Fields are typed once every name of the file is known; until then
        // only the kind of each type is.
        let kind = match &t.kind {
            TypeKind::Struct(_) => TypeDef::Struct(Vec::new()),
            TypeKind::Enum(_) => TypeDef::Enum(Vec::new()),
            TypeKind::Opaque => TypeDef::Opaque,
        };
        types.defs.insert(t.name.text.clone(), kind);
    }
    for t in &file.types {
        let def = match &t.kind {
            TypeKind::Opaque => TypeDef::Opaque,
            TypeKind::Enum(variants) => {
                let mut names: Vec<String> = Vec::new();
                for v in variants {
                    if names.contains(&v.text) {
                        errors.push((
                            v.span.clone(),
                            format!("variant `{}` is declared twice", v.text),
                        ));
                    }
                    names.push(v.text.clone());
                }
                TypeDef::Enum(names)
            }
            TypeKind::Struct(fields) => {
                let mut typed = Vec::new();
                for f in fields {
                    if typed.iter().any(|(n, _): &(String, Ty)| *n == f.name.text) {
                        errors.push((
                            f.name.span.clone(),
                            format!("field `{}` is declared twice", f.name.text),
                        ));
                        continue;
                    }
                    match types.resolve(&f.ty.text) {
                        Some(Ty::Model(_)) => errors.push((
                            f.ty.span.clone(),
                            "a struct field cannot be a list; make the list a property".into(),
                        )),
                        Some(ty) => typed.push((f.name.text.clone(), ty)),
                        None => errors.push((f.ty.span.clone(), unknown_type(&f.ty.text))),
                    }
                }
                TypeDef::Struct(typed)
            }
        };
        types.defs.insert(t.name.text.clone(), def);
    }
    let mut in_cycle: Vec<String> = Vec::new();
    for t in &file.types {
        if in_cycle.contains(&t.name.text) {
            continue;
        }
        if let Some(cycle) = containing_itself(types, &t.name.text) {
            in_cycle.extend(cycle.iter().cloned());
            errors.push((
                t.name.span.clone(),
                format!("a struct cannot contain itself: {}", cycle.join(" → ")),
            ));
        }
    }
    errors
}

/// The message for a type name that is not known here.
pub(crate) fn unknown_type(name: &str) -> String {
    if name == "image" {
        return "images are Rust values: show one with `Image { source: f; }`, `f` returning \
                `Signal<Option<Bitmap>>`"
            .into();
    }
    if name.starts_with("[[") {
        return format!("`{name}` is a list of lists; a list holds one row type, not lists");
    }
    format!(
        "unknown type `{name}`; use int, float, length, string, bool, color or a struct, enum or \
         extern type declared or imported in this file"
    )
}

/// The chain of fields by which struct `name` contains itself, if it does.
fn containing_itself(types: &Types, name: &str) -> Option<Vec<String>> {
    fn walk(types: &Types, target: &str, at: &str, path: &mut Vec<String>) -> bool {
        let Some(TypeDef::Struct(fields)) = types.defs.get(at) else {
            return false;
        };
        for (_, ty) in fields {
            if let Ty::Struct(inner) = ty {
                if inner == target {
                    path.push(inner.clone());
                    return true;
                }
                if !path.contains(inner) {
                    path.push(inner.clone());
                    if walk(types, target, inner, path) {
                        return true;
                    }
                    path.pop();
                }
            }
        }
        false
    }
    let mut path = vec![name.to_string()];
    walk(types, name, name, &mut path).then_some(path)
}

/// The Rust items for `file`'s own struct and enum declarations.
pub(crate) fn emit(file: &File, types: &Types, allow: &str) -> String {
    let mut out = String::new();
    for t in file.types.iter().filter(|t| !t.external) {
        let name = &t.name.text;
        let item = match types.defs.get(name) {
            Some(TypeDef::Struct(fields)) => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|(f, ty)| format!("pub {f}: {}", ty.rust()))
                    .collect();
                format!(
                    "/// Generated from `struct {name}`.\n\
                     #[derive(Clone, Debug, Default, PartialEq)]\n{}",
                    list(&format!("pub struct {name} {{"), &fields, "}")
                )
            }
            Some(TypeDef::Enum(variants)) => {
                let mut lines: Vec<String> = variants.iter().map(|v| v.to_string()).collect();
                if let Some(first) = lines.first_mut() {
                    *first = format!("#[default]\n{first}");
                }
                format!(
                    "/// Generated from `enum {name}`.\n\
                     #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]\n{}",
                    list(&format!("pub enum {name} {{"), &lines, "}")
                )
            }
            _ => continue,
        };
        let module = format!("__lipos_{name}");
        out.push_str(&format!(
            "\n{allow}\nmod {module} {{\n{}\n}}\npub use {module}::{name};\n",
            indent(&format!(
                "use super::*;\nuse ::lipos::__lipos::{{Color, String}};\n\
                 const _: () = ::lipos::__lipos::ABI_V1;\n\n{item}"
            ))
        ));
    }
    out
}

/// A name declared at file level: a component or a type.
pub(crate) fn file_names(file: &File) -> Vec<&Name> {
    file.components
        .iter()
        .map(|c| &c.name)
        .chain(file.types.iter().map(|t| &t.name))
        .collect()
}

/// The built-in struct `KeyArea` handlers receive.
pub(crate) const KEY_EVENT: &str = "KeyEvent";

/// Fields of [`KEY_EVENT`], as `lipos::widgets::KeyEvent` has them.
fn key_event_fields() -> &'static [(String, Ty)] {
    static FIELDS: std::sync::OnceLock<Vec<(String, Ty)>> = std::sync::OnceLock::new();
    FIELDS.get_or_init(|| {
        let (s, b) = (Ty::Str, Ty::Bool);
        [
            ("text", s.clone()),
            ("key", s),
            ("shift", b.clone()),
            ("ctrl", b.clone()),
            ("alt", b.clone()),
            ("logo", b),
        ]
        .into_iter()
        .map(|(n, t)| (String::from(n), t))
        .collect()
    })
}

/// Struct types every file can use: `lipos::date::{Date, Time}`.
pub(crate) const BUILT_IN: &[&str] = &["Date", "Time"];

fn int_fields(names: &[&str]) -> Vec<(String, Ty)> {
    names.iter().map(|n| (String::from(*n), Ty::Int)).collect()
}

/// Fields of `lipos::date::Date`.
fn date_fields() -> &'static [(String, Ty)] {
    static FIELDS: std::sync::OnceLock<Vec<(String, Ty)>> = std::sync::OnceLock::new();
    FIELDS.get_or_init(|| int_fields(&["year", "month", "day"]))
}

/// Fields of `lipos::date::Time`.
fn time_fields() -> &'static [(String, Ty)] {
    static FIELDS: std::sync::OnceLock<Vec<(String, Ty)>> = std::sync::OnceLock::new();
    FIELDS.get_or_init(|| int_fields(&["hour", "minute"]))
}
