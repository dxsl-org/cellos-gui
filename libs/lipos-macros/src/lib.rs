// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lps!`: `.lps` components inline in Rust. Re-exported as `lipos::lps` (the
//! default `macros` feature); depend on `lipos`, not on this crate.

#![deny(missing_docs)]

use proc_macro::TokenStream;

/// Components written in `.lps`, compiled where the macro stands.
///
/// Takes one string literal; use a raw string (`r#"…"#`), since `\{..}`
/// interpolation is not a valid escape in an ordinary Rust string. Expands
/// to exactly what `lipos-build` writes for a `.lps` file: per component a
/// `pub struct` with `new()`, `Default` and `IntoNode`, its `pub` properties
/// as `Signal` fields. Names the expansion uses (Rust functions in
/// `paint: draw;`, other components) resolve in the surrounding module.
///
/// ```
/// lipos::lps!(r#"
///     component Counter {
///         pub property <int> count: 0;
///         Column {
///             Text { text: "Count: \{count}"; }
///             Button { text: "+1"; clicked => { count += 1; } }
///         }
///     }
/// "#);
///
/// let counter = Counter::new(); // `counter.count` is the shared signal
/// ```
///
/// Errors in the `.lps` text are reported at the literal, with their line
/// and column inside it.
#[proc_macro]
pub fn lps(input: TokenStream) -> TokenStream {
    let lit = match syn::parse::<syn::LitStr>(input) {
        Ok(lit) => lit,
        Err(e) => {
            let message = "lps! takes one string literal of .lps source, e.g. lps!(r#\"…\"#)";
            return syn::Error::new(e.span(), message).to_compile_error().into();
        }
    };
    let options = lipos_compiler::Options::file("lps!");
    match lipos_compiler::compile(&lit.value(), &options) {
        Ok(out) => out.rust.parse().unwrap_or_else(|e| {
            let message = format!("lps!: the generated Rust does not parse: {e}");
            syn::Error::new(lit.span(), message)
                .to_compile_error()
                .into()
        }),
        Err(diags) => {
            let mut errors = diags
                .iter()
                .map(|d| syn::Error::new(lit.span(), d.to_string()));
            let mut first = errors.next().expect("compile reports at least one error");
            first.extend(errors);
            first.to_compile_error().into()
        }
    }
}
