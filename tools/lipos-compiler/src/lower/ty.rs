// SPDX-License-Identifier: MIT OR Apache-2.0
//! `.lipos` value types and how they appear in Rust.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ty {
    Int,
    /// `float` and `length` (pixels): both `f32`.
    Float,
    Str,
    Bool,
    Color,
    /// A color or a gradient (`Paint`).
    Brush,
    List(Box<Ty>),
    /// The value of a `rust { .. }` block: checked by rustc, not here.
    Rust,
    /// What a callback or action returns when it returns nothing.
    Unit,
    /// A struct declared in `.lipos` or `extern`, by name.
    Struct(String),
    /// An enum declared in `.lipos` or `extern`, by name.
    Enum(String),
    /// An `extern type`, by name: carried, never looked into.
    Opaque(String),
    /// `[T]`: a list property, a model of rows (`ModelRc<T>`).
    Model(Box<Ty>),
}

impl Ty {
    /// The type a property declaration names.
    pub fn from_decl(name: &str) -> Option<Ty> {
        Some(match name {
            "int" => Ty::Int,
            "float" | "length" => Ty::Float,
            "duration" => Ty::Int,
            "string" => Ty::Str,
            "bool" => Ty::Bool,
            "color" => Ty::Color,
            "brush" => Ty::Brush,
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
            Ty::Brush => "Paint".into(),
            Ty::List(item) => format!("Vec<{}>", item.rust()),
            Ty::Rust => "_".into(),
            Ty::Unit => "()".into(),
            Ty::Struct(n) | Ty::Enum(n) | Ty::Opaque(n) => n.clone(),
            Ty::Model(row) => format!("ModelRc<{}>", row.rust()),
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
            Ty::Brush
            | Ty::List(_)
            | Ty::Rust
            | Ty::Unit
            | Ty::Struct(_)
            | Ty::Enum(_)
            | Ty::Opaque(_)
            | Ty::Model(_) => "Default::default()",
        }
    }

    /// Whether reading it out of a `&T` is a plain copy.
    pub fn is_copy(&self) -> bool {
        matches!(
            self,
            Ty::Int | Ty::Float | Ty::Bool | Ty::Color | Ty::Enum(_)
        )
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
            Ty::Brush => f.write_str("brush"),
            Ty::List(item) => write!(f, "a list of {item}"),
            Ty::Rust => f.write_str("a `rust` value"),
            Ty::Unit => f.write_str("nothing"),
            Ty::Struct(n) | Ty::Enum(n) | Ty::Opaque(n) => f.write_str(n),
            Ty::Model(row) => write!(f, "[{row}]"),
        }
    }
}
