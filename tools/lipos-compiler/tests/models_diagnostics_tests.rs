// SPDX-License-Identifier: MIT OR Apache-2.0
//! List properties (models), `for` over them and list edits: each misuse is
//! one error at the offending text.

use lipos_compiler::{compile, Options};

/// A component with `property <[int]> xs`, `members` and `body`; its single
/// error: the message and the text it points at.
fn error(members: &str, body: &str) -> (String, String) {
    raw_error(&format!(
        "struct Task {{ title: string }}\ncomponent T {{\n    property <[int]> xs;\n    \
         property <int> n;\n    {members}\n    Column {{ {body} }}\n}}"
    ))
}

/// The single error in `src`: the message and the text it points at.
fn raw_error(src: &str) -> (String, String) {
    let diags = match compile(src, &Options::file("t.lipos")) {
        Ok(out) => panic!("expected an error, got:\n{}", out.rust),
        Err(diags) => diags,
    };
    assert_eq!(
        diags.len(),
        1,
        "expected one error in `{src}`, got {diags:#?}"
    );
    let d = &diags[0];
    (d.message.clone(), src[d.span.clone()].to_string())
}

fn assert_error(members: &str, body: &str, message: &str, at: &str) {
    let (got, text) = error(members, body);
    assert!(
        got.contains(message),
        "`{members} {body}`: `{got}` lacks `{message}`"
    );
    assert_eq!(text, at, "`{members} {body}`: wrong span for `{got}`");
}

#[test]
fn list_types_hold_one_row_type() {
    assert_error("property <[[int]]> m;", "", "list of lists", "[[int]]");
    let (got, at) = raw_error("struct Box2 { rows: [int] }\ncomponent T { Text { text: \"a\"; } }");
    assert!(got.contains("struct field cannot be a list"), "{got}");
    assert_eq!(at, "[int]");
}

#[test]
fn for_goes_over_a_list() {
    assert_error(
        "",
        "for x in n { Text { text: \"a\"; } }",
        "goes over a list",
        "n",
    );
}

#[test]
fn edits_are_statements_with_rows_of_the_list_type() {
    let click = |stmt: &str| format!("Button {{ clicked => {{ {stmt} }} }}");
    assert_error(
        "",
        &click("xs.push(\"a\");"),
        "expected int, found string",
        "\"a\"",
    );
    assert_error(
        "",
        &click("xs.sort();"),
        "push, insert, remove and clear",
        "sort",
    );
    assert_error("", &click("xs.length = 2;"), "read only", "xs.length");
    assert_error("", &click("n[0] = 1;"), "not a list property", "n");
    assert_error(
        "",
        "Text { text: \"\\{xs.clear()}\"; }",
        "edits a list",
        "xs.clear()",
    );
}

#[test]
fn rows_are_read_by_index_only_in_handlers() {
    assert_error("", "Text { text: \"\\{xs[0]}\"; }", "in handlers", "xs[0]");
}

#[test]
fn a_list_view_body_is_one_for_over_a_list() {
    assert_error(
        "",
        "ListView { items: [\"a\"]; for x in xs { Text { text: \"\\{x}\"; } } }",
        "does not go with rows from a `for`",
        "items",
    );
    assert_error(
        "",
        "ListView { Text { text: \"a\"; } }",
        "one `for` over a list property",
        "Text { text: \"a\"; }",
    );
}
