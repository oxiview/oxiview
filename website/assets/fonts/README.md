# Website font subsets

These variable TrueType files cover the website’s English and Simplified
Chinese content at weights 400–700. Load **Website Sans** for interface text
and **Website Mono** for code. Use Website Sans as the fallback for shortcut
symbols. Load **Website CJK** for Chinese text. The subsets cover the shipped
vocabulary. Arbitrary user input may require additional glyphs.

The Latin subsets use the repository's [Inter and JetBrains Mono originals](../../../examples/luminous-precision/fonts/README.md).
Website Sans keeps Inter’s variable optical sizes from 14 through 32.
The renderer uses the logical font size independently of the display scale. The CJK source is
[Noto Sans SC 2.004](https://github.com/google/fonts/blob/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf)
with SHA-256 `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da`.
The generator fills missing symbols from the existing Latin faces and
Luminous CJK using decomposed monochrome outlines. The renamed faces retain
their copyright notices. The SIL Open Font License texts accompany them
for [Inter](Inter-OFL.txt), [JetBrains Mono](JetBrainsMono-OFL.txt),
[Noto Sans SC](NotoSansSC-OFL.txt), [Noto Sans Symbols and Symbols 2](NotoSansSymbols2-OFL.txt)
and [Noto Emoji](NotoEmoji-OFL.txt).

Use Python 3 and FontTools 4.60.2 from the repository root. The first
command checks the committed fonts against sources and existing HTML.
The second regenerates the Latin UI subset from Inter. The last rebuilds
all three faces from local sources.

```sh
python3 -B website/scripts/fonts.py --scan website/dist
python3 -B website/scripts/fonts.py --sans
python3 -B website/scripts/fonts.py --source /path/to/NotoSansSC.ttf
```

Run `node --test website/scripts/images.test.mjs` for image transport and
manifest checks. `node website/scripts/images.browser.mjs` checks transparent
PNG and tall WebP decoding using an installed headless Chrome. Set `CHROME`
to select its executable.
