// SPDX-License-Identifier: MIT OR Apache-2.0
//! Brushes and box properties: each misuse is one error at the offending text.

use lipos_compiler::{compile, Options};

/// The single error of a component with `members` and `body`: message and text.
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
fn box_properties_take_their_types() {
    assert_error(
        "",
        "Text { text: \"a\"; background: 3; }",
        "expected brush, found int",
        "3",
    );
    assert_error(
        "",
        "Text { text: \"a\"; opacity: \"half\"; }",
        "expected float",
        "\"half\"",
    );
    assert_error("", "Text { text: \"a\"; clip: 1; }", "expected bool", "1");
    assert_error(
        "",
        "Text { text: \"a\"; outline: 1; }",
        "Text has no property `outline`",
        "outline",
    );
}

#[test]
fn a_gradient_takes_an_angle_and_two_colors_or_more() {
    let body = |g: &str| format!("Text {{ text: \"a\"; background: {g}; }}");
    assert_error(
        "",
        &body("linear_gradient(90, #ff0000)"),
        "at least two colors",
        "linear_gradient(90, #ff0000)",
    );
    assert_error(
        "",
        &body("linear_gradient(90, #ff0000, 2)"),
        "expected color, found int",
        "2",
    );
    assert_error(
        "",
        &body("linear_gradient(\"up\", #ff0000, #00ff00)"),
        "expected float",
        "\"up\"",
    );
}

#[test]
fn a_brush_property_takes_colors_and_gradients_but_a_color_property_no_gradient() {
    assert_error(
        "property <color> c: linear_gradient(0, #000000, #ffffff);",
        "",
        "expected color, found brush",
        "linear_gradient(0, #000000, #ffffff)",
    );
}
