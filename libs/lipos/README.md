# Lipos

A small retained UI toolkit for Rust: `no_std` + `alloc`, CPU rendering into a
pixel buffer, signal-driven partial repaint. Widgets read `Signal`s; a changed
signal repaints only the widgets that read it.

## Crates

| Crate | Role | License |
|---|---|---|
| `lipos` | Core: layout, widgets, signals, themes, renderer, `PixelTarget` contract | MIT OR Apache-2.0 |
| `lipos-raster` | Pixel primitives: canvas, rounded rects, shadow, line icons, 8×8 bitmap font | MPL-2.0 |
| `lipos-text` | Glyph atlas and typography over `ab_glyph` | MPL-2.0 |
| `lipos-fonts` | Bundled Inter 4.1 and JetBrains Mono 2.304 | OFL-1.1 |
| `lipos-macros` | `lps!`: `.lps` markup inline in Rust | MIT OR Apache-2.0 |
| `lipos-compiler` | The `.lps` compiler: source to Rust builder code | MIT OR Apache-2.0 |
| `lipos-build` | `build.rs` helper that compiles `*.lps` files | MIT OR Apache-2.0 |
| `lipos-winit` | Desktop adapter: winit window plus softbuffer presentation (std) | MIT OR Apache-2.0 |

A platform plugs in through `lipos::render::PixelTarget` (a CPU pixel buffer
plus damage), feeds `lipos::event::Event`s and may set the system palette with
`lipos::theme::set_system`. `lipos` itself depends on no OS crate.

## Three ways to build UI

All three produce the same widget tree.

- **Rust builder** (`use lipos::prelude::*`):

  ```rust
  use lipos::prelude::*;

  let count = Signal::new(0);
  let inc = count.clone();
  let ui = lipos::column![
      text(count.map(|n| format!("Count: {n}"))),
      button("Increment").on_click(move || inc.update(|n| *n += 1)),
  ];
  ```

- **`.lps` files** compiled by `lipos-build` in `build.rs`
  (`lipos_build::compile("*.lps")`), then
  `include!(concat!(env!("OUT_DIR"), "/counter.rs"))` and `Counter::new()`.
- **`lps!`**: the same markup inline in a Rust file (feature `macros`, on by
  default).

## Running it

`lipos::App` owns the widget tree and a renderer. A platform adapter calls
`App::tick` once per frame with the input it collected; the app lays out,
repaints the damaged region and presents it through the `PixelTarget`.

On the desktop, `lipos-winit` does all of that:
`lipos_winit::run(title, (width, height), || root.into_node())` opens one
window and runs until it closes.

## Licenses

- `lipos`, `lipos-macros`, `lipos-compiler`, `lipos-build` and `lipos-winit`
  are MIT OR Apache-2.0, at your option.
- `lipos-raster` and `lipos-text` are MPL-2.0, which is file-level copyleft. An
  application that links them keeps its own license. Changes to those files
  stay MPL-2.0. A binary that contains them, changed or not, must tell
  recipients where to get their source (MPL-2.0 §3.2).
- The fonts in `lipos-fonts` are under the SIL Open Font License 1.1. Ship each
  family's `OFL.txt` with any binary that embeds them.
