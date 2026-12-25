//! View builder for the right `#0B0C0F` solid obsidian project stage (`Spring launch`).

use super::StudioState;
use super::backdrop::ScenicBackdropPreset;
use super::styles::{avatar_badge_style, project_stage_style, share_pill_style, thumb_card_style};
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{NodeSemantics, PointerEventKind, SemanticRole, View, node, text};
use oxiview_platform::PointerButton;
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position,
    Style,
};
use std::{cell::RefCell, rc::Rc};

pub(super) fn build_project_stage(
    palette: LuminousPalette,
    state: Rc<RefCell<StudioState>>,
) -> View {
    let top_bar = build_stage_top_bar();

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
            "Spring launch",
            luminous_text_style(
                LuminousTypeRole::SectionTitle,
                Color::from_rgba8(0xF8, 0xFA, 0xFC, 0xFF),
            ),
        ))
        .child(text(
            "Motion · 12 shots · Due Dec 28",
            luminous_text_style(
                LuminousTypeRole::Body,
                Color::from_rgba8(0x9C, 0xA3, 0xAF, 0xFF),
            ),
        ));

    let hero_mount = Rc::clone(&state);
    let hero_card = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Image,
            "Selected hero shot",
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
        .on_mount(move |id| {
            if let Ok(mut guard) = hero_mount.try_borrow_mut() {
                guard.hero_shot_node = Some(id);
            }
        });

    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Spring launch project stage",
        ))
        .style(project_stage_style())
        .child(top_bar)
        .child(heading)
        .child(hero_card)
        .child(build_progress_section())
        .child(build_shots_strip(palette, state))
}

fn build_stage_top_bar() -> View {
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

    let share = node()
        .semantics(NodeSemantics::new(SemanticRole::Button, "Share project"))
        .style(share_pill_style())
        .child(text(
            "Share project",
            luminous_text_style(
                LuminousTypeRole::ControlLabel,
                Color::from_rgba8(0xF3, 0xF4, 0xF6, 0xFF),
            ),
        ));

    let right = node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(12.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(avatars)
        .child(share);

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
        .child(text(
            "Projects  /  Spring launch",
            luminous_text_style(
                LuminousTypeRole::ControlLabel,
                Color::from_rgba8(0x9C, 0xA3, 0xAF, 0xFF),
            ),
        ))
        .child(right)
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

fn build_progress_section() -> View {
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
            "Progress",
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
        let click_ref = Rc::clone(&state);
        let thumb = node()
            .semantics(NodeSemantics::new(
                SemanticRole::Button,
                preset.shot_title(),
            ))
            .style(thumb_card_style(idx == 0, palette.iris))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                    guard.thumb_nodes[idx] = Some(id);
                }
            })
            .on_pointer(move |ev, _tree, cmds| {
                if matches!(ev.kind, PointerEventKind::Down)
                    && ev.button == Some(PointerButton::Primary)
                    && let Ok(mut guard) = click_ref.try_borrow_mut()
                {
                    guard.preset = preset;
                    guard.backdrop_dirty = true;
                    if let Some(root) = guard.root_node {
                        cmds.update(root, move |tree| tree.wake_animation_driver(root));
                    }
                }
            });
        strip = strip.child(thumb);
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
            "Shots",
            luminous_text_style(
                LuminousTypeRole::ControlLabel,
                Color::from_rgba8(0xD1, 0xD5, 0xDB, 0xFF),
            ),
        ))
        .child(strip)
}
