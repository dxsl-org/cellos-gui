# Lipos

A small retained UI toolkit for Rust: `no_std` + `alloc`, CPU rendering into a
pixel buffer, signal-driven partial repaint. It was built for the Cellos OS and
runs on the desktop through an adapter.

## Crates

| Crate | Role | License |
|---|---|---|
| `lipos` | Core: layout, widgets, signals, themes, renderer, `PixelTarget` contract | MIT |
| `lipos-raster` | Pixel primitives: canvas, rounded rects, shadow, line icons, 8×8 bitmap font | MPL-2.0 |
| `lipos-text` | Glyph atlas and typography over `ab_glyph` | MPL-2.0 |
| `lipos-fonts` | Bundled Inter 4.1 and JetBrains Mono 2.304 | OFL-1.1 |
| `lipos-macros` | `lps!`: `.lps` markup inline in Rust | MIT |
| `lipos-compiler` | The `.lps` compiler (lexer, parser, Rust codegen) | Apache-2.0 OR MIT |
| `lipos-build` | `build.rs` helper that compiles `*.lps` files | Apache-2.0 OR MIT |
| `lipos-winit` | Desktop adapter: winit window plus softbuffer presentation (std) | MIT |
| `lipos-cellos` | Cellos adapter: compositor surface, window lifecycle, input, palette | MIT |

A platform plugs in through `lipos::target::PixelTarget` (a CPU pixel buffer
plus damage) and feeds `lipos::event::Event`s and `lipos::theme::set_system`.
`lipos` itself depends on no OS crate. `scripts/check-lipos-standalone.sh`
builds and tests the set outside the Cellos tree to keep it that way.

## Three ways to build UI

All three produce the same widget tree.

- **Rust builder** (`use lipos::prelude::*`):

  ```rust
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
- **`lps!`**: the same markup inline in a Rust file.

## Desktop quick start

```sh
cargo run --manifest-path gui/libs/lipos-winit/Cargo.toml --example counter
```

`lipos_winit::run(title, (width, height), || root.into_node())` opens one
window and runs until it closes. `run_app` lets the app build its `App`,
for a shared action queue, animations, toasts or its own theme.

Frames are drawn on the CPU, and only the damaged region is copied to the
window. Layout is in physical pixels; `run` sizes the default font from the
DPI scale, and again when the scale changes.

## Licenses

- MIT covers `lipos`, `lipos-macros`, `lipos-winit` and `lipos-cellos`.
- `lipos-compiler` and `lipos-build` are Apache-2.0 OR MIT.
- `lipos-raster` and `lipos-text` are MPL-2.0, which is file-level copyleft. An
  application that links them keeps its own license. Changes to those files
  stay MPL-2.0. A binary that contains them, changed or not, must tell
  recipients where to get their source (MPL-2.0 §3.2).
- The fonts in `lipos-fonts` are under the SIL Open Font License 1.1. Ship each
  family's `OFL.txt` with any binary that embeds them.
