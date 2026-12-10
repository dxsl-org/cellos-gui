// SPDX-License-Identifier: MIT OR Apache-2.0
//! `.lps` value types and how they appear in Rust.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ty {
    Int,
    /// `float` and `length` (pixels): both `f32`.
    Float,
    Str,
    Bool,
    Color,
    List(Box<Ty>),
    /// The value of a `rust { .. }` block: checked by rustc, not here.
    Rust,
}

impl Ty {
    /// The type a property declaration names.
    pub fn from_decl(name: &str) -> Option<Ty> {
        Some(match name {
            "int" => Ty::Int,
            "float" | "length" => Ty::Float,
            "string" => Ty::Str,
            "bool" => Ty::Bool,
            "color" => Ty::Color,
            _ => return None,
        })
    }

    /// The Rust type of a property signal's value.
    pub fn rust(&self) -> String {
        match self {
            Ty::Int => "i32".into(),
            Ty::Float => "f32".into(),
            Ty::Str => "String".into(),
            Ty::Bool => "bool".into(),
            Ty::Color => "Color".into(),
            Ty::List(item) => format!("Vec<{}>", item.rust()),
            Ty::Rust => "_".into(),
        }
    }

    /// The value a property without a default starts with.
    pub fn zero(&self) -> &'static str {
        match self {
            Ty::Int => "0",
            Ty::Float => "0.0",
            Ty::Str => "String::new()",
            Ty::Bool => "false",
            Ty::Color => "Color::TRANSPARENT",
            Ty::List(_) | Ty::Rust => "Default::default()",
        }
    }

    /// Whether reading it out of a `&T` is a plain copy.
    pub fn is_copy(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float | Ty::Bool | Ty::Color)
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float)
    }

    /// Whether `\{..}` can format it.
    pub fn is_display(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::Rust)
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Int => f.write_str("int"),
            Ty::Float => f.write_str("float"),
            Ty::Str => f.write_str("string"),
            Ty::Bool => f.write_str("bool"),
            Ty::Color => f.write_str("color"),
            Ty::List(item) => write!(f, "a list of {item}"),
            Ty::Rust => f.write_str("a `rust` value"),
        }
    }
}
