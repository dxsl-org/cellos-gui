# lipos-build

Compile [Lipos](https://crates.io/crates/lipos) `.lipos` files from `build.rs`:

```rust,ignore
// build.rs
fn main() {
    lipos_build::compile("ui/*.lipos");
}
```

Each `ui/<name>.lipos` becomes `$OUT_DIR/<name>.rs`, and files they import are
compiled too. `$OUT_DIR/lipos.rs` includes them all; include it in one module:
`include!(concat!(env!("OUT_DIR"), "/lipos.rs"));`.

License: MIT OR Apache-2.0.
