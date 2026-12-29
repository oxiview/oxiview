# Luminous Precision typefaces

The showcase bundles three fonts for local registration with `TextSystem`. Rendering the shipped labels requires no system font installation or font download. Inter and JetBrains Mono are unmodified variable fonts. All three files are distributed under the SIL Open Font License 1.1.

| Asset | Source | License |
| --- | --- | --- |
| [Inter.ttf](Inter.ttf) | [Inter, optical size and weight axes](https://github.com/google/fonts/tree/main/ofl/inter) | [Inter](Inter-OFL.txt) |
| [JetBrainsMono.ttf](JetBrainsMono.ttf) | [JetBrains Mono, weight axis](https://github.com/google/fonts/tree/main/ofl/jetbrainsmono) | [JetBrains Mono](JetBrainsMono-OFL.txt) |
| [LuminousCJK.ttf](LuminousCJK.ttf) | [Noto Sans SC](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosanssc), [Noto Sans Symbols](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosanssymbols), [Noto Sans Symbols 2](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notosanssymbols2) and [Noto Emoji](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notoemoji) | [SC](NotoSansSC-OFL.txt), [both Symbols families](NotoSansSymbols2-OFL.txt), [Emoji](NotoEmoji-OFL.txt) |

## Luminous CJK subset

FontTools 4.60.2 produced the renamed **Luminous CJK** family from Noto Sans SC 2.004. The subset keeps weights 400–700 with a default of 400. It includes 482 Han characters, CJK punctuation, fullwidth forms and selected symbols. Eleven additional monochrome outlines from the two Symbols families and Noto Emoji were decomposed and scaled to the base font's 1,000-unit em. Their copyright notices are preserved in the font. The two Symbols licenses are byte-identical.

The subset contains 635 Unicode mappings and occupies 249,300 bytes. Its SHA-256 is `eb6db438c5b77e36480327018716b6ad030f6d19aeabb5c2994d4969a3ce9613`.

The character list covers the showcase and component library strings, plus a small set of editing and search terms. Arbitrary user input can require a larger fallback font. When adding labels, check both stacks from [the palette](../../../crates/oxiview-luminous/src/palette.rs) against the updated strings with `TextSystem::without_system_fonts()` and the three files above. At weights 400, 500, 600 and 700, `TextLayout::missing_glyph_count()` should be zero. The separate single-font geometry test still uses its isolated Noto Sans fixture.
