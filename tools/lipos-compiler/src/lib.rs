// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Lipos `.lipos` compiler: `.lipos` source → Rust builder code.
//!
//! The language is specified in
//! [`docs/lipos-language.md`](https://github.com/dxsl-org/lipos/blob/main/docs/lipos-language.md).
//! Each component becomes a `pub struct` whose `pub` properties
//! are `Signal` fields, built with `Name::new()` and handed to a parent as a
//! widget (`IntoNode`). The output names only `::lipos::__lipos` items and
//! checks `ABI_V1`, so it compiles against a `lipos` that accepts it or not
//! at all.
//!
//! ```
//! let src = r#"
//!     component Counter {
//!         pub property <int> count: 0;
//!         Column {
//!             Text { text: "Count: \{count}"; }
//!             Button { text: "+1"; clicked => { count += 1; } }
//!         }
//!     }
//! "#;
//! let out = lipos_compiler::compile(src, &lipos_compiler::Options::default()).unwrap();
//! assert!(out.rust.contains("pub struct Counter"));
//! ```

#![deny(missing_docs)]

mod diagnostic;
mod lower;
mod project;
mod syntax;

pub use diagnostic::Diagnostic;
pub use project::{compile_files, Compiled};

/// How to compile.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Options {
    /// The source's file name, shown in diagnostics.
    pub file: Option<String>,
}

impl Options {
    /// Options naming the source file in diagnostics.
    pub fn file(name: impl Into<String>) -> Self {
        Self {
            file: Some(name.into()),
        }
    }
}

/// A compiled `.lipos` source.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Output {
    /// Rust items: one module per component, its struct re-exported.
    pub rust: String,
}

/// Compile `src` to Rust.
///
/// # Errors
/// Every problem found, each at its place in `src`. A syntax error stops at
/// the first one; otherwise all are reported.
pub fn compile(src: &str, options: &Options) -> Result<Output, Vec<Diagnostic>> {
    let named = |mut diags: Vec<Diagnostic>| {
        for d in &mut diags {
            d.file.clone_from(&options.file);
        }
        diags
    };
    let file = syntax::parse(src).map_err(|d| named(vec![d]))?;
    if let Some(import) = file.imports.first() {
        let d = Diagnostic::new(
            src,
            import.path_span.clone(),
            "`import` needs the file this source is in: compile .lipos files with lipos-build \
             (or `compile_files`)",
        );
        return Err(named(vec![d]));
    }
    let rust = lower::generate(src, &file, lower::Imported::default())
        .0
        .map_err(named)?;
    Ok(Output { rust })
}
