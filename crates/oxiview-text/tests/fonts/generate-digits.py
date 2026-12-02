# SPDX-License-Identifier: MIT OR Apache-2.0
"""Generate the proportional-digit shaping fixture using FontTools 4.60.2."""

from pathlib import Path

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen


def main():
    widths = {".notdef": 600, "zero": 600, "one": 300, "one.tabular": 600}
    builder = FontBuilder(1000, isTTF=True)
    builder.setupGlyphOrder(list(widths))
    builder.setupCharacterMap({ord("0"): "zero", ord("1"): "one"})
    # These tests measure advances only.
    builder.setupGlyf({name: TTGlyphPen(None).glyph() for name in widths})
    builder.setupHorizontalMetrics({name: (width, 0) for name, width in widths.items()})
    builder.setupHorizontalHeader(ascent=800, descent=-200)
    builder.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
    builder.setupNameTable(dict(familyName="Oxiview Digit Fixture", styleName="Regular"))
    builder.setupPost()
    builder.setupMaxp()
    addOpenTypeFeaturesFromString(builder.font, "feature tnum { sub one by one.tabular; } tnum;")
    builder.font["head"].created = builder.font["head"].modified = 2082844800
    builder.font.recalcTimestamp = False
    builder.save(Path(__file__).with_name("OxiviewDigitFixture.ttf"))


if __name__ == "__main__":
    main()
