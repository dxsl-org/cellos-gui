// SPDX-License-Identifier: MIT OR Apache-2.0
lipos::lipos!(r#"
    component Panel {
        property <length> size: 12px;
        Text { text: "n"; font_size: size; }
    }
"#);

fn main() {}
