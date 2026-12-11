// SPDX-License-Identifier: MIT OR Apache-2.0
//! `image_url("..")`: files next to the `.lipos` file are built in by
//! absolute path; wrong ones are one error naming the problem.

use std::path::PathBuf;

use lipos_compiler::{compile, compile_files, Options};

/// A crate folder holding `ui/app.lipos` with `body` and the files named.
fn project(name: &str, body: &str, files: &[&str]) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("lipos-assets-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("ui/icons")).unwrap();
    for f in files {
        std::fs::write(root.join(f), b"x").unwrap();
    }
    let app = root.join("ui/app.lipos");
    std::fs::write(
        &app,
        format!("component App {{\n    Column {{ {body} }}\n}}\n"),
    )
    .unwrap();
    (root, app)
}

#[test]
fn files_next_to_the_lipos_file_are_built_in() {
    let body = "Image { source: image_url(\"icons/logo.png\"); } \
                Svg { source: image_url(\"./icons/tick.svg\"); }";
    let (root, app) = project("ok", body, &["ui/icons/logo.png", "ui/icons/tick.svg"]);
    let out = compile_files(&root, &[app]).unwrap_or_else(|d| panic!("{d:#?}"));
    let rust = &out[0].rust;
    let logo = root.join("ui/icons/logo.png");
    let svg = root.join("ui/icons/tick.svg");
    assert!(
        rust.contains(&format!(
            "::lipos::__lipos_image_file!(include_bytes!({:?}))",
            logo
        )),
        "{rust}"
    );
    assert!(
        rust.contains(&format!("include_bytes!({:?})", svg)),
        "{rust}"
    );
}

#[test]
fn missing_foreign_and_escaping_files_are_errors() {
    let cases = [
        (
            "missing",
            "Image { source: image_url(\"icons/none.png\"); }",
            "no file `icons/none.png`",
        ),
        (
            "kind",
            "Image { source: image_url(\"icons/tick.svg\"); }",
            "takes a png or jpg or jpeg file",
        ),
        (
            "svgkind",
            "Svg { source: image_url(\"icons/logo.png\"); }",
            "takes a svg file",
        ),
        (
            "outside",
            "Image { source: image_url(\"../../x.png\"); }",
            "outside the crate",
        ),
        (
            "abs",
            "Image { source: image_url(\"/etc/x.png\"); }",
            "relative to this file",
        ),
    ];
    for (name, body, message) in cases {
        let (root, app) = project(name, body, &["ui/icons/logo.png", "ui/icons/tick.svg"]);
        let diags = compile_files(&root, &[app]).expect_err(name);
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert!(
            diags[0].message.contains(message),
            "{name}: {}",
            diags[0].message
        );
    }
    let src = "component T {\n    Image { source: image_url(\"a.png\"); }\n}";
    let diags = compile(src, &Options::file("t.lipos")).expect_err("no folder");
    assert!(
        diags[0].message.contains("compiled by lipos-build"),
        "{}",
        diags[0].message
    );
}
