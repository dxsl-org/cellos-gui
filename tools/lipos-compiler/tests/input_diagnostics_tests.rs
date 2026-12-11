// SPDX-License-Identifier: MIT OR Apache-2.0
//! Keys and focus: each misuse is one error at the offending text.

use lipos_compiler::{compile, Options};

fn error(members: &str, body: &str) -> (String, String) {
    let src = format!("component T {{\n    {members}\n    Column {{ {body} }}\n}}");
    let diags = match compile(&src, &Options::file("t.lipos")) {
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
fn a_key_handler_returns_a_bool_and_reads_key_fields() {
    let area = |h: &str| format!("KeyArea {{ {h} Text {{ text: \"k\"; }} }}");
    assert_error(
        "",
        &area("key_pressed(e) => { return \"yes\"; }"),
        "expected bool, found string",
        "\"yes\"",
    );
    assert_error(
        "",
        &area("key_pressed(e) => { return e.code == \"a\"; }"),
        "has no field `code`",
        "code",
    );
    assert_error("", "KeyArea { }", "KeyArea needs a child", "KeyArea");
}

#[test]
fn only_elements_that_take_the_focus_can_be_focused() {
    assert_error(
        "",
        "Text as t { text: \"a\"; } Button { clicked => { t.focus(); } }",
        "`t`",
        "t",
    );
    assert_error(
        "",
        "TextEdit { max_length: \"ten\"; }",
        "expected int",
        "\"ten\"",
    );
}
