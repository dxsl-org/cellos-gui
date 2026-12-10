use proc_macro::{TokenStream, TokenTree};

/// Inline `.lps` DSL component declaration.
///
/// Accepts a raw string literal containing Lipos v2 `.lps` syntax and expands
/// it to builder code (`pub struct`, `new()`, `impl IntoNode`) — identical
/// output to what `lipos-build` generates via `build.rs` + `include!()`.
///
/// # Requirements
/// The calling crate must have `extern crate alloc` in scope and depend on
/// `lipos`; the generated code uses `alloc::` paths and `lipos::build`.
///
/// # Example
/// ```ignore
/// use lipos::lps;
///
/// lps!(r#"
/// component Counter {
///     in-out property <int> count: 0;
///     VerticalLayout {
///         Text { text: "Count: \{count}"; color: #ffffff; }
///         Button { text: "Increment"; clicked => { count += 1; } }
///     }
/// }
/// "#);
///
/// let counter = Counter::new(); // `counter.count` is the shared signal
/// let root = counter.into_node();
/// ```
///
/// # String interpolation
/// Use raw strings (`r#"..."#`) for components containing `\{var}` interpolation.
/// `\{` is not a valid Rust escape sequence inside regular string literals.
#[proc_macro]
pub fn lps(input: TokenStream) -> TokenStream {
    let src = extract_string_literal(input);
    let vi_file =
        lipos_compiler::compile_str(&src).unwrap_or_else(|e| panic!("lps!: parse error: {e}"));
    let rust_src = lipos_compiler::codegen::CodeGen::new().generate(&vi_file);
    rust_src
        .parse()
        .unwrap_or_else(|e| panic!("lps!: codegen produced invalid Rust: {e}"))
}

fn extract_string_literal(input: TokenStream) -> String {
    let mut iter = input.into_iter();
    let first = iter
        .next()
        .unwrap_or_else(|| panic!("lps! expects a string literal argument"));
    if iter.next().is_some() {
        panic!("lps! expects exactly one string literal argument");
    }
    let lit_text = match first {
        TokenTree::Literal(lit) => lit.to_string(),
        _ => panic!("lps! expects a string literal (use r#\"...\"# for .lps content)"),
    };
    parse_literal_text(&lit_text)
}

fn parse_literal_text(s: &str) -> String {
    let s = s.trim();
    // Raw strings: r"..." r#"..."# r##"..."## etc.
    if let Some(after_r) = s.strip_prefix('r') {
        let hash_count = after_r.chars().take_while(|c| *c == '#').count();
        let hashes = "#".repeat(hash_count);
        let open = format!("r{}\"", hashes);
        let close = format!("\"{}", hashes);
        if s.starts_with(open.as_str()) && s.ends_with(close.as_str()) {
            let inner_start = open.len();
            let inner_end = s.len() - close.len();
            return s[inner_start..inner_end].to_owned();
        }
    }
    // Regular string literal "..." — basic unescape (no \{ support).
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        let inner = &s[1..s.len() - 1];
        return inner
            .replace("\\n", "\n")
            .replace("\\t", "\t")
            .replace("\\r", "\r")
            .replace("\\\\", "\\")
            .replace("\\\"", "\"");
    }
    panic!("lps! expects a string literal (use r#\"...\"# for .lps content)");
}
