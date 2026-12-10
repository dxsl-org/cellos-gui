// SPDX-License-Identifier: MIT OR Apache-2.0
lipos::lps!(r#"
    component Panel {
        property <int> count: 0;
        Text { text: "n"; color: count; }
    }
"#);

fn main() {}
