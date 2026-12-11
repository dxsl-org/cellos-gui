// SPDX-License-Identifier: MIT OR Apache-2.0
//! Menus and tooltips: each misuse is one error naming the fix.

use lipos_compiler::{compile, Options};

fn one_error(body: &str) -> String {
    let src = format!("component T {{\n    Column {{ {body} }}\n}}");
    let diags = compile(&src, &Options::file("t.lipos")).expect_err("an error");
    assert_eq!(diags.len(), 1, "{diags:#?}");
    diags[0].message.clone()
}

const ITEM: &str = "MenuItem { title: \"a\"; }";
const CHILD: &str = "Text { text: \"t\"; }";

#[test]
fn menu_parts_go_inside_menus() {
    assert!(one_error(ITEM).contains("`MenuItem` goes inside a `Menu`"));
    assert!(one_error("MenuSeparator { }").contains("`MenuSeparator` goes inside a `Menu`"));
    assert!(one_error(&format!("Menu {{ {ITEM} }}")).contains("goes inside a `ContextMenuArea`"));
    let wrong = format!("ContextMenuArea {{ Menu {{ {CHILD} }} {CHILD} }}");
    assert!(one_error(&wrong).contains("not `Text`"));
}

#[test]
fn an_area_has_one_menu_and_a_child_and_bar_menus_have_titles() {
    assert!(one_error(&format!("ContextMenuArea {{ {CHILD} }}")).contains("one `Menu`"));
    assert!(
        one_error(&format!("ContextMenuArea {{ Menu {{ {ITEM} }} }}")).contains("needs a child")
    );
    assert!(one_error(&format!("MenuBar {{ Menu {{ {ITEM} }} }}")).contains("needs `title`"));
    let sub = format!("ContextMenuArea {{ Menu {{ Menu {{ {ITEM} }} }} {CHILD} }}");
    assert!(one_error(&sub).contains("a submenu needs `title`"));
}

#[test]
fn items_take_their_own_properties_only() {
    let bad = format!(
        "ContextMenuArea {{ Menu {{ MenuItem {{ title: \"a\"; background: #fff; }} }} {CHILD} }}"
    );
    assert!(one_error(&bad).contains("`MenuItem` has no property `background`"));
    let sep = format!("ContextMenuArea {{ Menu {{ MenuSeparator {{ {CHILD} }} }} {CHILD} }}");
    assert!(one_error(&sep).contains("takes nothing"));
}

#[test]
fn every_element_takes_a_tooltip() {
    let src = "component T {\n    property <string> hint: \"h\";\n    Column { Text { text: \"a\"; tooltip: hint; } \
               Button { text: \"b\"; tooltip: \"\\{hint}!\"; } }\n}";
    compile(src, &Options::file("t.lipos")).unwrap_or_else(|d| panic!("{d:#?}"));
}
