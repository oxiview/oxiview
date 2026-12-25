//! View builders for the Tier 1 smoked-glass icon rail and Tier 2 workspace glass sidebar.

use super::StudioState;
use super::backdrop::ScenicBackdropPreset;
use super::styles::{
    CLEAR_BLUR_SIGMA, FROSTED_BLUR_SIGMA, NAV_ITEMS, RAIL_ICONS, icon_rail_style, nav_row_style,
    porcelain_pill_fg, rail_brand_tile_style, rail_icon_style, search_pill_style, sidebar_style,
};
use crate::controls::{LuminousKeycap, SquishSwitch};
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, PointerCursor};
use oxiview_core::{NodeSemantics, PointerEventKind, SemanticRole, View, node, text};
use oxiview_platform::PointerButton;
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Position, Style,
};
use oxiview_widgets::Slider;
use std::{cell::RefCell, rc::Rc};

pub(super) fn build_icon_rail(state: Rc<RefCell<StudioState>>) -> View {
    let brand = node().style(rail_brand_tile_style()).child(text(
        "O",
        luminous_text_style(LuminousTypeRole::CardTitle, porcelain_pill_fg()),
    ));

    let mut top_stack = node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                align_items: Alignment::Center,
                row_gap: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(brand);

    for (idx, &(glyph, label, has_dot)) in RAIL_ICONS.iter().enumerate() {
        let mut icon = node()
            .semantics(NodeSemantics::new(SemanticRole::Button, label))
            .style(rail_icon_style(idx == 1))
            .child(text(
                glyph,
                luminous_text_style(
                    LuminousTypeRole::CardTitle,
                    if idx == 1 {
                        Color::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF)
                    } else {
                        Color::from_rgba8(0xE2, 0xE8, 0xF0, 0xB8)
                    },
                ),
            ));
        if has_dot {
            icon = icon.child(alert_indicator_dot());
        }
        top_stack = top_stack.child(icon);
    }

    let settings = node()
        .semantics(NodeSemantics::new(SemanticRole::Button, "Settings"))
        .style(rail_icon_style(false))
        .child(text(
            "⚙",
            luminous_text_style(
                LuminousTypeRole::CardTitle,
                Color::from_rgba8(0xE2, 0xE8, 0xF0, 0xB8),
            ),
        ));

    let mount_ref = Rc::clone(&state);
    node()
        .semantics(NodeSemantics::new(SemanticRole::Region, "Icon rail"))
        .style(icon_rail_style(FROSTED_BLUR_SIGMA, 0.0, 0.0))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                guard.icon_rail_node = Some(id);
            }
        })
        .child(top_stack)
        .child(settings)
}

fn alert_indicator_dot() -> View {
    node().style(Style {
        hit_test: false,
        background: Color::from_rgba8(0xF9, 0x73, 0x16, 0xFF),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        border_radii: CornerRadii::uniform(3.5),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(7.0),
            height: Length::Points(7.0),
            inset: Edges {
                top: Length::Points(6.0),
                right: Length::Points(6.0),
                left: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    })
}

pub(super) fn build_glass_sidebar(
    palette: LuminousPalette,
    state: Rc<RefCell<StudioState>>,
) -> View {
    let (clear_sig, focus_sig, blur_sig, pan_sig, active_nav) = {
        let g = state.borrow();
        (
            g.clear_glass,
            g.focus_mode,
            g.blur_slider,
            g.pan_slider,
            g.active_nav,
        )
    };

    let search = node()
        .style(search_pill_style())
        .child(text(
            "Search",
            luminous_text_style(
                LuminousTypeRole::ControlLabel,
                Color::from_rgba8(0xE5, 0xE7, 0xEB, 0xA8),
            ),
        ))
        .child(LuminousKeycap::new(palette, "⌘K").view());

    let mut nav_list = node().style(Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            width: Length::Percent(1.0),
            row_gap: Length::Points(3.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    });
    for (idx, &label) in NAV_ITEMS.iter().enumerate() {
        nav_list = nav_list.child(build_nav_item(
            Rc::clone(&state),
            idx,
            label,
            idx == active_nav,
        ));
    }

    let top_group = node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                row_gap: Length::Points(10.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(search)
        .child(text(
            "Studio",
            luminous_text_style(
                LuminousTypeRole::CardTitle,
                Color::from_rgba8(0xF8, 0xFA, 0xFC, 0xFF),
            ),
        ))
        .child(text(
            "WORKSPACE",
            luminous_text_style(
                LuminousTypeRole::Keycap,
                Color::from_rgba8(0xD1, 0xD5, 0xDB, 0xA8),
            ),
        ))
        .child(nav_list)
        .child(text(
            "PREFERENCES",
            luminous_text_style(
                LuminousTypeRole::Keycap,
                Color::from_rgba8(0xD1, 0xD5, 0xDB, 0xA8),
            ),
        ))
        .child(preference_toggle_row(
            "Clear glass",
            SquishSwitch::new(palette, "Clear glass", clear_sig).view(),
        ))
        .child(preference_toggle_row(
            "Focus mode",
            SquishSwitch::new(palette, "Focus mode", focus_sig).view(),
        ));

    let bottom_controls = build_glass_controls(Rc::clone(&state), blur_sig, pan_sig);
    let mount_ref = Rc::clone(&state);

    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Workspace glass sidebar",
        ))
        .style(sidebar_style(FROSTED_BLUR_SIGMA, 0.58, 0.0, 0.0))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                guard.sidebar_node = Some(id);
            }
        })
        .child(top_group)
        .child(bottom_controls)
}

fn build_nav_item(
    state: Rc<RefCell<StudioState>>,
    index: usize,
    label: &'static str,
    active: bool,
) -> View {
    let label_color = if active {
        porcelain_pill_fg()
    } else {
        Color::from_rgba8(0xF3, 0xF4, 0xF6, 0xE6)
    };
    let label_mount = Rc::clone(&state);
    let text_view = text(
        label,
        luminous_text_style(LuminousTypeRole::ControlLabel, label_color),
    )
    .on_mount(move |id| {
        if let Ok(mut guard) = label_mount.try_borrow_mut() {
            guard.nav_label_nodes[index] = Some(id);
        }
    });

    let trailing = build_nav_trailing(index, active);
    let mount_ref = Rc::clone(&state);
    let ptr_ref = Rc::clone(&state);

    node()
        .semantics(NodeSemantics::new(SemanticRole::Button, label))
        .style(nav_row_style(active, false))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                guard.nav_nodes[index] = Some(id);
            }
        })
        .on_pointer(move |event, _tree, commands| {
            let Ok(mut guard) = ptr_ref.try_borrow_mut() else {
                return;
            };
            match event.kind {
                PointerEventKind::Enter => {
                    guard.hovered_nav = Some(index);
                    if guard.active_nav != index {
                        commands.set_style(event.current_target, nav_row_style(false, true));
                    }
                }
                PointerEventKind::Leave => {
                    if guard.hovered_nav == Some(index) {
                        guard.hovered_nav = None;
                    }
                    if guard.active_nav != index {
                        commands.set_style(event.current_target, nav_row_style(false, false));
                    }
                }
                PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                    guard.active_nav = index;
                    if let Some(root) = guard.root_node {
                        commands.update(root, move |tree| tree.wake_animation_driver(root));
                    }
                }
                _ => {}
            }
        })
        .child(text_view)
        .child(trailing)
}

fn build_nav_trailing(index: usize, active: bool) -> View {
    if index == 2 {
        return node()
            .style(Style {
                background: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x24),
                border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x28),
                border_radii: CornerRadii::uniform(999.0),
                layout: LayoutStyle {
                    padding: Edges::symmetric(Length::Points(6.0), Length::Points(1.0)),
                    border_width: Edges::all(1.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .child(text(
                "3",
                luminous_text_style(
                    LuminousTypeRole::Keycap,
                    Color::from_rgba8(0xF8, 0xFA, 0xFC, 0xF0),
                ),
            ));
    }
    text(
        if active { "›" } else { "" },
        luminous_text_style(LuminousTypeRole::CardTitle, porcelain_pill_fg()),
    )
}

fn preference_toggle_row(label: &'static str, switch: View) -> View {
    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                height: Length::Points(26.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            label,
            luminous_text_style(
                LuminousTypeRole::ControlLabel,
                Color::from_rgba8(0xF3, 0xF4, 0xF6, 0xEB),
            ),
        ))
        .child(switch)
}

fn build_preset_chips(state: &Rc<RefCell<StudioState>>) -> View {
    let mut preset_row = node().style(Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            column_gap: Length::Points(4.0),
            width: Length::Percent(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    });
    for preset in ScenicBackdropPreset::ALL {
        let idx = preset.index();
        let chip_ref = Rc::clone(state);
        let chip = node()
            .semantics(NodeSemantics::new(SemanticRole::Button, preset.label()))
            .style(Style {
                background: Color::from_rgba8(0x0B, 0x0E, 0x14, 0x62),
                border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x24),
                border_radii: CornerRadii::uniform(6.0),
                cursor: Some(PointerCursor::Hand),
                layout: LayoutStyle {
                    flex_grow: 1.0,
                    height: Length::Points(22.0),
                    align_items: Alignment::Center,
                    justify_content: ContentAlignment::Center,
                    border_width: Edges::all(1.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .on_pointer(move |ev, _tree, cmds| {
                if matches!(ev.kind, PointerEventKind::Down)
                    && ev.button == Some(PointerButton::Primary)
                    && let Ok(mut guard) = chip_ref.try_borrow_mut()
                {
                    guard.preset = preset;
                    guard.backdrop_dirty = true;
                    if let Some(root) = guard.root_node {
                        cmds.update(root, move |tree| tree.wake_animation_driver(root));
                    }
                }
            })
            .child(text(
                format!("{}", idx + 1),
                luminous_text_style(
                    LuminousTypeRole::Keycap,
                    Color::from_rgba8(0xF3, 0xF4, 0xF6, 0xE6),
                ),
            ));
        preset_row = preset_row.child(chip);
    }
    preset_row
}

fn build_glass_controls(
    state: Rc<RefCell<StudioState>>,
    blur_sig: oxiview_reactive::Signal<f64>,
    pan_sig: oxiview_reactive::Signal<f64>,
) -> View {
    let preset_row = build_preset_chips(&state);
    let sigma_label_ref = Rc::clone(&state);
    let sigma_label = text(
        format!(
            "Blur σ · {FROSTED_BLUR_SIGMA:.0}pt ({CLEAR_BLUR_SIGMA:.0}↔{FROSTED_BLUR_SIGMA:.0})"
        ),
        luminous_text_style(
            LuminousTypeRole::Keycap,
            Color::from_rgba8(0xE2, 0xE8, 0xF0, 0xCC),
        ),
    )
    .on_mount(move |id| {
        if let Ok(mut guard) = sigma_label_ref.try_borrow_mut() {
            guard.sigma_label_node = Some(id);
        }
    });

    node()
        .style(Style {
            background: Color::from_rgba8(0x0B, 0x0E, 0x14, 0x48),
            border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x1A),
            border_radii: CornerRadii::uniform(10.0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                padding: Edges::all(Length::Points(8.0)),
                row_gap: Length::Points(6.0),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(preset_row)
        .child(sigma_label)
        .child(
            Slider::new(blur_sig, 6.0..=42.0)
                .step(1.0)
                .label("Blur sigma")
                .view(),
        )
        .child(text(
            "Backdrop Pan",
            luminous_text_style(
                LuminousTypeRole::Keycap,
                Color::from_rgba8(0xE2, 0xE8, 0xF0, 0xCC),
            ),
        ))
        .child(
            Slider::new(pan_sig, -1.0..=1.0)
                .step(0.05)
                .label("Backdrop pan")
                .view(),
        )
}
