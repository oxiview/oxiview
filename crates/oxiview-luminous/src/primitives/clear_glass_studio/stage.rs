//! View builder for the right `#0B0C0F` solid obsidian project stage (`Spring launch`).

use super::StudioState;
use super::backdrop::ScenicBackdropPreset;
use super::styles::{avatar_badge_style, project_stage_style, thumb_card_style};
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{NodeSemantics, SemanticRole, View, node, text};

use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position,
    Style,
};
use std::{cell::RefCell, rc::Rc};

pub(super) fn build_project_stage(
    palette: LuminousPalette,
    state: Rc<RefCell<StudioState>>,
) -> View {
    let lang = state.borrow().lang;
    let top_bar = build_stage_top_bar(Rc::clone(&state));

    let heading = node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                row_gap: Length::Points(4.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            lang.text("Spring launch", "春季发布"),
            luminous_text_style(
                LuminousTypeRole::SectionTitle,
                Color::from_rgba8(0xF8, 0xFA, 0xFC, 0xFF),
            ),
        ))
        .child(text(
            lang.text(
                "Motion · 12 shots · Due Dec 28",
                "动效 · 12 个镜头 · 12 月 28 日截止",
            ),
            luminous_text_style(
                LuminousTypeRole::Body,
                Color::from_rgba8(0x9C, 0xA3, 0xAF, 0xFF),
            ),
        ));

    let hero_mount = Rc::clone(&state);
    let hero_card = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Image,
            lang.text("Selected hero shot", "当前主镜头"),
        ))
        .style(Style {
            background: Color::from_rgba8(0x14, 0x17, 0x20, 0xFF),
            border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x1A),
            border_radii: CornerRadii::uniform(14.0),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                position: Position::Relative,
                width: Length::Percent(1.0),
                height: Length::Points(216.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(
            node()
                .repaint_boundary()
                .style(super::styles::backdrop_layer_style())
                .on_mount(move |id| {
                    if let Ok(mut guard) = hero_mount.try_borrow_mut() {
                        guard.hero_shot_node = Some(id);
                    }
                }),
        );

    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            lang.text("Spring launch project stage", "春季发布项目画布"),
        ))
        .style(project_stage_style())
        .child(top_bar)
        .child(heading)
        .child(hero_card)
        .child(build_progress_section(lang))
        .child(build_shots_strip(palette, state))
}

fn build_stage_top_bar(state: Rc<RefCell<StudioState>>) -> View {
    let avatars = node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(avatar_badge(
            "M",
            Color::from_rgba8(0xF9, 0x73, 0x16, 0xFF),
            false,
        ))
        .child(avatar_badge(
            "L",
            Color::from_rgba8(0x38, 0xBD, 0xF8, 0xFF),
            true,
        ))
        .child(avatar_badge(
            "A",
            Color::from_rgba8(0xA7, 0x8B, 0xFA, 0xFF),
            true,
        ));

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(breadcrumbs(state))
        .child(avatars)
}

fn breadcrumbs(state: Rc<RefCell<StudioState>>) -> View {
    let active = state.borrow().active_nav;
    let lang = state.borrow().lang;
    let labels = super::styles::nav_items(lang)
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let mount = Rc::clone(&state);
            text(
                format!("{name}  /  {}", lang.text("Spring launch", "春季发布")),
                luminous_text_style(
                    LuminousTypeRole::ControlLabel,
                    Color::from_rgba8(0x9C, 0xA3, 0xAF, 255),
                ),
            )
            .style(super::styles::label_layer(index == active))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount.try_borrow_mut() {
                    guard.breadcrumbs[index] = Some(id);
                }
            })
        });
    node()
        .style(Style {
            layout: LayoutStyle {
                display: oxiview_style::Display::Grid,
                ..Default::default()
            },
            ..Default::default()
        })
        .children(labels)
}

fn avatar_badge(letter: &'static str, bg: Color, overlap: bool) -> View {
    node().style(avatar_badge_style(bg, overlap)).child(text(
        letter,
        luminous_text_style(
            LuminousTypeRole::Keycap,
            Color::from_rgba8(0x0B, 0x0C, 0x0F, 0xFF),
        ),
    ))
}

fn build_progress_section(lang: crate::LuminousLanguage) -> View {
    let header = node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            lang.text("Progress", "进度"),
            luminous_text_style(
                LuminousTypeRole::ControlLabel,
                Color::from_rgba8(0xD1, 0xD5, 0xDB, 0xFF),
            ),
        ))
        .child(text(
            "68%",
            luminous_text_style(
                LuminousTypeRole::MonoMeta,
                Color::from_rgba8(0x93, 0xC5, 0xFD, 0xFF),
            ),
        ));

    let fill = node().style(Style {
        background: Color::from_rgba8(0x63, 0x66, 0xF1, 0xFF),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        border_radii: CornerRadii::uniform(4.0),
        layout: LayoutStyle {
            width: Length::Percent(0.68),
            height: Length::Points(6.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    });

    let track = node()
        .style(Style {
            background: Color::from_rgba8(0x1E, 0x22, 0x2E, 0xFF),
            border_color: Color::from_rgba8(0, 0, 0, 0),
            border_radii: CornerRadii::uniform(4.0),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                width: Length::Percent(1.0),
                height: Length::Points(6.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(fill);

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(header)
        .child(track)
}

fn build_shots_strip(palette: LuminousPalette, state: Rc<RefCell<StudioState>>) -> View {
    let lang = state.borrow().lang;
    let selected = state.borrow().preset;
    let mut strip = node().style(Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            width: Length::Percent(1.0),
            column_gap: Length::Points(10.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    });

    for preset in ScenicBackdropPreset::ALL {
        let idx = preset.index();
        let mount_ref = Rc::clone(&state);

        let thumb = node()
            .semantics(NodeSemantics::new(
                SemanticRole::Button,
                preset.localized_shot_title(lang),
            ))
            .style(thumb_card_style(preset == selected, palette.iris))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                    guard.thumb_nodes[idx] = Some(id);
                }
            });
        strip = strip.child(super::preset_action(thumb, &state, preset));
    }

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            lang.text("Shots", "镜头"),
            luminous_text_style(
                LuminousTypeRole::ControlLabel,
                Color::from_rgba8(0xD1, 0xD5, 0xDB, 0xFF),
            ),
        ))
        .child(strip)
}
