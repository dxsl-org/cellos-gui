# lipos-winit

Desktop adapter for [Lipos](https://crates.io/crates/lipos): one `App` in one
winit window, presented with softbuffer (CPU frames, no GPU), on Windows,
macOS and Linux (X11 and Wayland).

```rust,no_run
use lipos::prelude::*;

lipos_winit::run("Hello", (480, 320), || Text::new("Hello from Lipos")).unwrap();

// Window options and closing from UI code:
lipos_winit::Window::new("Settings", (600, 420))
    .min_size((460, 360))
    .centered(true)
    .run_app(|renderer| {
        let app = App::new(Text::new("…"), renderer);
        let close = app.close_handle(); // call close.close() from a Close button
        drop(close);
        app
    })
    .unwrap();
```

Lengths are logical pixels; the window's DPI scale is applied for you.
`cargo run --example counter` shows a counter and a dropdown.

License: MIT OR Apache-2.0.
