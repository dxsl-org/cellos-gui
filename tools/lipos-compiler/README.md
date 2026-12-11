# lipos-compiler

The compiler for the [Lipos](https://crates.io/crates/lipos) `.lipos` UI
language: `.lipos` source to Rust builder code. Errors come back as
`Diagnostic`s with file, line, column and the source line.

```rust
let src = r#"
    component Counter {
        pub property <int> count: 0;
        Column {
            Text { text: "Count: \{count}"; }
            Button { text: "+1"; clicked => { count += 1; } }
        }
    }
"#;
let out = lipos_compiler::compile(src, &lipos_compiler::Options::default()).unwrap();
assert!(out.rust.contains("pub struct Counter"));
```

Most projects use it through `lipos-build` (in `build.rs`) or `lipos::lipos!`.
The crate also builds a `lipos-compiler` binary that prints the Rust for a
`.lipos` file.

License: MIT OR Apache-2.0.
