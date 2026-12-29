"""Build the website's OFL font subsets or check the committed fonts without a network."""

import argparse
from hashlib import sha256
from pathlib import Path

from fontTools import subset
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

SITE = Path(__file__).resolve().parents[1]
SOURCE = SITE.parent / "examples/luminous-precision/fonts"
TARGET = SITE / "assets/fonts"
SC_HASH = "a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da"
SHORTCUTS = "⌘↑↓←→↵⏎⇧⌥⌃⌫⎋↗↔⇥↩⌘"
SYMBOLS = SHORTCUTS + "☀★☆✓✕●◎◇■□▶•✦⚡⤢⇄·…—–−×÷©®™®"
# Keep common status and search text available before dynamic pages are generated.
EXTRA = "简体中文英文切换语言输入法键盘焦点搜索清除筛选关键词界面窗口滚动关闭面板图像加载中已取消成功失败网络异常请稍后重试重新复制到剪贴板不支持设备浏览器返回首页上一页下一页缺少字形权限拒绝未找到结果内容字体文件版本无效超出大小限制可用播放暂停恢复断开连接离线初始化静态预览全站导航示例组件库代码主题深浅色运行文档设计系统显示隐藏更多暂无数据下载大小本地资源就绪错过下一帧"


def repertoire(extra):
    files = [f for directory in ("content", "src", "web", "app", "runtime/src") for f in (SITE / directory).rglob("*")
             if f.suffix in {".rs", ".js", ".mjs", ".css", ".html", ".json", ".toml"}]
    for path in extra:
        files.extend(path.rglob("*.html") if path.is_dir() else [path])
    text = EXTRA + SYMBOLS + "".join(f.read_text() for f in files)
    return {ord(c) for c in text if c.isprintable()} | set(range(32, 127))


def copy_symbol(font, source, code):
    # Flatten composites before transferring a static outline between units per em.
    src = source.getBestCmap()[code]
    dest = f"uni{code:04X}"
    scale = font["head"].unitsPerEm / source["head"].unitsPerEm
    glyphs = source.getGlyphSet(location={"wght": 400})
    recording = DecomposingRecordingPen(glyphs)
    glyphs[src].draw(recording)
    pen = TTGlyphPen(None)
    recording.replay(TransformPen(pen, (scale, 0, 0, scale, 0, 0)))
    font["glyf"][dest] = pen.glyph()
    font["hmtx"][dest] = tuple(round(scale * n) for n in source["hmtx"][src])
    font["gvar"].variations[dest] = []
    for table in font["cmap"].tables:
        if table.isUnicode() and table.format in (4, 12) and (code <= 65535 or table.format == 12):
            table.cmap[code] = dest


def build(path, family, wanted, donors):
    font = TTFont(path, recalcTimestamp=False)
    options = subset.Options()
    options.name_IDs = ["*"]
    options.layout_features = ["*"]
    select = subset.Subsetter(options=options)
    select.populate(unicodes=wanted)
    select.subset(font)
    axes = {"wght": (400, 400, 700)}
    instantiateVariableFont(font, axes, inplace=True)
    # GVAR carries phantom-point deltas for the retained glyph advances.
    if donors:
        for tag in ("HVAR", "VVAR", "vmtx", "vhea"):
            if tag in font:
                del font[tag]
    names = font["name"]
    notices = [names.getDebugName(0)]
    for donor in donors:
        for cp in sorted((wanted - font.getBestCmap().keys()) & donor.getBestCmap().keys()):
            copy_symbol(font, donor, cp)
            if donor["name"].getDebugName(0) not in notices:
                notices.append(donor["name"].getDebugName(0))
    stem = family.replace(" ", "")
    for index, value in {
        0: "\n".join(notices), 1: family, 2: "Regular", 3: stem + "-Regular",
        4: family, 6: stem + "-Regular", 16: family, 17: "Regular", 25: stem,
    }.items():
        names.removeNames(nameID=index)
        names.setName(value, index, 3, 1, 1033)
    font["OS/2"].usWeightClass = 400
    font.save(TARGET / (stem + ".ttf"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="Regenerate with this pinned Noto Sans SC file")
    parser.add_argument("--sans", action="store_true", help="Rebuild only the Latin UI subset from the bundled Inter face")
    parser.add_argument("--scan", type=Path, action="append", default=[], help="Additional file or HTML output tree")
    args = parser.parse_args()
    chars = repertoire(args.scan)
    if args.source or args.sans:
        if args.source and sha256(args.source.read_bytes()).hexdigest() != SC_HASH:
            raise SystemExit("The Noto Sans SC file does not match the pinned revision.")
        inter = TTFont(SOURCE / "Inter.ttf")
        mono = TTFont(SOURCE / "JetBrainsMono.ttf")
        luminous = TTFont(SOURCE / "LuminousCJK.ttf")
        latin = {c for c in chars if c < 0x3000} | set(range(160, 256))
        build(SOURCE / "Inter.ttf", "Website Sans", latin, [mono, luminous])
    if args.source:
        build(SOURCE / "JetBrainsMono.ttf", "Website Mono", latin, [])
        build(args.source, "Website CJK", chars | luminous.getBestCmap().keys(), [inter, mono, luminous])
    found = set()
    for family in ("Website Sans", "Website Mono", "Website CJK"):
        path = TARGET / (family.replace(" ", "") + ".ttf")
        f = TTFont(path)
        cmap = f.getBestCmap()
        assert f["name"].getDebugName(1) == family
        if family == "Website Sans":
            assert any(a.axisTag == "opsz" and a.minValue <= 14 and a.maxValue >= 32 for a in f["fvar"].axes)
        if family != "Website Mono":
            assert all(ord(c) in cmap for c in SHORTCUTS)
        assert any(a.axisTag == "wght" and a.minValue <= 400 and a.maxValue >= 700 for a in f["fvar"].axes)
        for weight in (400, 500, 600, 700):
            face = f.getGlyphSet(location={"wght": weight})
            for glyph in cmap.values():
                assert glyph in face
        found.update(cmap)
        print(f"{family}: {len(cmap)} mappings, {path.stat().st_size} bytes")
    table = TARGET / "coverage.txt"
    coverage = "".join(chr(c) for c in sorted(found) if chr(c).isprintable())
    if args.source:
        table.write_text(coverage, encoding="utf-8")
    if table.read_text(encoding="utf-8") != coverage:
        raise SystemExit("Regenerate coverage.txt with the pinned fonts.")
    missing = chars - found
    if missing:
        raise SystemExit("Missing glyphs: " + "".join(map(chr, sorted(missing))))
    print(f"Covered {len(chars)} distinct printable characters")


if __name__ == "__main__":
    main()
