// SPDX-License-Identifier: MIT OR Apache-2.0
//! Grid, Stack, Align, GroupBox and Splitter: each misuse is one error
//! naming the fix.

use lipos_compiler::{compile, Options};

fn one_error(body: &str) -> String {
    let src = format!("component T {{\n    Column {{ {body} }}\n}}");
    let diags = compile(&src, &Options::file("t.lipos")).expect_err("an error");
    assert_eq!(diags.len(), 1, "{diags:#?}");
    diags[0].message.clone()
}

const T: &str = "Text { text: \"a\"; }";

#[test]
fn a_grid_holds_rows_of_cells_with_written_out_spans() {
    assert!(one_error(&format!("Grid {{ {T} }}")).contains("holds `Row { .. }` elements"));
    let spans = "Grid { Row { Text { text: \"a\"; colspan: 0; } } }";
    assert!(one_error(spans).contains("whole number of 1 or more"));
    let outside = "Text { text: \"a\"; colspan: 2; }";
    assert!(one_error(outside).contains("colspan"));
    let row_props = format!("Grid {{ Row {{ gap: 4px; {T} }} }}");
    assert!(one_error(&row_props).contains("only cells inside"));
}

#[test]
fn a_splitter_holds_two_panes() {
    assert!(one_error(&format!("Splitter {{ {T} }}")).contains("holds two children"));
    let three = format!("Splitter {{ {T} {T} {T} }}");
    assert!(one_error(&three).contains("holds two children"));
}

#[test]
fn stacks_aligns_and_groups_compile() {
    let src = format!(
        "component T {{\n    Stack {{ {T} Align {{ horizontal: end; {T} }} }}\n}}\n\
         component U {{\n    GroupBox {{ title: \"G\"; {T} }}\n}}"
    );
    compile(&src, &Options::file("t.lipos")).unwrap_or_else(|d| panic!("{d:#?}"));
}
