// SPDX-License-Identifier: MIT OR Apache-2.0
//! TableView and ComboBox: each misuse is one error naming the fix.

use lipos_compiler::{compile, Options};

fn one_error(body: &str) -> String {
    let src = format!(
        "struct Q {{ a: int }}\nstruct P {{ name: string, tags: Q }}\n\
         component T {{\n    property <[P]> ps;\n    property <[string]> names;\n    {body}\n}}"
    );
    let diags = compile(&src, &Options::file("t.lipos")).expect_err("an error");
    assert_eq!(diags.len(), 1, "{diags:#?}");
    diags[0].message.clone()
}

#[test]
fn table_rows_are_a_list_property_of_structs() {
    let col = "TableColumn { title: \"N\"; field: name; }";
    assert!(one_error(&format!("TableView {{ rows: names; {col} }}")).contains("struct rows"));
    assert!(one_error(&format!("TableView {{ {col} }}")).contains("needs `rows`"));
}

#[test]
fn a_column_shows_one_text_field_of_the_row() {
    let table = |col: &str| format!("TableView {{ rows: ps; {col} }}");
    let missing = table("TableColumn { title: \"N\"; field: nme; }");
    assert!(one_error(&missing).contains("P has no field `nme`"));
    let list = table("TableColumn { title: \"N\"; field: tags; }");
    assert!(one_error(&list).contains("cannot be shown as text"));
    let untitled = table("TableColumn { field: name; }");
    assert!(one_error(&untitled).contains("needs a `title`"));
    let stray = table("Text { text: \"a\"; }");
    assert!(one_error(&stray).contains("holds `TableColumn"));
    assert!(
        one_error("Column { TableColumn { title: \"N\"; field: name; } }")
            .contains("inside a `TableView`")
    );
}

#[test]
fn date_and_time_are_built_in_structs() {
    let src = "struct Date { y: int }\ncomponent T { Text { text: \"a\"; } }";
    let diags = compile(src, &Options::file("t.lipos")).expect_err("an error");
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert!(
        diags[0].message.contains("give the type another name"),
        "{}",
        diags[0].message
    );
    let src = "component T {\n    property <Date> d: Date { year: 2024, mnth: 1, day: 1 };\n    Text { text: \"a\"; }\n}";
    let diags = compile(src, &Options::file("t.lipos")).expect_err("an error");
    assert!(
        diags[0].message.contains("it has year, month, day"),
        "{diags:#?}"
    );
}
