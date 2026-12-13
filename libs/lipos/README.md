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
| `lipos-macros` | `lipos!`: `.lipos` markup inline in Rust | MIT OR Apache-2.0 |
| `lipos-compiler` | The `.lipos` compiler: source to Rust builder code | MIT OR Apache-2.0 |
| `lipos-build` | `build.rs` helper that compiles `*.lipos` files | MIT OR Apache-2.0 |
| `lipos-winit` | Desktop adapter: winit window plus softbuffer presentation (std) | MIT OR Apache-2.0 |

A platform plugs in through `lipos::render::PixelTarget` (a CPU pixel buffer
plus damage), feeds `lipos::event::Event`s and may report the system appearance with
`lipos::theme::set_system_appearance`. `lipos` itself depends on no OS crate.

## One API, two ways to write it

Lipos has one widget API on one runtime. It is written either way, and both
build the same widget tree:

- **Rust** (`use lipos::prelude::*`): each widget is its type, built with a
  constructor that takes only what it needs and chained setters;
  `lipos::column!`/`lipos::row!` stack any widgets:

  ```rust
  use lipos::prelude::*;

  let count = Signal::new(0);
  let inc = count.clone();
  let ui = lipos::column![
      Text::new(count.map(|n| format!("Count: {n}"))),
      Button::new("Increment").on_clicked(move || inc.update(|n| *n += 1)),
  ];
  ```

- **`.lipos`**: markup compiled to exactly that Rust, by `lipos-build` in
  `build.rs` (`lipos_build::compile("ui/*.lipos")`, then
  `include!(concat!(env!("OUT_DIR"), "/lipos.rs"));` and `Counter::new()`) or
  inline with `lipos!` (feature `macros`, on by default). The language:
  [one-page syntax](https://github.com/dxsl-org/lipos/blob/main/docs/lipos-syntax.md),
  [reference](https://github.com/dxsl-org/lipos/blob/main/docs/lipos-language.md),
  [porting from Slint](https://github.com/dxsl-org/lipos/blob/main/docs/slint-to-lipos.md).

The names are the same in both: the `.lipos` element `Button` is the type
`Button`, its handler `clicked` is the method `on_clicked`, and a property is
set by the method of the same name.

## What is in it

- Layout: `Column`, `Row`, `FlexRow`/`FlexColumn` (grow, wrap, justify, align), `Grid` (spans),
  `Stack` + `Align`, `GroupBox`, `Splitter`, `ScrollArea` (both ways).
- Widgets: `Text` (weights, italics, wrap, elide, alignment, font fallback), `Button`, `TextEdit`
  (single and multi line, selection, undo, clipboard, IME), `Checkbox`, `Switch`, `RadioGroup`, `SpinBox`,
  `Slider` (range, step, vertical), `ProgressBar`, `Spinner`,
  `Dropdown`, filtering `ComboBox`, virtualised `ListView` and `TableView`, `DatePicker`, `TimePicker`, `TabWidget`, `Card`, `Image`, `Drawing`, `RichText`, `Markdown`,
  charts, dialogs and toasts.
- Markdown: a bounded GitHub-flavoured parser (`lipos::markdown`: tables, task lists, strikethrough,
  autolinks, nested lists and quotes) giving blocks with source ranges; a streamed reply appended to a
  `MarkdownSource` (`Markdown::from_source`) re-parses only its open last block.
- Box properties on any widget (`Decoration`): background colour or linear gradient, rounded corners,
  border, opacity, clip, padding, `enabled`, `focusable`.
- Input: `TouchArea` (taps, drags, right and double clicks, wheel, hover, cursor shape), `KeyArea`,
  `FocusHandle`.
- Popups: `PopupAnchor` + `PopupHandle` (open next to a widget or at a point), menus (`MenuBar`,
  `ContextMenuArea`, `Menu`, `MenuItem`), `Tooltip`, `Dialog`, `Toast`.
- Time: `Timer`, `Animated` values with easing, `App::channel` to hand results from other threads (`std`).
- Models: `VecModel`/`ModelRc` lists that rows follow.
- Themes: light, dark and paper; `App::follow_palette` switches them from UI code. A `Theme` sets
  colours and design tokens: `shape()` (corner radii, outline width), `metrics()` (control padding
  and heights, indicator, slider, scroll bar and row sizes), `state_layer()` (hover and pressed
  tint), `focus_ring()`, `elevation()` (popup and dialog shadows) and `window_backdrop()` (Mica,
  Acrylic, vibrancy; drawn as their solid fallback colours until an adapter can show them). The defaults are the compact
  desktop look; `KioskTheme` shows touch-sized controls. A theme's `look()` (`theme::Look`) paints the
  chrome of the standard controls (the focus ring per `ControlKind`, within `FOCUS_RING_REACH` of
  the widget); a `theme::Design` groups a light and a dark theme with one look,
  and `App::set_design` / `App::follow_design` draw an app in it (see `lipos-designs`).
- Optional features, off by default: `image-decode` (`Bitmap::decode` for PNG and JPEG, and
  `image_url("..")` in `.lipos`), `svg` (the `Svg` widget: icons drawn sharp at any size, tintable),
  `qr` (the `QrCode` widget), `color-glyphs` (emoji in their own colours: COLR v0/v1 and
  CBDT/sbix fonts; `lipos-winit` turns it on). Without them nothing is added to the build.

`lipos::testing` runs a tree without a window: send clicks, drags, scrolls and
keys, compare frames, and (with `image-decode`) save a frame as a PNG.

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
