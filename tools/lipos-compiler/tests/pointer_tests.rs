// SPDX-License-Identifier: MIT OR Apache-2.0
//! `PopupWindow` and `TouchArea`'s pointer members: each misuse is one error
//! naming the fix.

use lipos_compiler::{compile, Options};

fn one_error(body: &str) -> String {
    let src = format!("component T {{\n    property <bool> on;\n    Column {{ {body} }}\n}}");
    let diags = compile(&src, &Options::file("t.lipos")).expect_err("an error");
    assert_eq!(diags.len(), 1, "{diags:#?}");
    diags[0].message.clone()
}

fn compiles(body: &str) {
    let src = format!("component T {{\n    property <bool> on;\n    Column {{ {body} }}\n}}");
    compile(&src, &Options::file("t.lipos")).unwrap_or_else(|d| panic!("{d:#?}"));
}

const CONTENT: &str = "Text { text: \"a\"; }";

#[test]
fn a_popup_is_named_holds_content_and_sits_inside_an_element() {
    let stray = format!("component T {{\n    PopupWindow as p {{ {CONTENT} }}\n}}");
    let diags = compile(&stray, &Options::file("t.lipos")).expect_err("an error");
    assert!(
        diags[0]
            .message
            .contains("goes inside the element it opens next to"),
        "{diags:#?}"
    );
    let unnamed = format!("Button {{ text: \"x\"; PopupWindow {{ {CONTENT} }} }}");
    assert!(one_error(&unnamed).contains("PopupWindow as menu"));
    assert!(one_error("Button { text: \"x\"; PopupWindow as p { } }").contains("needs a child"));
    let prop = format!("Button {{ text: \"x\"; PopupWindow as p {{ x: 4px; {CONTENT} }} }}");
    assert!(one_error(&prop).contains("takes no properties"));
}

#[test]
fn a_popup_opens_and_closes_through_its_name_only() {
    compiles(
        "Button { text: \"x\"; clicked => { p.show(); p.show_at(4, 2.5); } \
         PopupWindow as p { Button { text: \"c\"; clicked => { p.close(); } } } }",
    );
    let wrong = format!(
        "Button {{ text: \"x\"; clicked => {{ p.open(); }} PopupWindow as p {{ {CONTENT} }} }}"
    );
    assert!(one_error(&wrong).contains("call `p.show()`"));
    let args = format!(
        "Button {{ text: \"x\"; clicked => {{ p.show_at(1); }} PopupWindow as p {{ {CONTENT} }} }}"
    );
    one_error(&args);
}

#[test]
fn popup_content_names_stay_inside_the_popup() {
    one_error(
        "Button { text: \"x\"; clicked => { f.focus(); } \
         PopupWindow as p { TextEdit as f { text: \"\"; } } }",
    );
}

#[test]
fn has_hover_is_set_by_the_touch_area() {
    compiles(&format!("TouchArea {{ has_hover @= on; {CONTENT} }}"));
    compiles(&format!(
        "TouchArea as t {{ {CONTENT} }} Text {{ text: t.has_hover ? \"over\" : \"out\"; }}"
    ));
    assert!(
        one_error(&format!("TouchArea {{ has_hover: true; {CONTENT} }}"))
            .contains("the widget sets `has_hover`")
    );
    assert!(
        one_error(&format!("TouchArea {{ mouse_cursor: hand; {CONTENT} }}")).contains("pointer")
    );
}
