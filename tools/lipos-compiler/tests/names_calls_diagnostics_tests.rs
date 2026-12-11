// SPDX-License-Identifier: MIT OR Apache-2.0
//! Element names, callbacks and functions: each misuse is one error at the
//! offending text.

use lipos_compiler::{compile, Options};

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

/// `members` (callbacks, functions, properties) and `body` (elements) in one
/// component, after a `Child` component offering `pub property <int> count`,
/// a private `secret`, `callback done(ok: bool) -> int` and `pub fn reset()`.
fn component(members: &str, body: &str) -> String {
    format!(
        "component Child {{\n    pub property <int> count;\n    property <int> secret;\n    \
         callback done(ok: bool) -> int;\n    pub fn reset() {{ count = 0; }}\n    Text {{ }}\n}}\n\
         component T {{\n    property <int> n;\n    {members}\n    Column {{ {body} }}\n}}"
    )
}

fn assert_error(members: &str, body: &str, message: &str, at: &str) {
    let (got, text) = error(&component(members, body));
    assert!(
        got.contains(message),
        "`{members} {body}`: message `{got}` lacks `{message}`"
    );
    assert_eq!(text, at, "`{members} {body}`: error points at `{text}`");
}

#[test]
fn element_names_and_members_are_checked() {
    assert_error(
        "",
        "Text { text: nope.text; }",
        "unknown element name `nope`",
        "nope.text",
    );
    assert_error(
        "",
        "TextEdit as e { } Text { text: e.color; }",
        "TextEdit has no member `color`; it has text",
        "e.color",
    );
    assert_error(
        "",
        "Child as c { } Button { clicked => { c.secret = 1; } }",
        "`secret` is not a `pub property` of component `Child`",
        "c.secret",
    );
    assert_error("", "TextEdit as n { }", "`n` is already a name here", "n");
    assert_error(
        "",
        "for x in [1] { TextEdit as e { } } Text { text: e.text; }",
        "only visible there",
        "e.text",
    );
    assert_error("", "Text { text: n.text; }", "int has no fields", "text");
    assert_error("", "Text { text: root.n; }", "write `self.n`", "root.n");
}

#[test]
fn callbacks_are_raised_in_handlers_and_answered_with_return() {
    assert_error(
        "callback found(q: string) -> bool;",
        "Text { text: found(\"a\") ? \"y\" : \"n\"; }",
        "runs code outside the component",
        "found(\"a\")",
    );
    assert_error(
        "",
        "Child { done(ok) => { n = 1; } }",
        "must end with `return value;`",
        "done",
    );
    assert_error(
        "",
        "Child { done(ok) => { return 1; n = 2; } }",
        "must be the last statement",
        "1",
    );
    assert_error(
        "",
        "Button { clicked => { return 1; } }",
        "this code returns nothing",
        "1",
    );
    assert_error(
        "",
        "Child { done(a, b) => { return 1; } }",
        "takes 1 parameter",
        "done",
    );
    assert_error(
        "",
        "Child { done(ok) => { return \"x\"; } }",
        "expected int, found string",
        "\"x\"",
    );
    assert_error(
        "",
        "Child { gone => { } }",
        "has no callback `gone`",
        "gone",
    );
    assert_error(
        "",
        "Child { secret: 1; }",
        "has no `pub property` `secret`",
        "secret",
    );
}

#[test]
fn functions_are_checked_where_they_are_called() {
    assert_error(
        "",
        "Text { text: nope(1); }",
        "unknown function `nope`",
        "nope",
    );
    assert_error(
        "fn twice(a: int) -> int { a * 2 }",
        "Text { text: \"\\{twice(1, 2)}\"; }",
        "takes 1 argument(s), not 2",
        "twice(1, 2)",
    );
    assert_error(
        "fn twice(a: int) -> int { a * 2 }",
        "Text { text: \"\\{twice(\"x\")}\"; }",
        "expected int, found string",
        "\"x\"",
    );
    assert_error(
        "fn clear() { n = 0; }",
        "Text { text: \"\\{clear()}\"; }",
        "changes state and gives no value",
        "clear()",
    );
    assert_error(
        "fn twice(a: int) -> int { a * 2 }",
        "Button { clicked => { twice(1); } }",
        "calling it alone does nothing",
        "twice(1)",
    );
    assert_error(
        "fn f(a: int) -> int { g(a) } fn g(a: int) -> int { f(a) }",
        "Text { }",
        "functions cannot call themselves: f → g → f",
        "f",
    );
    assert_error(
        "fn total() -> int { n }",
        "Column { padding: total(); }",
        "reads properties, which cannot be read here",
        "total()",
    );
    assert_error(
        "fn min(a: int) -> int { a }",
        "Text { }",
        "built-in function",
        "min",
    );
    assert_error(
        "",
        "Child as c { } Text { text: \"\\{c.reset()}\"; }",
        "changes state and gives no value",
        "c.reset()",
    );
    assert_error(
        "",
        "Child as c { } Button { clicked => { c.nope(); } }",
        "has no `pub fn nope`",
        "nope",
    );
}

#[test]
fn slint_spellings_name_the_lipos_form() {
    let message = |src: &str| error(src).0;
    assert!(message("component T { t := Text { } }").contains("write `Text as t { .. }`"));
    assert!(message("component T { callback f(int); Text { } }")
        .contains("write `callback f(value: int)`"));
    assert!(message("component T { pure function f() -> int { 1 } }").contains("is not .lipos"));
    assert!(
        message("component T { property <int> a; Slider { value <=> a; } }").contains("not `<=>`")
    );
}
