// SPDX-License-Identifier: MIT OR Apache-2.0
//! Names the generated Rust declares must be valid, unique and unable to
//! collide with what it imports.

use super::{widgets, Lower};
use crate::syntax::ast::{Component, Name, Property, TypeDecl, TypeKind};

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "try",
    "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield",
];

/// Types and modules the generated module imports; a component of the same
/// name would clash with them.
const IMPORTED: &[&str] = &[
    "AlignContent",
    "AlignItems",
    "Animated",
    "Box",
    "Callback",
    "Color",
    "CursorIcon",
    "Date",
    "DateLabels",
    "FlexItem",
    "FlexWrap",
    "FocusHandle",
    "FontWeight",
    "HorizontalAlignment",
    "IntoNode",
    "Justify",
    "KeyEvent",
    "Length",
    "ModelRc",
    "Paint",
    "PopupHandle",
    "Node",
    "Rc",
    "Signal",
    "String",
    "TextOverflow",
    "TextSpan",
    "TextWrap",
    "Time",
    "ToString",
    "TreeSlot",
    "Vec",
    "VerticalAlignment",
    "easing",
    "math",
    "ui",
];

/// A name that becomes a Rust identifier: not a keyword, not ours.
pub(super) fn check_rust_name(lower: &mut Lower, name: &Name) {
    if RUST_KEYWORDS.contains(&name.text.as_str()) {
        lower.error(
            name.span.clone(),
            format!(
                "`{}` is a Rust keyword and cannot name anything here",
                name.text
            ),
        );
    } else if name.text.starts_with("__lipos") {
        lower.error(
            name.span.clone(),
            "names starting with `__lipos` are reserved for generated code",
        );
    }
}

pub(super) fn check_component(lower: &mut Lower, comp: &Component, earlier: &[Component]) {
    let name = &comp.name;
    check_rust_name(lower, name);
    if earlier.iter().any(|c| c.name.text == name.text) {
        lower.error(
            name.span.clone(),
            format!("component `{}` is declared twice", name.text),
        );
    } else if widgets::find(&name.text).is_some() {
        lower.error(
            name.span.clone(),
            format!(
                "`{}` is a widget; give the component another name",
                name.text
            ),
        );
    } else if IMPORTED.contains(&name.text.as_str()) {
        lower.error(
            name.span.clone(),
            format!(
                "`{}` is a name the generated code uses; give the component another name",
                name.text
            ),
        );
    } else if lower.types.visible.contains(&name.text) {
        lower.error(
            name.span.clone(),
            format!("`{}` is a type; give the component another name", name.text),
        );
    }
}

/// A struct, enum or extern type name and its variants.
pub(super) fn check_type(lower: &mut Lower, t: &TypeDecl) {
    check_rust_name(lower, &t.name);
    if widgets::find(&t.name.text).is_some() || IMPORTED.contains(&t.name.text.as_str()) {
        lower.error(
            t.name.span.clone(),
            format!(
                "`{}` is a widget or a name the generated code uses; give the type another name",
                t.name.text
            ),
        );
    }
    if let TypeKind::Enum(variants) = &t.kind {
        for v in variants {
            check_rust_name(lower, v);
        }
    }
    if let TypeKind::Struct(fields) = &t.kind {
        for f in fields {
            check_rust_name(lower, &f.name);
        }
    }
}

/// A callback or function name: a valid Rust name, not taken in the component.
pub(super) fn check_member_name(lower: &mut Lower, name: &Name) {
    check_rust_name(lower, name);
    if lower.taken(&name.text) {
        lower.error(
            name.span.clone(),
            format!("`{}` is already a name here", name.text),
        );
    }
}

pub(super) fn check_property(lower: &mut Lower, prop: &Property) {
    check_rust_name(lower, &prop.name);
    if lower.prop(&prop.name.text).is_some() {
        lower.error(
            prop.name.span.clone(),
            format!("property `{}` is declared twice", prop.name.text),
        );
    }
}
