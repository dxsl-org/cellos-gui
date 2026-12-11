// SPDX-License-Identifier: MIT OR Apache-2.0
//! Invalid `.lipos` is an error at the offending text, never wrong output.

use lipos_compiler::{compile, Diagnostic, Options};

fn errors(src: &str) -> Vec<Diagnostic> {
    match compile(src, &Options::file("t.lipos")) {
        Ok(out) => panic!("expected errors, got:\n{}", out.rust),
        Err(diags) => diags,
    }
}

/// The single error for `body` inside a component's column, and the source
/// text it points at.
fn error_in(body: &str) -> (String, String) {
    let src = format!(
        "component T {{\n    property <int> n: 0;\n    property <string> s: \"\";\n    \
         Column {{ {body} }}\n}}"
    );
    let diags = errors(&src);
    assert_eq!(diags.len(), 1, "expected one error, got {diags:#?}");
    let d = &diags[0];
    (d.message.clone(), src[d.span.clone()].to_string())
}

fn assert_error(body: &str, message: &str, at: &str) {
    let (got, text) = error_in(body);
    assert!(
        got.contains(message),
        "`{body}`: message `{got}` lacks `{message}`"
    );
    assert_eq!(text, at, "`{body}`: error points at `{text}`");
}

#[test]
fn unsupported_values_are_errors_at_the_value() {
    assert_error(
        "Column { gap: 50%; }",
        "percentages are not supported",
        "50%",
    );
    assert_error("Column { gap: 8em; }", "unit `em` is not supported", "8em");
    assert_error("Text { color: #ff00f; }", "a colour is", "#ff00f");
    assert_error(
        "FlexRow { justify: centre; }",
        "expected one of: start, end, center",
        "centre",
    );
    assert_error(
        "FlexRow { wrap: yes; }",
        "expected one of: no_wrap, wrap",
        "yes",
    );
    assert_error("Text { text: \"a\" + 1; }", "join text with", "\"a\" + 1");
    assert_error("Column { padding: n; }", "`n` cannot be read here", "n");
    assert_error("Text { text: \"\\q\"; }", "unknown escape `\\q`", "\\q");
}

#[test]
fn malformed_expressions_are_syntax_errors() {
    assert_error(
        "Text { text: n > 0 ? \"a\" \"c\"; }",
        "expected `:`",
        "\"c\"",
    );
    assert_error("Text { text: ) ; }", "expected an expression", ")");
    assert_error("Text { text: 1 < n < 3; }", "comparisons do not chain", "<");
    assert_error("Text { text: \"\\{}\"; }", "holds no expression", "\\{}");
}

#[test]
fn reserved_and_removed_syntax_is_rejected_by_name() {
    let one = |src: &str| errors(src).remove(0).message;
    assert!(one("export component T { Text { } }").contains("drop `export`"));
    assert!(one("component T { states x { } }").contains("`states` is a reserved word"));
    assert!(one("component T { animate x { } }").contains("`animate` is a reserved word"));
    assert!(one("component T { in-out property <int> n; }")
        .contains("`in-out` is not a property visibility"));
    assert!(one("component T { Text { text #= \"a\"; } }").contains("`#=` was removed"));
    assert!(one("component T { Text { @ } }").contains("found `@`"));
}

#[test]
fn widgets_properties_and_handlers_are_checked_against_the_table() {
    assert_error("VBox { }", "did you mean `Column`?", "VBox");
    assert_error("Column { spacing: 4px; }", "did you mean `gap`?", "spacing");
    assert_error("Dialog { }", "build it in Rust", "Dialog");
    assert_error("Text { grow: 1; }", "inside FlexRow and FlexColumn", "grow");
    assert_error("Button { pressed => { } }", "it has clicked", "pressed");
    assert_error(
        "Slider { changed(a, b) => { } }",
        "takes 1 parameter",
        "changed",
    );
    assert_error(
        "Text { text: \"a\"; text: \"b\"; }",
        "`text` is set twice",
        "text",
    );
    assert_error("Text { text @= s; }", "does not write it back", "text");
    assert_error("Slider { value @= s; }", "`s` is string", "s");
    assert_error("Drawing { }", "Drawing needs `paint`", "Drawing");
    assert_error("Card { }", "Card needs a child", "Card");
    assert_error("Button { clicked => { s += 1; } }", "take numbers", "s");
    assert_error(
        "Button { clicked => { x = 1; } }",
        "only properties, members of named elements, list rows and their fields can be assigned",
        "x",
    );
}

#[test]
fn names_that_would_break_the_generated_rust_are_errors() {
    let msgs = |src: &str| -> Vec<String> { errors(src).into_iter().map(|d| d.message).collect() };
    assert!(msgs("component T { property <int> type; Text {} }")[0].contains("Rust keyword"));
    assert!(msgs("component Signal { Text {} }")[0].contains("name the generated code uses"));
    assert!(msgs("component T { Text {} } component T { Text {} }")[0].contains("declared twice"));
    assert!(
        msgs("component T { property <int> n; property <int> n; Text {} }")[0]
            .contains("declared twice")
    );
    assert!(
        msgs("component T { property <int> n; Column { for n in [1] { Text {} } } }")[0]
            .contains("already a name here")
    );
    assert!(msgs("component T { T { } }")[0].contains("cannot contain itself"));
}

#[test]
fn every_problem_is_reported_with_file_line_and_snippet() {
    let diags = errors("component T {\n    VBox { }\n    Text { colour: #fff; }\n}\n");
    assert_eq!(diags.len(), 2);
    assert_eq!((diags[1].line, diags[1].column), (3, 12));
    assert_eq!(
        diags[0].to_string(),
        "t.lipos:2:5: unknown widget `VBox`; did you mean `Column`?\n  |\n2 |     VBox { }\n  |     ^^^^"
    );
    let non_ascii = errors("component T { Text { text: 1 × 2; } }").remove(0);
    assert!(non_ascii.message.contains("unexpected character `×`"));
}
