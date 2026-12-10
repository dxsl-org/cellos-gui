# lipos-build

Compile [Lipos](https://crates.io/crates/lipos) `.lps` files from `build.rs`:

```rust,ignore
// build.rs
fn main() {
    lipos_build::compile("ui/*.lps");
}
```

Each `ui/<name>.lps` becomes `$OUT_DIR/<name>.rs`; include it with
`include!(concat!(env!("OUT_DIR"), "/<name>.rs"))`.

License: MIT OR Apache-2.0.
