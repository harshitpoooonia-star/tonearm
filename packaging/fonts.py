"""Makes the letters and symbols of the Windows app, in assets/type. The Mac app uses Apple's own, which Apple's licence
keeps to Apple's systems. Needs fonttools and brotli, and two unpacked npm packages:

    python3 packaging/fonts.py inter-ui@4.1.1/ @phosphor-icons/web@2.1.2/

Inter is under the SIL Open Font License, Phosphor under the MIT licence. Both texts are in assets/type.
"""
import json, shutil, sys
from fontTools import subset
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

inter, phosphor = sys.argv[1:]
out = "assets/type/"

# Latin, Greek, Cyrillic and signs. Titles in other scripts come from Windows' own fonts.
RANGES = [(0x20, 0x7E), (0xA0, 0x24F), (0x300, 0x36F), (0x370, 0x3FF), (0x400, 0x4FF), (0x1E00, 0x1EFF), (0x2000, 0x206F), (0x20A0, 0x20BF), (0x2100, 0x214F), (0x2190, 0x21FF), (0x2212, 0x2212)]
for weight in ["Regular", "SemiBold"]:
    f = TTFont(f"{inter}/web/Inter-{weight}.woff2")
    o = subset.Options(layout_features=["kern", "mark", "mkmk", "ccmp", "locl", "tnum", "calt"], hinting=False, name_IDs=[0, 1, 2, 3, 4, 5, 6, 13, 14])
    s = subset.Subsetter(o)
    s.populate(unicodes=[u for a, b in RANGES for u in range(a, b + 1)])
    s.subset(f)
    f.flavor = None
    f.save(f"{out}inter-{weight.lower()}.ttf")

# In the order of `Sym` in src/pages.rs. A star takes the outline, bold: the filled ones are boxes.
SYMBOLS = """play pause rewind fast-forward lamp image-square desktop gear-six x* minus* caret-left* caret-right* check*
vinyl-record note-pencil bookmark-simple hourglass-medium sun-horizon moon-stars quotes book-open calendar-blank clock arrow-counter-clockwise*
music-notes microphone-stage speaker-high trash plus* armchair text-t* shuffle* repeat* cassette-tape caret-up*""".split()
fonts = {s: TTFont(f"{phosphor}/src/{s}/Phosphor-{s.title()}.ttf") for s in ["fill", "bold"]}
codes = {s: {i["properties"]["name"].split(",")[0]: i["properties"]["code"] for i in json.load(open(f"{phosphor}/src/{s}/selection.json"))["icons"]} for s in fonts}
glyphs, metrics, cmap = {".notdef": TTGlyphPen(None).glyph()}, {".notdef": (1024, 0)}, {}
for i, name in enumerate(SYMBOLS):
    style = "bold" if name.endswith("*") else "fill"
    name = name.rstrip("*")
    f = fonts[style]
    g = f.getBestCmap()[codes[style][f"{name}-{style}"]]
    pen = TTGlyphPen(None)
    f.getGlyphSet()[g].draw(pen)
    glyphs[name], metrics[name], cmap[0xE000 + i] = pen.glyph(), (1024, 0), name
b = FontBuilder(1024, isTTF=True)
b.setupGlyphOrder(list(glyphs))
b.setupCharacterMap(cmap)
b.setupGlyf(glyphs)
b.setupHorizontalMetrics({n: (w, b.font["glyf"][n].xMin if b.font["glyf"][n].numberOfContours else 0) for n, (w, _) in metrics.items()})
b.setupHorizontalHeader(ascent=960, descent=-64)
b.setupNameTable({"familyName": "Tonearm Symbols", "styleName": "Regular", "copyright": "Copyright (c) 2020-2021 Phosphor Icons, MIT License"})
b.setupOS2(sTypoAscender=960, sTypoDescender=-64, usWinAscent=960, usWinDescent=64)
b.setupPost()
b.save(f"{out}symbols.ttf")
shutil.copy(f"{inter}/LICENSE.txt", f"{out}inter-license.txt")
shutil.copy(f"{phosphor}/LICENSE", f"{out}phosphor-license.txt")
