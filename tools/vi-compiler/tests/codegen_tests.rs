//! `.vi` → builder code: per-widget parity, bindings, diagnostics, snapshots.

use std::path::Path;
use vi_compiler::compile;

fn gen(src: &str) -> String {
    let rust = compile(src).expect("source should parse");
    syn::parse_str::<syn::File>(&rust)
        .unwrap_or_else(|e| panic!("generated invalid Rust: {e}\n--- generated ---\n{rust}"));
    rust
}

/// `src` placed inside a one-property component's root column.
fn gen_in(body: &str) -> String {
    gen(&format!(
        "component T {{\n    in-out property <float> level: 0.5;\n    \
         in-out property <bool> on: false;\n    in-out property <string> name: \"\";\n    \
         VBox {{ {body} }}\n}}"
    ))
}

fn assert_has(rust: &str, needle: &str) {
    assert!(rust.contains(needle), "missing `{needle}` in:\n{rust}");
}

// ─── Parity: each DSL element is exactly one builder call ────────────────────

#[test]
fn every_element_maps_to_its_builder_call() {
    let table = [
        ("Text { text: \"hi\"; }", "ui::text(\"hi\")"),
        ("Label { text: \"hi\"; }", "ui::text(\"hi\")"),
        ("Button { text: \"Go\"; }", "ui::button(\"Go\")"),
        ("ProgressBar { value: self.level; }", "ui::progress(&level)"),
        ("Slider { value: self.level; }", "ui::slider(&level)"),
        ("CheckBox { checked: self.on; }", "ui::checkbox(&on)"),
        ("TextEdit { text: self.name; }", "ui::text_edit(&name)"),
        (
            "ListView { }",
            "ui::list(alloc::vec::Vec::<alloc::string::String>::new())",
        ),
        (
            "Card { Text { text: \"c\"; } }",
            "ui::card(ui::text(\"c\"))",
        ),
        (
            "ScrollArea { Text { text: \"s\"; } }",
            "ui::scroll(ui::text(\"s\"))",
        ),
        ("TouchArea { Divider { } }", "ui::touch(ui::divider())"),
        ("Space { width: 4px; height: 2px; }", "ui::space(4.0, 2.0)"),
        ("Image { }", "ui::image(Signal::new(None), 0, 0)"),
        ("HFlex { }", "ui::flex_row()"),
        ("VFlex { }", "ui::flex_column()"),
        ("HBox { }", "ui::row![]"),
        ("VBox { padding: 3px; }", "ui::column![].padding(3.0)"),
        ("Canvas { paint: draw; }", "ui::canvas(super::draw)"),
        (
            "RichText { spans: intro; }",
            "ui::rich_text(super::intro())",
        ),
        (
            "RichText { }",
            "ui::rich_text(alloc::vec::Vec::<TextSpan>::new())",
        ),
        (
            "Markdown { text: self.name; font_scale: 1.25; }",
            "ui::markdown(&name).font_scale(1.25)",
        ),
    ];
    for (dsl, call) in table {
        assert_has(&gen_in(dsl), call);
    }
}

#[test]
fn modifiers_are_builder_methods() {
    let rust = gen_in(
        "ListView { item_height: 20.5; } ProgressBar { value: 0.25; color: #00ff00; } \
         HFlex { gap: 4px; wrap: wrap_reverse; align_items: center; justify: space-evenly; } \
         Canvas { paint: draw; width: 64px; height: 32px; redraw: self.level; }",
    );
    assert_has(
        &rust,
        "ui::list(alloc::vec::Vec::<alloc::string::String>::new()).item_height(20.5)",
    );
    assert_has(&rust, "ui::progress(0.25).color(Color::rgb(0, 255, 0))");
    assert_has(&rust, ".gap(4.0)");
    assert_has(
        &rust,
        ".wrap_mode(viui::node_widgets::flex_box::FlexWrap::WrapReverse)",
    );
    assert_has(
        &rust,
        ".align_items(viui::node_widgets::flex_box::AlignItems::Center)",
    );
    assert_has(
        &rust,
        ".justify(viui::node_widgets::flex_box::Justify::SpaceEvenly)",
    );
    for call in [
        "ui::canvas(super::draw)\n",
        ".width(64.0)",
        ".height(32.0)",
        ".redraw_on(&level)",
    ] {
        assert_has(&rust, call);
    }
}

// ─── Components ──────────────────────────────────────────────────────────────

#[test]
fn public_properties_are_fields_and_private_ones_stay_local() {
    let rust = gen(
        "component C {\n    in property <int> a: 1;\n    out property <bool> b: true;\n    \
         private property <string> c: \"x\";\n    VBox { }\n}",
    );
    assert_has(&rust, "pub a: Signal<i32>,");
    assert_has(&rust, "pub b: Signal<bool>,");
    assert!(
        !rust.contains("pub c:"),
        "private property became a field:\n{rust}"
    );
    assert_has(&rust, "let c = Signal::new(String::from(\"x\"));");
    assert_has(&rust, "pub fn new() -> Self");
    assert_has(&rust, "impl IntoNode for C");
    assert_has(&rust, "impl Default for C");
}

#[test]
fn property_defaults_have_their_declared_types() {
    let rust = gen(
        "component C {\n    in property <bool> f: true;\n    in property <int> n: 3;\n    \
         in property <float> r: 1;\n    in property <color> k: #102030;\n    VBox { }\n}",
    );
    assert_has(&rust, "let f = Signal::new(true);");
    assert_has(&rust, "let n = Signal::new(3i32);");
    assert_has(&rust, "let r = Signal::new(1.0f32);");
    assert_has(&rust, "let k = Signal::new(Color::rgb(16, 32, 48));");
}

// ─── Text ────────────────────────────────────────────────────────────────────

#[test]
fn interpolated_text_maps_its_property() {
    let rust = gen_in("Text { text: \"Level: \\{level} {x}\"; }");
    assert_has(
        &rust,
        "ui::text(level.map(|level| alloc::format!(\"Level: {level} {{x}}\")))",
    );
}

#[test]
fn a_string_property_is_shared_not_copied() {
    assert_has(&gen_in("Text { text: self.name; }"), "ui::text(&name)");
}

#[test]
fn text_with_two_properties_fails_the_rust_build() {
    let rust = gen_in("Text { text: \"\\{level} \\{name}\"; }");
    assert_has(&rust, "compile_error!");
    assert_has(&rust, "interpolates level, name");
}

#[test]
fn string_literals_are_escaped_not_injected() {
    let rust = gen_in(r#"Text { text: "say \"hi\" \\ \"); evil(); (\""; }"#);
    assert_has(&rust, r#"ui::text("say \"hi\" \\ \"); evil(); (\"")"#);
    let rust = gen_in(r#"Text { text: "self.value is a constant"; }"#);
    assert_has(&rust, "\"self.value is a constant\"");
    assert!(!rust.contains(".get()"), "literal was desugared:\n{rust}");
}

#[test]
fn ternary_keeps_both_branches() {
    let rust = gen(
        "component C { property<bool> active: false; Label { text: active ? \"yes\" : \"no\"; } }",
    );
    assert_has(&rust, "\"yes\"");
    assert_has(&rust, "\"no\"");
}

// ─── Bindings and callbacks ──────────────────────────────────────────────────

#[test]
fn two_way_binding_shares_the_signal() {
    let rust = gen("component L { property<string> name: \"\"; TextEdit { text @= self.name; } }");
    assert_has(&rust, "ui::text_edit(&name)");
}

#[test]
fn two_way_binding_needs_an_editable_widget_and_a_property() {
    assert_has(
        &gen_in("ProgressBar { value @= self.level; }"),
        "works only on TextEdit",
    );
    assert_has(
        &gen_in("Slider { value @= 0.5; }"),
        "needs a property to write back to",
    );
    assert_has(
        &gen_in("Markdown { text @= self.name; }"),
        "works only on TextEdit",
    );
}

#[test]
fn computed_binding_reads_like_a_one_way_binding() {
    let one_way = gen_in("Slider { value: self.level; }");
    assert_eq!(gen_in("Slider { value #= self.level; }"), one_way);
}

#[test]
fn clicked_handler_updates_a_cloned_signal() {
    let rust = gen(include_str!("fixtures/counter.vi"));
    assert_has(
        &rust,
        "ui::button(\"Increment\").on_click({\n                    let count = count.clone();\n                    move || count.update(|n| *n += 1)\n                })",
    );
}

#[test]
fn a_float_property_steps_by_a_float() {
    let rust = gen_in("Button { clicked => { level += 1; } }");
    assert_has(&rust, "move || level.update(|n| *n += 1.0)");
}

#[test]
fn a_rust_handler_gets_clones_of_the_properties_it_names() {
    let rust = gen_in("Button { clicked => { self.name.set(String::new()); } }");
    assert_has(&rust, "let name = name.clone();");
    assert!(
        !rust.contains("let level = level.clone();"),
        "captured an unused property:\n{rust}"
    );
}

// ─── Control flow ────────────────────────────────────────────────────────────

#[test]
fn if_reads_the_property_when_built() {
    let rust = gen("component C { in property <bool> show: true; VBox { if self.show { Label { text: \"p\"; } } } }");
    assert_has(&rust, "if *show.get() {");
    assert_has(&rust, "} else {\n");
    assert_has(&rust, "ui::column![]");
}

#[test]
fn for_builds_one_node_per_item() {
    let rust = gen("component C { in property <string> items: \"\"; VBox { for item in self.items { Label { text: item; } } } }");
    assert_has(&rust, "viui::node_widgets::column::Column::new(");
    assert_has(&rust, "(*items.get())\n");
    assert_has(
        &rust,
        ".map(|item| ui::text(alloc::string::ToString::to_string(item)).into_node())",
    );
}

#[test]
fn a_loop_variable_is_formatted_not_mapped() {
    let rust =
        gen("component C { VBox { for item in [1, 2] { Text { text: \"Item \\{item}\"; } } } }");
    assert_has(&rust, "ui::text(alloc::format!(\"Item {item}\"))");
    assert!(
        !rust.contains("item.map("),
        "loop variable treated as a signal:\n{rust}"
    );
}

// ─── Diagnostics ─────────────────────────────────────────────────────────────

#[test]
fn unsupported_widgets_fail_the_rust_build() {
    for (dsl, name) in [
        ("FooWidget { }", "FooWidget"),
        ("LineChart { }", "LineChart"),
        ("BarChart { }", "BarChart"),
        ("Dialog { }", "is not available in .vi files"),
        ("DropDown { }", "is not available in .vi files"),
    ] {
        let rust = gen_in(dsl);
        assert_has(&rust, "compile_error!");
        assert_has(&rust, name);
    }
    assert_has(&gen_in("Canvas { width: 4px; }"), "needs `paint:");
    assert_has(&gen_in("RichText { }"), "needs `spans:");
    assert_has(
        &gen_in("RichText { spans: self.name; }"),
        "must name a Rust function",
    );
    assert_has(
        &gen_in("RichText { spans: make(3); }"),
        "ui::rich_text(make(3))",
    );
    assert_has(
        &gen_in("TouchArea { clicked => { } }"),
        "callback 'clicked' on widget 'TouchArea'",
    );
}

#[test]
fn defaults_that_are_not_literals_fail_the_rust_build() {
    let rust = gen(
        "component C {\n    in property <int> a: 1;\n    in property <int> b: a;\n    \
         in property <bool> t: !false;\n    in property <duration> d: 250ms;\n    \
         in property <int> n: -2;\n    VBox { }\n}",
    );
    assert_has(
        &rust,
        "default of property 'b' at line 3 must be a int literal",
    );
    assert_has(
        &rust,
        "default of property 't' at line 4 must be a bool literal",
    );
    assert_has(&rust, "property 'd' at line 5 has type 'duration'");
    assert_has(&rust, "let n = Signal::new(-2i32);");
}

#[test]
fn an_escaped_backslash_does_not_start_interpolation() {
    let rust = gen_in(r#"Text { text: "a \\{b}"; }"#);
    assert_has(&rust, r#"ui::text("a \\{b}")"#);
}

// ─── Snapshots ───────────────────────────────────────────────────────────────

/// Generated code must not drift silently: viui's `vi_eject_tests.rs`
/// compiles and renders these snapshots. `UPDATE_SNAPSHOTS=1` rewrites them.
#[test]
fn fixtures_match_their_snapshots() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for name in ["counter", "widgets"] {
        let rust = gen(&std::fs::read_to_string(dir.join(format!("fixtures/{name}.vi"))).unwrap());
        let snap = dir.join(format!("snapshots/{name}.rs"));
        if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&snap, &rust).unwrap();
        }
        let expected = std::fs::read_to_string(&snap).unwrap_or_default();
        assert!(
            rust == expected,
            "{name}.vi output changed; rerun with UPDATE_SNAPSHOTS=1:\n{rust}"
        );
    }
}
