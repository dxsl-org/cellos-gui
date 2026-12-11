// SPDX-License-Identifier: MIT OR Apache-2.0
//! `TabWidget` and `Tab`: each misuse is one error naming the fix.

use lipos_compiler::{compile, Options};

fn one_error(body: &str) -> String {
    let src = format!("component T {{\n    Column {{ {body} }}\n}}");
    let diags = compile(&src, &Options::file("t.lipos")).expect_err("an error");
    assert_eq!(diags.len(), 1, "{diags:#?}");
    diags[0].message.clone()
}

#[test]
fn tabs_go_in_a_tab_widget_and_hold_a_title_and_a_page() {
    let tab = "Tab { title: \"A\"; Text { text: \"a\"; } }";
    assert!(one_error(tab).contains("goes directly inside a `TabWidget`"));
    assert!(one_error("TabWidget { Text { text: \"a\"; } }").contains("holds `Tab"));
    assert!(one_error("TabWidget { Tab { Text { text: \"a\"; } } }").contains("Tab needs `title`"));
    assert!(one_error("TabWidget { Tab { title: \"A\"; } }").contains("Tab needs a child"));
    assert!(
        one_error("TabWidget { Tab { title: \"A\"; icon: 1; Text { text: \"a\"; } } }")
            .contains("`Tab` has no property `icon`")
    );
    let ok = format!("component T {{\n    TabWidget {{ {tab} {tab} }}\n}}");
    compile(&ok, &Options::file("t.lipos")).expect("two tabs compile");
}
