// SPDX-License-Identifier: MIT OR Apache-2.0
//! Names the generated Rust declares must be valid, unique and unable to
//! collide with what it imports.

use super::{widgets, Lower};
use crate::syntax::ast::{Component, Name, Property};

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
    "Box",
    "Color",
    "FlexItem",
    "FlexWrap",
    "IntoNode",
    "Justify",
    "Length",
    "Node",
    "Signal",
    "String",
    "TextSpan",
    "ToString",
    "Vec",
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
    } else if name.text.starts_with("__lps") {
        lower.error(
            name.span.clone(),
            "names starting with `__lps` are reserved for generated code",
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
