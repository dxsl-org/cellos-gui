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

## Embedding in your own event loop

A host that owns its winit loop (several windows, custom user events, a
window drawn by other means) attaches an app to each of its windows with
`Embedded`, forwards that window's events and combines the deadlines:

```rust,no_run
use std::rc::Rc;
use lipos::prelude::*;

fn attach(window: winit::window::Window) -> Result<lipos_winit::Embedded, lipos_winit::Error> {
    lipos_winit::Embedded::new(
        Rc::new(window),
        |renderer| App::new(Text::new("Hello").into_node(), renderer)
            .with_font(lipos_fonts::INTER_REGULAR, 16.0),
        || { /* send a user event through the loop's proxy; it calls `wake` */ },
    )
}
// window_event for `ui.id()`: ui.handle_event(&event)?  (CloseRequested is yours)
// about_to_wait:              ui.about_to_wait() -> earliest deadline of all windows
// user event:                 ui.wake()
```

`cargo run --example two_windows` runs two apps on one loop.

License: MIT OR Apache-2.0.
