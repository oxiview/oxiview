//! Semantic swatches, material samples and the complete vector icon catalog.
use crate::{app::Studio, art, i18n::Locale, ui::*};
use oxiview::style::{Edges, LayoutPatch, StylePatch};
use oxiview::{
    Color, CornerRadii, Icon, IconName, IconTone, SegmentOption, Segmented, Select, SelectOption,
    node,
};

type Token = (
    &'static str,
    fn(LinearPalette) -> Color,
    fn(LinearPalette) -> Color,
    &'static str,
);
const TOKENS: [Token; 27] = [
    ("canvas", |p| p.canvas, |p| p.text_primary, "text_primary"),
    ("base", |p| p.base, |p| p.text_primary, "text_primary"),
    (
        "elevated",
        |p| p.elevated,
        |p| p.text_primary,
        "text_primary",
    ),
    (
        "container",
        |p| p.container,
        |p| p.text_primary,
        "text_primary",
    ),
    (
        "container_high",
        |p| p.container_high,
        |p| p.text_primary,
        "text_primary",
    ),
    (
        "border_subtle",
        |p| p.border_subtle,
        |p| p.text_primary,
        "text_primary",
    ),
    (
        "border_strong",
        |p| p.border_strong,
        |p| p.text_primary,
        "text_primary",
    ),
    (
        "text_primary",
        |p| p.text_primary,
        |p| p.elevated,
        "elevated",
    ),
    (
        "text_secondary",
        |p| p.text_secondary,
        |p| p.elevated,
        "elevated",
    ),
    ("text_muted", |p| p.text_muted, |p| p.elevated, "elevated"),
    ("accent", |p| p.accent, |p| p.on_accent, "on_accent"),
    (
        "accent_hover",
        |p| p.accent_hover,
        |p| p.on_accent,
        "on_accent",
    ),
    (
        "accent_pressed",
        |p| p.accent_pressed,
        |p| p.on_accent,
        "on_accent",
    ),
    ("on_accent", |p| p.on_accent, |p| p.accent, "accent"),
    (
        "accent_container",
        |p| p.accent_container,
        |p| p.text_primary,
        "text_primary",
    ),
    ("focus_ring", |p| p.focus_ring, |p| p.base, "base"),
    ("error", |p| p.error, |p| p.error_bg, "error_bg"),
    ("error_bg", |p| p.error_bg, |p| p.error, "error"),
    ("warning_border", |p| p.warning_border, |p| p.base, "base"),
    (
        "warning_bg",
        |p| p.warning_bg,
        |p| p.warning_text,
        "warning_text",
    ),
    (
        "warning_text",
        |p| p.warning_text,
        |p| p.warning_bg,
        "warning_bg",
    ),
    (
        "diff_add_bg",
        |p| p.diff_add_bg,
        |p| p.diff_add_text,
        "diff_add_text",
    ),
    ("diff_add_accent", |p| p.diff_add_accent, |p| p.base, "base"),
    (
        "diff_add_text",
        |p| p.diff_add_text,
        |p| p.diff_add_bg,
        "diff_add_bg",
    ),
    (
        "diff_del_bg",
        |p| p.diff_del_bg,
        |p| p.diff_del_text,
        "diff_del_text",
    ),
    ("diff_del_accent", |p| p.diff_del_accent, |p| p.base, "base"),
    (
        "diff_del_text",
        |p| p.diff_del_text,
        |p| p.diff_del_bg,
        "diff_del_bg",
    ),
];

fn hex(c: Color) -> String {
    let [r, g, b, _] = c.to_srgb().map(|x| (x * 255.).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn contrast(a: Color, b: Color) -> f32 {
    let l = |color: Color| {
        let [r, g, b, _] = color.to_linear();
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    let (a, b) = (l(a), l(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub(super) fn colors(s: &Studio, l: Locale) -> Ui {
    let model = s.clone();
    let mode = s.appearance;
    Ok(col(18.)
        .child(title(
            l.tr("Color & Contrast", "色彩与对比度"),
            l.tr(
                "Inspect the 27 semantic roles. Select a swatch to copy its token.",
                "检视 27 个明暗双模式语义色令牌与 WCAG 对比度，点击任意色卡即可复制令牌名。",
            ),
        ))
        .child(changing(
            move || mode.get(),
            move |index| {
                let p = LinearPalette::for_dark(index == 1);
                let mut body = col(18.);
                for ((en_g, zh_g), range) in [
                    (("Surfaces & Borders", "背景层级与边框"), 0..7),
                    (("Text & Ink", "文本与笔墨层级"), 7..10),
                    (("Accent & Focus", "强调色与焦点环"), 10..16),
                    (("Status & Diff", "语义状态与差异对比"), 16..27),
                ] {
                    let cards = TOKENS[range].iter().map(|&(n, get, pair, paired)| {
                        let c = get(p);
                        let model = model.clone();
                        let value = format!("@{n}");
                        let receipt = match l {
                            Locale::En => format!("Copied {value} ({})", hex(c)),
                            Locale::Zh => format!("已复制 {value} ({})", hex(c)),
                        };
                        let face = col(5.)
                            .w(211.)
                            .pad(9., 11.)
                            .theme_type("card")
                            .border()
                            .child(node().h(31.).style_patch(StylePatch {
                                layout: LayoutPatch::new().border_width(Edges::all(1.)),
                                background: Some(c),
                                border_color: Some(p.border_subtle),
                                border_radii: Some(CornerRadii::uniform(4.)),
                                ..Default::default()
                            }))
                            .child(label(&value, TypeRole::CodeMd))
                            .child(
                                label(
                                    &format!(
                                        "L {}    D {}",
                                        hex(get(LinearPalette::light())),
                                        hex(get(LinearPalette::dark()))
                                    ),
                                    TypeRole::CaptionXs,
                                )
                                .theme_type("secondary"),
                            )
                            .child(
                                label(
                                    &format!("{:.2}:1 with @{paired}", contrast(c, pair(p))),
                                    TypeRole::CaptionXs,
                                )
                                .theme_type("secondary"),
                            );
                        action(face, n, move || model.copy(value.clone(), receipt.clone()))
                    });
                    body = body.child(
                        col(10.)
                            .child(heading(l.tr(en_g, zh_g)))
                            .child(wall(10.).children(cards)),
                    );
                }
                Ok(body)
            },
        )))
}

pub(super) fn materials(s: &Studio, l: Locale) -> Ui {
    let samples = row(12.).children([4., 6., 8., 10., 12.].into_iter().map(|r| {
        col(8.)
            .grow()
            .child(node().h(48.).theme_type("badge").style_patch(StylePatch {
                border_radii: Some(CornerRadii::uniform(r)),
                ..Default::default()
            }))
            .child(label(&format!("{r} pt"), TypeRole::TabularSm))
    }));
    let intro = title(
        l.tr("Elevation, Blur & Motion", "层级、模糊与动效"),
        l.tr(
            "Inspect shape, depth and optical separation at native scale.",
            "在原生渲染分辨率下检视圆角梯度、多向渐变画笔、背景毛玻璃模糊与双层阴影。",
        ),
    );
    let captions = row(16.).children(
        [
            l.tr("Linear", "线性渐变"),
            l.tr("Radial", "径向渐变"),
            l.tr("Sweep", "角度扫描渐变"),
            l.tr("Frosted glass / 12 pt", "毛玻璃模糊 / 12 pt"),
        ]
        .map(|s| label(s, TypeRole::LabelSm).w(118.)),
    );
    let brushes = panel()
        .style_patch(StylePatch {
            overflow: Some(oxiview::style::Overflow::Clip),
            ..Default::default()
        })
        .child(heading(l.tr(
            "Gradient brushes and backdrop blur",
            "渐变画刷与背景模糊材质",
        )))
        .child(art::materials(s.appearance)?)
        .child(captions);
    let surface = col(8.)
        .theme_type("glass")
        .pad(16., 20.)
        .border()
        .child(label(
            l.tr("Elevated surface", "悬浮抬升面板"),
            TypeRole::TitleSm,
        ))
        .child(note(l.tr(
            "Outer penumbra and inset highlight",
            "柔和外阴影叠加顶部 1 pt 内高光描边",
        )));
    let shadow = panel()
        .child(heading(l.tr("Layered shadow", "复合阴影层级")))
        .child(row(16.).pad(10., 6.).child(surface));
    Ok(col(18.).children([
        intro,
        panel()
            .child(heading(l.tr("Corner radii", "圆角阶梯规格")))
            .child(samples),
        brushes,
        shadow,
    ]))
}

pub(crate) const ICONS: [IconName; 26] = {
    use IconName::*;
    [
        Search,
        Check,
        Minus,
        Plus,
        Close,
        AlertCircle,
        AlertTriangle,
        Info,
        ChevronLeft,
        ChevronRight,
        ChevronUp,
        ChevronDown,
        ArrowLeft,
        ArrowRight,
        ArrowUp,
        ArrowDown,
        Folder,
        File,
        Copy,
        Clipboard,
        Sliders,
        Command,
        Sparkles,
        ExternalLink,
        MoreHorizontal,
        Eye,
    ]
};

pub(super) fn icons(s: &Studio, l: Locale) -> Ui {
    let size = state(16usize)?;
    let tone = state(IconTone::Secondary)?;
    let sizes = Segmented::from_options(
        size,
        [14, 16, 20, 24]
            .map(|n| SegmentOption::new(n, format!("{n} pt")))
            .into(),
    )
    .selection_view("Icon size", font(TypeRole::LabelSm))?
    .w(248.);
    let tones = Select::new(
        tone,
        [
            IconTone::Primary,
            IconTone::Secondary,
            IconTone::Muted,
            IconTone::Accent,
            IconTone::Warning,
            IconTone::Error,
            IconTone::OnAccent,
        ]
        .map(|t| SelectOption::new(t, format!("{t:?}")))
        .into(),
    )
    .label(l.tr("Ink tone", "语义着色"))
    .view();
    let model = s.clone();
    let grid = changing(
        move || Ok((size.get()?, tone.get()?)),
        move |(size, tone)| {
            Ok(wall(10.).children(ICONS.map(|name| {
                let model = model.clone();
                let id = format!("IconName::{name:?}");
                let receipt = match l {
                    Locale::En => format!("Copied {id}"),
                    Locale::Zh => format!("已复制 {id}"),
                };
                let face = col(8.)
                    .w(132.)
                    .pad(12., 12.)
                    .border()
                    .theme_type("card")
                    .child(
                        row(0.)
                            .h(26.)
                            .theme_type(if tone == IconTone::OnAccent {
                                "mark"
                            } else {
                                "empty"
                            })
                            .child(Icon::new(name).size(size as f64).tone(tone).view()),
                    )
                    .child(label(&format!("{name:?}"), TypeRole::LabelSm));
                action(face, &format!("{name:?}"), move || {
                    model.copy(id.clone(), receipt.clone());
                })
            })))
        },
    );
    Ok(col(18.)
        .child(title(
            l.tr("Icons", "图标库"),
            l.tr(
                "Explore 26 pixel-aligned centerlines. Select an icon to copy its Rust name.",
                "浏览 26 枚像素对齐矢量图标，支持四档尺寸与语义色切换，点击即可复制枚举名。",
            ),
        ))
        .child(row(16.).child(sizes).child(tones))
        .child(grid))
}
