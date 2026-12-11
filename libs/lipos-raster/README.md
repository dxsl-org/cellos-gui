# lipos-raster

Pixel-grid raster primitives for [Lipos](https://crates.io/crates/lipos):
rounded rectangles, 1px line icons, a soft drop shadow and an 8×8 bitmap
font, drawn into 32-bit BGRA buffers. `no_std`, no dependencies.

The plain primitives draw every stroke exactly one device pixel wide and land
every edge on the pixel grid (no anti-aliasing), so chrome and icons stay sharp
at any position. The `*_smooth` variants keep straight edges on the grid and
anti-alias rounded corners and slanted lines.

License: MPL-2.0 (file-level copyleft). Code that links this crate keeps its
own license; changes to these files stay MPL-2.0.
