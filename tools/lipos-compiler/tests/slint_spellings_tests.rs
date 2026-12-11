// SPDX-License-Identifier: MIT OR Apache-2.0
//! Spellings from Slint are never accepted; each names the `.lipos` form, so a
//! port (often by an AI agent) converges in one round trip.

use lipos_compiler::{compile, Options};

const CASES: &[(&str, &str)] = &[
    ("component T { in property <int> x; Text { text: \"a\"; } }", "write `pub property`"),
    ("component T { in-out property <int> x; Text { text: \"a\"; } }", "`in-out` is not a property visibility"),
    ("component T { out property <int> x; Text { text: \"a\"; } }", "`out` is not"),
    ("component T { callback clicked; Text { text: \"a\"; } }", "write `callback clicked();`"),
    ("component T { Rectangle { } }", "an empty box is `Space"),
    ("component T { LineEdit { } }", "did you mean `TextEdit`"),
    ("component T { TouchArea { clicked => { } Text { text: \"a\"; } } }", "did you mean `tapped`"),
    ("component T { Text { font-size: 12px; } }", "write `font_size`"),
    ("component T { Text { text: \"a\"; horizontal-alignment: center; } }", "write `horizontal_alignment`"),
    ("export component T { Text { text: \"a\"; } }", "drop `export`"),
    ("component T { property <[int]> xs; for x in xs : Text { text: \"a\"; } }", "a `for` has a body"),
    ("component T { property <bool> c; if c : Text { text: \"a\"; } }", "an `if` has a body"),
    ("component T { property <int> x; Text { text: \"\\{root.x}\"; } }", "write `self.x`"),
    ("component T { pure function f() -> int { 1 } Text { text: \"a\"; } }", "write `fn name"),
    ("component T { Text { text: \"a\"; color: red; } }", "`red` is `#ff0000`"),
    ("component T { Text { text: \"a\"; background: @linear-gradient(90deg, #f00 0%, #00f 100%); } }", "linear_gradient(angle"),
    ("component T { Image { source: @image-url(\"x.png\"); } }", "images come from Rust"),
    ("component T { property <bool> c; Text { text: \"a\"; opacity: 1.0; states [ on when c : { opacity: 0.5; } ] } }", "states are written `states {"),
    ("component T { FocusScope { Text { text: \"a\"; } } }", "did you mean `KeyArea`"),
    ("component T { Flickable { Text { text: \"a\"; } } }", "did you mean `ScrollArea`"),
    ("component T { VerticalBox { } }", "did you mean `Column`"),
    ("component T { HorizontalLayout { spacing: 4px; Text { text: \"a\"; } } }", "did you mean `Row`"),
    ("component T { GridLayout { } }", "nest `Row`s in a `Column`"),
    ("component T { Switch { } }", "use a `Checkbox`"),
    ("component T { property <image> i; Text { text: \"a\"; } }", "images are Rust values"),
    ("component T { property <string> s; Text { text: \"a\" + s; } }", "join text with"),
    ("component T { property <int> x; Button { text: \"a\"; clicked => { x++; } } }", "write `x += 1;`"),
    ("component T { property <int> x; Text { text: \"a\"; x <=> x; } }", "with `@=`"),
    ("global G { in property <int> x; }", "there are no globals"),
    ("component T inherits Window { Text { text: \"a\"; } }", "drop `inherits"),
];

#[test]
fn slint_spellings_name_the_lipos_form() {
    for (src, hint) in CASES {
        let diags = match compile(src, &Options::file("t.lipos")) {
            Ok(_) => panic!("`{src}` compiled"),
            Err(d) => d,
        };
        let messages: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
        assert!(
            messages.iter().any(|m| m.contains(hint)),
            "`{src}`: {messages:?} lacks `{hint}`"
        );
    }
}
