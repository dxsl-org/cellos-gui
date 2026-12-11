// SPDX-License-Identifier: MIT OR Apache-2.0
//! Durations, animations and states: each misuse is one error at the
//! offending text.

use lipos_compiler::{compile, Options};

fn error(body: &str) -> (String, String) {
    let src = format!("component T {{\n    property <float> x;\n    Column {{ {body} }}\n}}");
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

fn assert_error(body: &str, message: &str, at: &str) {
    let (got, text) = error(body);
    assert!(got.contains(message), "`{body}`: `{got}` lacks `{message}`");
    assert_eq!(text, at, "`{body}`: wrong span for `{got}`");
}

#[test]
fn animations_need_an_animatable_bound_property() {
    let text = |rest: &str| format!("Text {{ text: \"a\"; {rest} }}");
    assert_error(
        &text("animate text { duration: 1s; }"),
        "cannot be animated",
        "text",
    );
    assert_error(
        &text("animate opacity { duration: 1s; }"),
        "needs a binding of `opacity`",
        "opacity",
    );
    assert_error(
        &text("opacity: x; animate opacity { easing: bouncy; }"),
        "easing is one of",
        "bouncy",
    );
    assert_error(
        &text("opacity: x; animate opacity { duration: 1.5ms; }"),
        "whole number of milliseconds",
        "1.5ms",
    );
}

#[test]
fn a_state_sets_properties_that_have_their_own_binding() {
    assert_error(
        "Text { text: \"a\"; states { on when x > 1.0 { opacity: 0.5; } } }",
        "give `opacity` its own value",
        "opacity",
    );
    assert_error(
        "Text { text: \"a\"; opacity: 1.0; states { s when x > 1.0 { opacity: 0.5; } s when x > 2.0 { opacity: 0.2; } } }",
        "declared twice",
        "s",
    );
}

#[test]
fn handler_ifs_take_bools_and_keep_return_last() {
    assert_error(
        "Button { clicked => { if x { x = 1.0; } } }",
        "expected bool",
        "x",
    );
    assert_error(
        "KeyArea { key_pressed(e) => { if x > 1.0 { return true; } } Text { text: \"a\"; } }",
        "outside any `if`",
        "true",
    );
    assert_error(
        "Text { text: \"\\{round(\"a\")}\"; }",
        "expected float",
        "\"a\"",
    );
}

#[test]
fn a_fixed_widget_property_says_why_it_cannot_animate() {
    assert_error(
        "ProgressBar { value: 0.5; color: #ff0000; animate color { duration: 10ms; } }",
        "is set once on this widget",
        "color",
    );
}

#[test]
fn if_branches_in_a_flex_box_carry_their_flex_properties() {
    let src = "component T {\n    property <bool> a;\n    FlexColumn {\n        if a { Text { text: \"x\"; grow: 1; } } else { Space { width: 1px; height: 1px; grow: 1; } }\n    }\n}";
    let out = compile(src, &Options::file("t.lipos"))
        .expect("compiles")
        .rust;
    assert!(out.contains("FlexItem::grow("), "{out}");
    assert!(out.contains("ui::When::new("), "{out}");
    let src = "component T {\n    property <bool> a;\n    FlexColumn {\n        if a { Text { text: \"x\"; grow: 1; } } else { Text { text: \"y\"; } }\n    }\n}";
    let diags = compile(src, &Options::file("t.lipos")).expect_err("branches disagree");
    assert!(
        diags[0].message.contains("different flex child properties"),
        "{diags:?}"
    );
}
