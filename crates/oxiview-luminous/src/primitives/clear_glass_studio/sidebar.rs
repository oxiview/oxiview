//! View builders for the Tier 1 smoked-glass icon rail and Tier 2 workspace glass sidebar.

use super::StudioState;
use super::backdrop::ScenicBackdropPreset;
use super::styles::{
    SIGMA_LABEL, icon_rail_style, nav_items, nav_row_style, porcelain_pill_fg,
    rail_brand_tile_style, rail_icon_style, reading_shade, sidebar_style, sidebar_tint_alpha_for,
};
use crate::controls::SquishSwitch;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, PointerCursor};
use oxiview_core::{
    Action, FocusPolicy, NodeSemantics, PointerEventKind, SemanticRole, View, node, text,
};

use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Position, Style,
};
use oxiview_text::{RichText, TextSpan, TextSpanStyle};
use oxiview_widgets::{Icon, IconName, Slider};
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

    let (active, lang, style) = {
        let s = state.borrow();
        (
            s.active_nav,
            s.lang,
            icon_rail_style(s.current_sigma, s.current_clear_t, s.current_focus_t),
        )
    };
    let icons = [
        IconName::Eye,
        IconName::Folder,
        IconName::Clipboard,
        IconName::File,
        IconName::Check,
    ];
    for (idx, icon) in icons.into_iter().enumerate() {
        let mount = Rc::clone(&state);
        let mut tile = navigation_button(&state, idx)
            .style(rail_icon_style(idx == active))
            .on_mount(move |id| {
                if let Ok(mut g) = mount.try_borrow_mut() {
                    g.icon_nodes[idx] = Some(id);
                }
            })
            .child(
                Icon::new(icon)
                    .size(17.0)
                    .color(Color::from_rgba8(245, 248, 255, 255))
                    .view(),
            );
        if idx == 2 {
            tile = tile.child(alert_indicator_dot());
        }
        top_stack = top_stack.child(tile);
    }
    let handle = super::ClearGlassStudioHandle {
        state: Rc::clone(&state),
    };
    let focus = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Button,
            lang.text("Toggle focus mode", "切换专注模式"),
        ))
        .style(rail_icon_style(false))
        .focusable(FocusPolicy::Tab)
        .on_action(
            Action::new(
                "studio.focus",
                lang.text("Toggle focus mode", "切换专注模式"),
            ),
            move |event, _, commands| {
                let handle = handle.clone();
                let at = event.timestamp.unwrap_or_default();
                commands.update(event.target, move |tree| {
                    handle.set_focus_mode(tree, !handle.is_focus_mode(), at)
                });
            },
        )
        .activate_with("studio.focus")
        .child(
            Icon::new(IconName::Sliders)
                .color(Color::from_rgba8(245, 248, 255, 255))
                .view(),
        );

    let mount_ref = Rc::clone(&state);
    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            lang.text("Icon rail", "图标栏"),
        ))
        .style(style)
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                guard.icon_rail_node = Some(id);
            }
        })
        .child(top_stack)
        .child(focus)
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
    let (clear_sig, focus_sig, blur_sig, pan_sig, active_nav, lang, style) = {
        let g = state.borrow();
        (
            g.clear_glass,
            g.focus_mode,
            g.blur_slider,
            g.pan_slider,
            g.active_nav,
            g.lang,
            sidebar_style(
                g.current_sigma,
                sidebar_tint_alpha_for(g.current_clear_t),
                g.current_clear_t,
                g.current_focus_t,
            ),
        )
    };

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
    for (idx, &label) in nav_items(lang).iter().enumerate() {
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
        .child(text(
            lang.text("Studio", "工作室"),
            luminous_text_style(
                LuminousTypeRole::SectionTitle,
                Color::from_rgba8(0xF8, 0xFA, 0xFC, 0xFF),
            ),
        ))
        .child(text(
            lang.text("WORKSPACE", "工作区"),
            luminous_text_style(
                LuminousTypeRole::Keycap,
                Color::from_rgba8(0xEB, 0xF2, 0xFF, 0xFF),
            ),
        ))
        .child(nav_list)
        .child(text(
            lang.text("PREFERENCES", "偏好设置"),
            luminous_text_style(
                LuminousTypeRole::Keycap,
                Color::from_rgba8(0xEB, 0xF2, 0xFF, 0xFF),
            ),
        ))
        .child(preference_toggle_row(
            lang.text("Clear glass", "清透玻璃"),
            SquishSwitch::new(palette, lang.text("Clear glass", "清透玻璃"), clear_sig).view(),
        ))
        .child(preference_toggle_row(
            lang.text("Focus mode", "专注模式"),
            SquishSwitch::new(palette, lang.text("Focus mode", "专注模式"), focus_sig).view(),
        ));

    let bottom_controls = build_glass_controls(Rc::clone(&state), blur_sig, pan_sig);
    let mount_ref = Rc::clone(&state);

    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            lang.text("Workspace glass sidebar", "工作区玻璃侧边栏"),
        ))
        .style(style)
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                guard.sidebar_node = Some(id);
            }
        })
        .child(node().style(reading_shade()))
        .child(top_group)
        .child(bottom_controls)
}

fn navigation_button(state: &Rc<RefCell<StudioState>>, index: usize) -> View {
    let handle = super::ClearGlassStudioHandle {
        state: Rc::clone(state),
    };
    let name = nav_items(state.borrow().lang)[index];
    node()
        .semantics(
            NodeSemantics::new(SemanticRole::Button, name)
                .with_selected(state.borrow().active_nav == index),
        )
        .focusable(FocusPolicy::Tab)
        .on_action(
            Action::new("studio.navigate", name),
            move |event, _, commands| {
                let handle = handle.clone();
                commands.update(event.target, move |tree| handle.set_active_nav(tree, index));
            },
        )
        .activate_with("studio.navigate")
}

fn build_nav_item(
    state: Rc<RefCell<StudioState>>,
    index: usize,
    label: &'static str,
    active: bool,
) -> View {
    let labels = [false, true].map(|selected| {
        let color = if selected {
            porcelain_pill_fg()
        } else {
            Color::from_rgba8(0xF7, 0xFA, 0xFF, 255)
        };
        let span = TextSpan {
            range: 0..label.len(),
            style: TextSpanStyle {
                color: Some(color),
                weight: Some(if selected { 600 } else { 500 }),
                ..Default::default()
            },
        };
        let rich = RichText::new(label, vec![span]).unwrap_or_else(|_| RichText::plain(label));
        let mount = Rc::clone(&state);
        oxiview_core::rich_text(
            rich,
            luminous_text_style(LuminousTypeRole::ControlLabel, color),
        )
        .style(super::styles::label_layer(active == selected))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount.try_borrow_mut() {
                guard.nav_label_nodes[index][usize::from(selected)] = Some(id);
            }
        })
    });
    let trailing = build_nav_trailing(index);
    let mount_ref = Rc::clone(&state);
    let ptr_ref = Rc::clone(&state);

    navigation_button(&state, index)
        .style(nav_row_style(active, false))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                guard.nav_nodes[index] = Some(id);
            }
        })
        .on_pointer(move |event, tree, commands| {
            let Ok(mut guard) = ptr_ref.try_borrow_mut() else {
                return;
            };
            match event.kind {
                PointerEventKind::Enter => {
                    guard.hovered_nav = Some(index);
                    if guard.active_nav != index {
                        crate::pointer::set_style(
                            tree,
                            commands,
                            event.current_target,
                            nav_row_style(false, true),
                        );
                    }
                }
                PointerEventKind::Leave => {
                    if guard.hovered_nav == Some(index) {
                        guard.hovered_nav = None;
                    }
                    if guard.active_nav != index {
                        crate::pointer::set_style(
                            tree,
                            commands,
                            event.current_target,
                            nav_row_style(false, false),
                        );
                    }
                }
                _ => {}
            }
        })
        .children(labels)
        .child(trailing)
}

fn build_nav_trailing(index: usize) -> View {
    if index == 2 {
        return node()
            .style(Style {
                background: Color::from_rgba8(0x12, 0x19, 0x27, 0xB8),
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
    node()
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

        let chip = node()
            .semantics(NodeSemantics::new(
                SemanticRole::Button,
                preset.localized_label(state.borrow().lang),
            ))
            .style(Style {
                background: Color::from_rgba8(0x0B, 0x0E, 0x14, 0xB4),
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
            .child(text(
                format!("{}", idx + 1),
                luminous_text_style(
                    LuminousTypeRole::Keycap,
                    Color::from_rgba8(0xF3, 0xF4, 0xF6, 0xE6),
                ),
            ));
        preset_row = preset_row.child(super::preset_action(chip, state, preset));
    }
    preset_row
}

fn build_glass_controls(
    state: Rc<RefCell<StudioState>>,
    blur_sig: oxiview_reactive::Signal<f64>,
    pan_sig: oxiview_reactive::Signal<f64>,
) -> View {
    let lang = state.borrow().lang;
    let preset_row = build_preset_chips(&state);
    let sigma_label_ref = Rc::clone(&state);
    let sigma_label = SIGMA_LABEL.view().on_mount(move |id| {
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
                .label(lang.text("Blur sigma", "模糊强度"))
                .view(),
        )
        .child(text(
            lang.text("Backdrop Pan", "背景平移"),
            luminous_text_style(
                LuminousTypeRole::Keycap,
                Color::from_rgba8(0xEF, 0xF5, 0xFF, 0xFF),
            ),
        ))
        .child(
            Slider::new(pan_sig, -1.0..=1.0)
                .step(0.05)
                .label(lang.text("Backdrop pan", "背景平移"))
                .view(),
        )
}
