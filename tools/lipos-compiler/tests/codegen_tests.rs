// SPDX-License-Identifier: MIT OR Apache-2.0
//! `.lps` → Rust: what bindings, handlers and control flow compile to, and
//! the fixture snapshots that Lipos compiles and renders.

use lipos_compiler::{compile, Options};
use std::path::Path;

pub fn gen(src: &str) -> String {
    let rust = match compile(src, &Options::default()) {
        Ok(out) => out.rust,
        Err(diags) => panic!("unexpected errors:\n{}", render(&diags)),
    };
    syn::parse_str::<syn::File>(&rust)
        .unwrap_or_else(|e| panic!("generated invalid Rust: {e}\n--- generated ---\n{rust}"));
    rust
}

fn render(diags: &[lipos_compiler::Diagnostic]) -> String {
    diags.iter().map(|d| format!("{d}\n")).collect()
}

/// `body` inside a component with a few properties.
pub fn gen_in(body: &str) -> String {
    gen(&format!(
        "component T {{\n    property <float> level: 0.5;\n    property <bool> on: false;\n    \
         property <string> s: \"\";\n    property <int> n: 0;\n    Column {{ {body} }}\n}}"
    ))
}

fn assert_has(rust: &str, needle: &str) {
    assert!(rust.contains(needle), "missing `{needle}` in:\n{rust}");
}

#[test]
fn rust_blocks_and_strings_reach_the_output_verbatim() {
    let rust = gen_in(
        r#"Button { text: "Go"; clicked => { rust { log("hi"); Foo::bar('{'); } } }
           Text { text: s == "on" ? "yes" : "no"; }"#,
    );
    assert_has(&rust, r#"log("hi"); Foo::bar('{');"#);
    assert_has(&rust, r#"s.as_str() == "on""#);
}

#[test]
fn bindings_follow_the_properties_they_read() {
    let rust = gen_in(
        r#"Text { text: "\{n % 3} of \{n * 2}"; }
           ProgressBar { value: level * 2; }
           Text { text: "\{s}/\{n}"; }"#,
    );
    assert_has(&rust, r#"n.map(|n| format!("{} of {}", *n % 3, *n * 2))"#);
    assert_has(&rust, "level.map(|level| *level * 2.0)");
    assert_has(&rust, r#"s.zip(&n).map(|(s, n)| format!("{s}/{n}"))"#);
}

#[test]
fn values_keep_their_units_and_channels() {
    let rust = gen_in(
        r#"Column { padding: 16px + 4px; gap: 2 * 3px; }
           Text { color: #ff000080; }
           Divider { color: #0f08; }"#,
    );
    assert_has(&rust, ".padding(16.0 + 4.0)");
    assert_has(&rust, ".gap(2.0 * 3.0)");
    assert_has(&rust, "Color::rgba(255, 0, 0, 128)");
    assert_has(&rust, "Color::rgba(0, 255, 0, 136)");
}

#[test]
fn bound_widgets_share_with_at_and_copy_with_colon() {
    let rust = gen_in("Slider { value @= level; } Slider { value: level; }");
    assert_has(&rust, "ui::slider(&level)");
    assert_has(&rust, "ui::slider(level.map(|level| *level))");
}

#[test]
fn if_follows_its_condition_and_for_builds_each_item() {
    let rust = gen_in(
        r#"if on { Text { text: "a"; } } else { Text { text: "b"; } }
           for x in [1, 2.5] { Text { text: "\{x}"; } }"#,
    );
    assert_has(
        &rust,
        r#"ui::when(&on, ui::text("a")).otherwise(ui::text("b"))"#,
    );
    assert_has(&rust, "[1.0, 2.5].into_iter()");
}

#[test]
fn handlers_read_current_values_before_writing() {
    let rust = gen_in(
        "Slider { changed(v) => { level = v; n += 1; s = \"\\{n}\"; level -= level / 2; } }",
    );
    assert_has(&rust, "move |v| {");
    assert_has(&rust, "level.set(v);");
    assert_has(&rust, "n.update(|n| *n += 1);");
    assert_has(&rust, "let value = format!(\"{}\", *n.get());");
    assert_has(&rust, "let delta = *level.get() / 2.0;");
}

#[test]
fn generated_code_names_only_the_lps_facade() {
    let rust = gen(&std::fs::read_to_string(fixture("widgets")).unwrap());
    assert_has(&rust, "const _: () = ::lipos::__lps::ABI_V1;");
    for line in rust.lines() {
        if let Some(at) = line.find("lipos::") {
            assert!(
                line[at..].starts_with("lipos::__lps::"),
                "generated code names a lipos path outside __lps: {line}"
            );
        }
        assert!(
            !line.contains("alloc::"),
            "generated code names alloc: {line}"
        );
    }
}

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/{name}.lps"))
}

/// Lipos (`lps_eject_tests.rs`) compiles and renders these snapshots.
/// `UPDATE_SNAPSHOTS=1` rewrites them.
#[test]
fn fixtures_match_their_snapshots() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for name in ["counter", "widgets"] {
        let rust = gen(&std::fs::read_to_string(fixture(name)).unwrap());
        let snap = dir.join(format!("snapshots/{name}.rs"));
        if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&snap, &rust).unwrap();
        }
        let expected = std::fs::read_to_string(&snap).unwrap_or_default();
        assert!(
            rust == expected,
            "{name}.lps output changed; rerun with UPDATE_SNAPSHOTS=1:\n{rust}"
        );
    }
}
