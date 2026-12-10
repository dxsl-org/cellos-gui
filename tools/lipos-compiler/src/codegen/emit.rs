//! Layout of the emitted Rust: indentation, lists, method chains, literals.
//!
//! The emitter lays code out the way rustfmt would for the shapes it produces
//! (macro lists, builder chains, closure blocks), so generated and ejected code
//! reads like hand-written builder code and snapshots stay stable.

use std::prelude::v1::*;

/// Stand-in for rustfmt's `max_width` minus the indentation of a widget.
const WIDTH: usize = 80;
/// rustfmt's `chain_width` and `array_width` defaults.
const SHORT: usize = 60;

/// Indent every non-empty line of `s` by one level.
pub(super) fn indent(s: &str) -> String {
    s.lines()
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("    {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `open` items, one per line with trailing commas, `close`; `open close`
/// when empty.
pub(super) fn list(open: &str, items: &[String], close: &str) -> String {
    if items.is_empty() {
        return format!("{open}{close}");
    }
    let mut out = format!("{open}\n");
    for item in items {
        out.push_str(&indent(item));
        out.push_str(",\n");
    }
    out.push_str(close);
    out
}

/// A stack macro (`ui::column![`) of widgets: on one line when short, as
/// rustfmt lays out bracketed macro calls.
pub(super) fn stack(open: &str, items: &[String]) -> String {
    let flat = items.join(", ");
    if flat.len() <= SHORT && !flat.contains('\n') {
        return format!("{open}{flat}]");
    }
    list(open, items, "]")
}

/// `base` followed by builder calls (each starting with `.`).
pub(super) fn chain(base: String, calls: &[String]) -> String {
    if calls.is_empty() {
        return base;
    }
    let multiline_base = base.contains('\n');
    let multiline_call = calls.iter().any(|c| c.contains('\n'));
    let flat_len = base.len() + calls.iter().map(String::len).sum::<usize>();
    let limit = if calls.len() == 1 { WIDTH } else { SHORT };
    let fits = flat_len <= limit && !multiline_call;
    // One call taking a block (`.on_click({ .. })`) hugs its receiver.
    let block_arg = calls.len() == 1 && multiline_call;
    if !multiline_base && (fits || block_arg) {
        return format!("{base}{}", calls.concat());
    }
    let mut out = base;
    for call in calls {
        out.push('\n');
        // After a multi-line base the chain continues at its column, as
        // rustfmt does after a closing bracket; otherwise it hangs indented.
        out.push_str(&if multiline_base {
            call.clone()
        } else {
            indent(call)
        });
    }
    out
}

/// A call `name(args..)`, breaking the arguments onto lines when long.
pub(super) fn call(name: &str, args: &[String]) -> String {
    let flat = format!("{name}({})", args.join(", "));
    if flat.len() <= WIDTH && !flat.contains('\n') {
        return flat;
    }
    if let [only] = args {
        if only.contains('\n') {
            return format!("{name}({only})");
        }
    }
    list(&format!("{name}("), args, ")")
}

/// `expr`, failing the Rust build with `errors` first when there are any.
pub(super) fn guarded(errors: &[String], expr: String) -> String {
    if errors.is_empty() {
        return expr;
    }
    let mut body: Vec<String> = errors.iter().map(|e| error_stmt(e)).collect();
    body.push(expr);
    format!("{{\n{}\n}}", indent(&body.join("\n")))
}

/// A statement that fails the Rust build with `error`.
pub(super) fn error_stmt(error: &str) -> String {
    format!(
        "compile_error!({});",
        rust_str(&format!("lipos-compiler: {error}"))
    )
}

/// A widget that only reports `error` when the Rust is compiled.
pub(super) fn error_widget(error: String) -> String {
    guarded(&[error], "ui::column![]".to_string())
}

/// A Rust string literal for `s`; every character is escaped as needed, so
/// `.lps` text can never close the literal or inject code.
pub(super) fn rust_str(s: &str) -> String {
    format!("{s:?}")
}

/// An `f32` literal (`16.0`, `0.5`); the builder parameter fixes its type.
pub(super) fn f32_lit(v: f32) -> String {
    format!("{v:?}")
}

/// Replace `self.ident` / `self . ident` with `*ident.get()`: properties are
/// local signals inside `new()`, so a raw expression reads their current value.
///
/// Does not look inside string literals.
pub(super) fn desugar_prop_refs(s: &str) -> String {
    let mut result = String::new();
    let mut remaining = s;
    loop {
        let found = ["self . ", "self."]
            .iter()
            .filter_map(|p| remaining.find(p).map(|i| (i, *p)))
            .min_by_key(|(i, _)| *i);
        let Some((at, prefix)) = found else {
            break;
        };
        result.push_str(&remaining[..at]);
        let after = remaining[at + prefix.len()..].trim_start_matches(' ');
        let ident_len = after
            .char_indices()
            .take_while(|(_, c)| c.is_alphanumeric() || *c == '_')
            .last()
            .map_or(0, |(i, c)| i + c.len_utf8());
        if ident_len == 0 {
            result.push_str(prefix);
            remaining = after;
            continue;
        }
        result.push('*');
        result.push_str(&after[..ident_len]);
        result.push_str(".get()");
        remaining = &after[ident_len..];
    }
    result.push_str(remaining);
    result
}
