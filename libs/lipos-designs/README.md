# lipos-designs

Design systems for [Lipos](https://github.com/dxsl-org/lipos). Each design has
a light and a dark theme sharing its own look: how buttons, fields, check
boxes, radio buttons, switches, sliders, progress bars, drop-downs, popups,
scroll bars, tabs and the focus ring are drawn. Spin boxes and combo boxes
follow from the button and field looks.

| Feature | Design | Look |
|---|---|---|
| `fluent` | `FLUENT` | Windows 11 inspired: 4 px corners, accent-filled marks, layered fills |
| `material` | `MATERIAL` | Material 3: pill buttons, tonal surfaces, state layers |
| `cupertino` | `CUPERTINO` | macOS inspired: compact, soft depth, blue focus glow |
| `lipos` | `LIPOS` | Lipos's own look (Cellos): dark-first, quiet borders, tight spacing |
| `classic` | `CLASSIC` | Classic desktop: grey 3D bevels, square corners |

All five are on by default. The crate is `no_std`; take only the designs you
ship to keep the binary small.

```rust,ignore
// One design for every platform…
app.set_design(&lipos_designs::FLUENT);
// …or the one for the OS the app is built for (feature `native`):
// Fluent on Windows, Cupertino on macOS, Lipos elsewhere.
app.set_design(lipos_designs::native_design());
// …or let a settings picker switch it at run time.
app.follow_design(picked.map(|name| /* a &'static dyn Design */));
```

The app keeps following the system palette (or `App::follow_palette`), accent
colour and contrast in the design's colours; `App::set_theme` still wins.
Nothing from Microsoft, Google or Apple is bundled: the looks are drawn, the
text uses the app's fonts.

`cargo run -p lipos-winit --example designs` shows them all on the desktop.

License: MIT OR Apache-2.0.
