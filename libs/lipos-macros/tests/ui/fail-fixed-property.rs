lipos::lps!(r#"
    component Panel {
        property <int> count: 0;
        Text { text: "n"; color: count; }
    }
"#);

fn main() {}
