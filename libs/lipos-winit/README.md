# lipos-winit

Desktop adapter for [Lipos](https://crates.io/crates/lipos): one `App` in one
winit window, presented with softbuffer (CPU frames, no GPU).

```rust,no_run
use lipos::prelude::*;

lipos_winit::run("Hello", (480, 320), || text("Hello from Lipos")).unwrap();
```

`cargo run --example counter` shows a counter and a dropdown.

License: MIT OR Apache-2.0.
