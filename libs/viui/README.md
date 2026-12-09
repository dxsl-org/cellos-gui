# viUI

A small retained UI toolkit for Rust: `no_std` + `alloc`, CPU rendering into a
pixel buffer, signal-driven partial repaint. It was built for the Cellos OS and
runs on the desktop through an adapter.

## Crates

| Crate | Role | License |
|---|---|---|
| `viui` | Core: layout, widgets, signals, themes, renderer, `PixelTarget` contract | MIT |
| `viui-raster` | Pixel primitives: canvas, rounded rects, shadow, line icons, 8×8 bitmap font | MPL-2.0 |
| `viui-text` | Glyph atlas and typography over `ab_glyph` | MPL-2.0 |
| `viui-fonts` | Bundled Inter 4.1 and JetBrains Mono 2.304 | OFL-1.1 |
| `viui-macros` | `vi_design!`: `.vi` markup inline in Rust | MIT |
| `vi-compiler` | The `.vi` compiler (lexer, parser, Rust codegen) | Apache-2.0 OR MIT |
| `viui-build` | `build.rs` helper that compiles `*.vi` files | Apache-2.0 OR MIT |
| `viui-winit` | Desktop adapter: winit window plus softbuffer presentation (std) | MIT |
| `viui-cellos` | Cellos adapter: compositor surface, window lifecycle, input, palette | MIT |

A platform plugs in through `viui::target::PixelTarget` (a CPU pixel buffer
plus damage) and feeds `viui::event::Event`s and `viui::theme::set_system`.
`viui` itself depends on no OS crate. `scripts/check-viui-standalone.sh`
builds and tests the set outside the Cellos tree to keep it that way.

## Three ways to build UI

All three produce the same widget tree.

- **Rust builder** (`use viui::prelude::*`):

  ```rust
  let count = Signal::new(0);
  let inc = count.clone();
  let ui = viui::column![
      text(count.map(|n| format!("Count: {n}"))),
      button("Increment").on_click(move || inc.update(|n| *n += 1)),
  ];
  ```

- **`.vi` files** compiled by `viui-build` in `build.rs`
  (`viui_build::compile("*.vi")`), then
  `include!(concat!(env!("OUT_DIR"), "/counter.rs"))` and `Counter::new()`.
- **`vi_design!`**: the same markup inline in a Rust file.

## Desktop quick start

```sh
cargo run --manifest-path gui/libs/viui-winit/Cargo.toml --example counter
```

`viui_winit::run(title, (width, height), || root.into_node())` opens one
window and runs until it closes. `run_app` lets the app build its `ViApp`,
for a shared action queue, animations, toasts or its own theme.

Frames are drawn on the CPU, and only the damaged region is copied to the
window. Layout is in physical pixels; `run` sizes the default font from the
DPI scale, and again when the scale changes.

## Licenses

- MIT covers `viui`, `viui-macros`, `viui-winit` and `viui-cellos`.
- `vi-compiler` and `viui-build` are Apache-2.0 OR MIT.
- `viui-raster` and `viui-text` are MPL-2.0, which is file-level copyleft. An
  application that links them keeps its own license. Changes to those files
  stay MPL-2.0. A binary that contains them, changed or not, must tell
  recipients where to get their source (MPL-2.0 §3.2).
- The fonts in `viui-fonts` are under the SIL Open Font License 1.1. Ship each
  family's `OFL.txt` with any binary that embeds them.
