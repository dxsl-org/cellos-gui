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

## System appearance

Apps follow the OS's look while they run: light or dark mode, the accent
colour (darkened or lightened where it would not read on the palette),
high contrast, reduced motion and the text size. On Linux all of it comes
from the XDG settings portal (`org.freedesktop.appearance`, with GNOME's
`enable-animations`, `text-scaling-factor` and, on Ubuntu, the Yaru theme's
accent where the portal has no key), and changes arrive as the portal
announces them. On Windows it comes from `UISettings` and
`AccessibilitySettings`, read again on their change events and when a window
gains focus. On macOS it comes from AppKit (the app's effective appearance,
`controlAccentColor`, the workspace's accessibility options), read when a
window gains focus or its theme changes and when AppKit announces that the
system colours or accessibility display options changed; macOS has no app
text size setting.
Where nothing is reported (no session bus on Linux) the window's own light or
dark theme is used. An app with its own theme
(`App::set_theme`) keeps its colours; motion and text size still apply.
`cargo run --example appearance` shows what is read.

`run` draws with the OS's UI font, read from the user's machine (nothing is
bundled): Segoe UI Variable / Segoe UI with Segoe UI Semibold on Windows, SF
on macOS (no separate semibold face: Inter SemiBold), and the desktop's
interface font on Linux (GNOME's `font-name`, located with fontdb). Inter
remains the first fallback for missing characters and is used when no OS font
is found. Characters neither has (emoji, Chinese, Japanese, Korean, symbols)
come from the fonts installed on the machine, found with fontdb: Segoe UI
Emoji, Microsoft YaHei, Yu Gothic, Malgun Gothic on Windows; Apple Color
Emoji, PingFang, Hiragino, Apple SD Gothic Neo on macOS; Noto Color Emoji and
Noto Sans CJK on Linux. The font list is read once on a background thread and
each file once per process. `Window::system_font(false)` keeps Inter only.
`lipos_winit::system_fonts()` gives the same `Fonts` to apps built with
`run_app` or `Embedded`.

Turn both off with `default-features = false` (drops zbus, fontdb and the
platform crates).

## Several windows

`Host` runs any number of windows on one loop; its `WindowOpener` opens more
at runtime (from a button, say) and the loop ends when the last one closes or
on `WindowOpener::exit`. `lipos_winit::opener(cx.platform())` finds the opener
from inside a widget.

```rust,no_run
use lipos::prelude::*;
use lipos_winit::{Host, Window};

let host = Host::new();
let opener = host.opener();
host.opener().open(Window::new("Main", (480, 320)), move || {
    Button::new("New window").on_clicked(move || {
        opener.open(Window::new("Another", (320, 200)), || Text::new("Hi"));
    })
});
host.run().unwrap();
```

UI code moves, resizes, minimises and maximises its window through
`Platform::{begin_window_drag, begin_window_resize, set_window_state}` and
follows `App::window_state()`. `Window::position` and `Window::maximized`
restore what `Embedded::geometry` / `Embedded::on_geometry` saved (positions
are ignored on Wayland). `cargo run --example two_windows` opens windows from
a button (`-- --smoke` runs unattended).

## Embedding in your own event loop

A host that owns its winit loop (custom user events, a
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

License: MIT OR Apache-2.0.
