#!/usr/bin/env python3
"""Builds the colour-glyph test fonts (needs fontTools: `pip install fonttools`).

- colr0.ttf, colr1.ttf: synthetic COLR v0 / v1 fonts drawn here (no licence
  beyond this repository's), on emoji code points no text font has. U+1F7E5:
  two solid layers (v0) or a linear gradient (v1); U+1F7E6 (v1): a radial
  gradient; U+1F7E7 (v1): a sweep.
- colr-hostile.ttf: U+1F7E5 nests four 32767x PaintTransforms (coordinates
  far past any canvas); U+1F7E6 has 5000 COLR v0 layers.
- emoji-cbdt.ttf: Noto Color Emoji (OFL-1.1, see OFL.txt) subset to the
  characters the tests shape: pass its path as the first argument.
"""
import sys
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools import subset

UPEM = 1000


def rect(x0, y0, x1, y1):
    pen = TTGlyphPen(None)
    pen.moveTo((x0, y0)); pen.lineTo((x0, y1)); pen.lineTo((x1, y1)); pen.lineTo((x1, y0))
    pen.closePath()
    return pen.glyph()


def build(path, version, hostile=False):
    names = [".notdef", "space", "c0", "c1", "c2", "big", "small"]
    fb = FontBuilder(UPEM, isTTF=True)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap({0x20: "space", 0x1F7E5: "c0", 0x1F7E6: "c1", 0x1F7E7: "c2"})
    glyphs = {n: rect(0, 0, 0, 0) for n in names}
    glyphs["big"] = rect(0, 0, 1000, 1000)
    glyphs["small"] = rect(250, 250, 750, 750)
    for n in ("c0", "c1", "c2"):
        glyphs[n] = rect(0, 0, 1000, 1000)
    fb.setupGlyf(glyphs)
    # Left side bearings must equal each outline's xMin (renderers shift by
    # the difference).
    lsb = {"small": 250}
    fb.setupHorizontalMetrics({n: (1000 if n != ".notdef" else 500, lsb.get(n, 0)) for n in names})
    fb.setupHorizontalHeader(ascent=1000, descent=0)
    fb.setupOS2(sTypoAscender=1000, sTypoDescender=0, usWinAscent=1000, usWinDescent=0)
    fb.setupNameTable({"familyName": f"Lipos COLR{version} Test", "styleName": "Regular"})
    fb.setupPost()
    # Palette: red, blue, green, yellow (RGBA 0..1).
    fb.font["CPAL"] = buildCPAL([[(1, 0, 0, 1), (0, 0, 1, 1), (0, 1, 0, 1), (1, 1, 0, 1)]])
    if hostile:
        paint = {"Format": 10, "Glyph": "big", "Paint": {"Format": 2, "PaletteIndex": 0, "Alpha": 1.0}}
        for _ in range(4):
            paint = {"Format": 12, "Paint": paint,
                     "Transform": {"xx": 32767, "yx": 0, "xy": 0, "yy": 32767, "dx": 0, "dy": 0}}
        glyphs = {"c0": paint, "c1": [("big", 0)] * 5000}
        fb.font["COLR"] = buildCOLR(glyphs, clipBoxes={"c0": (0, 0, 1000, 1000)})
        fb.save(path)
        return
    if version == 0:
        colr = {"c0": [("big", 0), ("small", 1)]}
    else:
        stops = {"ColorStop": [{"StopOffset": 0, "PaletteIndex": 0}, {"StopOffset": 1, "PaletteIndex": 1}]}
        def glyph(paint):
            return {"Format": 10, "Glyph": "big", "Paint": paint}  # PaintGlyph
        linear = {"Format": 4, "ColorLine": stops, "x0": 0, "y0": 0, "x1": 1000, "y1": 0, "x2": 0, "y2": 1000}
        radial = {"Format": 6, "ColorLine": stops, "x0": 500, "y0": 500, "r0": 0, "x1": 500, "y1": 500, "r1": 500}
        sweep = {"Format": 8, "ColorLine": stops, "centerX": 500, "centerY": 500, "startAngle": 0, "endAngle": 360}
        colr = {"c0": glyph(linear), "c1": glyph(radial), "c2": glyph(sweep)}
    fb.font["COLR"] = buildCOLR(colr, version=version)
    fb.save(path)


build("colr0.ttf", 0)
build("colr1.ttf", 1)
build("colr-hostile.ttf", 1, hostile=True)
if len(sys.argv) > 1:
    opts = subset.Options()
    opts.layout_features = ["*"]
    opts.notdef_outline = True
    font = subset.load_font(sys.argv[1], opts)
    s = subset.Subsetter(opts)
    # ❤, 🔥, 👨‍💻 (man, ZWJ, laptop), 🇻🇳, 👍🏽 (thumbs up, medium skin tone), VS16.
    s.populate(unicodes=[0x2764, 0x1F525, 0x1F468, 0x200D, 0x1F4BB, 0x1F1FB, 0x1F1F3, 0x1F44D, 0x1F3FD, 0xFE0F, 0x20])
    s.subset(font)
    subset.save_font(font, "emoji-cbdt.ttf", opts)
