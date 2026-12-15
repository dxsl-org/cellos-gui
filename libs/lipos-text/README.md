# lipos-text

Outline text for [Lipos](https://crates.io/crates/lipos): OpenType shaping
through [HarfRust](https://crates.io/crates/harfrust) (ligatures, kerning, mark
positioning) with per-cluster font fallback, bidirectional text (UAX #9:
Hebrew, Arabic and mixed-direction lines in visual order, with carets, hit
testing and selection boxes), Unicode line breaking (UAX #14), a
bounded cache of shaped runs and a bounded glyph atlas over `ab_glyph`, for the
bundled Inter and JetBrains Mono faces and fonts the app registers.
Unicode-normalized (NFC) measuring and drawing into BGRA buffers. With the
`color-glyphs` feature, emoji draw in their own colours (COLR v0/v1 paint
graphs, CBDT/sbix bitmaps). `no_std` + `alloc`.

License: MPL-2.0 (file-level copyleft). Code that links this crate keeps its
own license; changes to these files stay MPL-2.0.
