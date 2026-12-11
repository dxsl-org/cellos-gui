// SPDX-License-Identifier: MIT OR Apache-2.0
//! Struct and enum types, imports and slots: each misuse is one error at the
//! offending text.

use std::path::{Path, PathBuf};

use lipos_compiler::{compile, compile_files, Options};

/// The single error in `src`: its message and the text it points at.
fn error(src: &str) -> (String, String) {
    let diags = match compile(src, &Options::file("t.lipos")) {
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

/// `decls` at file level, then a component `T` with `members` and `body`.
fn with(decls: &str, members: &str, body: &str) -> String {
    format!(
        "enum Status {{ Online, Away }}\nstruct Contact {{ name: string, status: Status }}\n\
         extern type Avatar;\n{decls}\ncomponent T {{\n    property <Contact> me;\n    \
         property <Avatar> face;\n    {members}\n    Column {{ {body} }}\n}}"
    )
}

fn assert_error(decls: &str, members: &str, body: &str, message: &str, at: &str) {
    let (got, text) = error(&with(decls, members, body));
    assert!(
        got.contains(message),
        "`{decls} {members} {body}`: message `{got}` lacks `{message}`"
    );
    assert_eq!(
        text, at,
        "`{decls} {members} {body}`: error points at `{text}`"
    );
}

#[test]
fn types_fields_and_variants_are_checked() {
    assert_error(
        "",
        "property <Contactt> c;",
        "",
        "unknown type `Contactt`",
        "Contactt",
    );
    assert_error(
        "struct A { b: B } struct B { a: A }",
        "",
        "",
        "cannot contain itself: A → B → A",
        "A",
    );
    assert_error(
        "struct D { x: int, x: int }",
        "",
        "",
        "field `x` is declared twice",
        "x",
    );
    assert_error(
        "",
        "",
        "Text { text: me.nme; }",
        "has no field `nme`; it has name, status",
        "nme",
    );
    assert_error(
        "",
        "",
        "Text { text: Contact { nme: \"a\" }.name; }",
        "has no field `nme`",
        "nme",
    );
    assert_error(
        "",
        "",
        "Text { text: Contact { name: 1 }.name; }",
        "expected string, found int",
        "1",
    );
    assert_error(
        "",
        "",
        "Text { text: Contact { name: \"a\", name: \"b\" }.name; }",
        "field `name` is given twice",
        "name",
    );
    assert_error(
        "",
        "",
        "Text { text: Status.Busy == Status.Away ? \"a\" : \"b\"; }",
        "no variant `Busy`; it has Online, Away",
        "Busy",
    );
    assert_error(
        "",
        "",
        "Text { text: Status.online == Status.Away ? \"a\" : \"b\"; }",
        "did you mean `Status.Online`?",
        "online",
    );
    assert_error(
        "",
        "",
        "Text { text: \"\\{me}\"; }",
        "Contact cannot be shown as text",
        "me",
    );
    assert_error(
        "",
        "",
        "Text { text: me.status < Status.Away ? \"a\" : \"b\"; }",
        "compares numbers",
        "me.status < Status.Away",
    );
    assert_error(
        "",
        "",
        "Text { text: me == Status.Away ? \"a\" : \"b\"; }",
        "compares equal types",
        "me == Status.Away",
    );
    assert_error(
        "",
        "",
        "Button { clicked => { me.nme = \"x\"; } }",
        "has no field `nme`",
        "nme",
    );
    assert_error(
        "",
        "",
        "Button { clicked => { me.name += 1; } }",
        "`me.name` is string; `+=` and `-=` take numbers",
        "me.name",
    );
}

#[test]
fn extern_types_are_carried_not_looked_into() {
    assert_error(
        "",
        "",
        "Text { text: face.url; }",
        "`Avatar` is an `extern type`",
        "url",
    );
    assert_error(
        "",
        "",
        "Text { text: Avatar { }.url; }",
        "Avatar is not a struct",
        "Avatar",
    );
    assert_error(
        "",
        "",
        "Text { text: face == face ? \"a\" : \"b\"; }",
        "compares equal types",
        "face == face",
    );
}

#[test]
fn slots_take_their_user_s_children() {
    let (message, at) = error("component P { Column { slot; slot; } }");
    assert!(message.contains("a component has one `slot;`"), "{message}");
    assert_eq!(at, "slot");
    let (message, _) = error("component P { Column { for x in [1] { slot; } } }");
    assert!(message.contains("cannot be inside `for`"), "{message}");
    let (message, at) = error("component P { Text { } } component T { P { Text { } } }");
    assert!(
        message.contains("takes no children: it has no `slot;`"),
        "{message}"
    );
    assert_eq!(at, "Text { }");
}

#[test]
fn other_spellings_name_the_lipos_form() {
    let message = |src: &str| error(src).0;
    assert!(message("export component T { Text { } }").contains("drop `export`"));
    assert!(message("component T { Column { @children } }").contains("`slot;`"));
    assert!(message("component T { Text { text: { x: 1 }; } }").contains("`Point { x: 1 }`"));
    assert!(
        message("import { A } from \"a.lipos\"; component T { Text { } }")
            .contains("compile .lipos files with lipos-build")
    );
}

/// A scratch project of `files` (path, source) under the system temp dir.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("lipos-imports-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (path, src) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, src).unwrap();
    }
    root
}

/// The messages of compiling `entry` in `root`, with the file each names.
fn import_errors(root: &Path, entry: &str) -> Vec<(String, String)> {
    match compile_files(root, &[root.join(entry)]) {
        Ok(_) => panic!("expected import errors"),
        Err(diags) => diags
            .into_iter()
            .map(|d| (d.file.unwrap_or_default(), d.message))
            .collect(),
    }
}

#[test]
fn imports_resolve_inside_the_crate_without_cycles() {
    let root = project(
        "errors",
        &[
            (
                "ui/a.lipos",
                "import { B } from \"b.lipos\";\ncomponent A { B { } }",
            ),
            (
                "ui/b.lipos",
                "import { A } from \"a.lipos\";\ncomponent B { Text { } }",
            ),
            (
                "ui/c.lipos",
                "import { Nope } from \"d.lipos\";\ncomponent C { Text { } }",
            ),
            ("ui/d.lipos", "component D { Text { } }"),
            (
                "ui/e.lipos",
                "import { D } from \"../../x.lipos\";\ncomponent E { Text { } }",
            ),
            (
                "ui/f.lipos",
                "import { D } from \"missing.lipos\";\ncomponent F { Text { } }",
            ),
            (
                "ui/g.lipos",
                "import { D } from \"d.txt\";\ncomponent G { Text { } }",
            ),
            (
                "ui/h.lipos",
                "import { D } from \"d.lipos\";\ncomponent D { Text { } }",
            ),
        ],
    );
    let has = |entry: &str, file: &str, text: &str| {
        let errors = import_errors(&root, entry);
        assert!(
            errors.iter().any(|(f, m)| f == file && m.contains(text)),
            "{entry}: no `{text}` in {file}: {errors:?}"
        );
    };
    has(
        "ui/a.lipos",
        "ui/b.lipos",
        "import cycle: ui/a.lipos → ui/b.lipos → ui/a.lipos",
    );
    has(
        "ui/c.lipos",
        "ui/c.lipos",
        "`Nope` is not declared in d.lipos",
    );
    has("ui/e.lipos", "ui/e.lipos", "is outside the crate");
    has("ui/f.lipos", "ui/f.lipos", "no file `missing.lipos`");
    has("ui/g.lipos", "ui/g.lipos", "is not a .lipos file");
    has(
        "ui/h.lipos",
        "ui/h.lipos",
        "`D` is imported; give this one another name",
    );
}
