# Markdown test fonts

[English](README.md)

`EditingFixture.otf` is a renamed subset of Noto Sans CJK SC Regular for the Chinese text in the deterministic CPU snapshots. It retains the original copyright metadata and the SIL Open Font License. FontTools 4.60.2 retained the glyphs for 山间书屋林笔记中文输入候选. The family and PostScript names identify the subset as Oxiview Editing Fixture. [Upstream font](https://github.com/notofonts/noto-cjk/blob/main/Sans/OTF/SimplifiedChinese/NotoSansCJKsc-Regular.otf) · [License](OFL.txt)

`CodeFixture.ttf` is a renamed subset of JetBrains Mono Regular v2.304 for ASCII Markdown, code samples, and the line and column readout. FontTools 4.60.2 retained U+0020–007E, U+00A0, U+00E9, and U+2022, and the `calt`, `ccmp`, `kern`, `liga`, `locl`, `mark`, `mkmk`, and `tnum` OpenType features. The family is Oxiview Code Fixture. [Upstream font](https://github.com/JetBrains/JetBrainsMono/blob/v2.304/fonts/ttf/JetBrainsMono-Regular.ttf) · [License](JetBrainsMono-OFL.txt)

The CPU snapshot registers both subsets alongside the text crate's pinned Noto Sans and Noto Sans Arabic. The fixtures use explicit fallback stacks with system font discovery disabled. The native application uses the Linear Precision families and the platform font database.
