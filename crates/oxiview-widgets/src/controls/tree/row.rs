//! Builds and navigates one mounted outline row in the window's visible preorder.

use super::{Outline, reactive_ui_error, ui_reactive_error};
use crate::{
    Icon, IconName,
    controls::{label, px},
};
use oxiview_core::{
    Action, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeSemantics, SemanticRole, TextStyle,
    UiCommands, UiError, View, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_reactive::effect;
use oxiview_style::{
    Alignment, Edges, LayoutPatch, Length, Position, StylePatch, linear::TypeRole,
};
use std::rc::Rc;

const KEYS: [(KeyCode, &str); 6] = [
    (KeyCode::ArrowDown, "tree.next"),
    (KeyCode::ArrowUp, "tree.previous"),
    (KeyCode::Home, "tree.first"),
    (KeyCode::End, "tree.last"),
    (KeyCode::ArrowLeft, "tree.parent"),
    (KeyCode::ArrowRight, "tree.child"),
];

pub(super) fn view<K: Clone + Ord + 'static>(
    outline: &Rc<Outline<K>>,
    i: usize,
    style: TextStyle,
) -> Result<View, UiError> {
    let entry = &outline.entries[i];
    let opt = &entry.node;
    let model = outline.clone();
    let choose = outline.clone();
    let stop = outline.tab_stop;
    let mut row = node()
        .on_focus(move |event, _, _| {
            if event.kind == oxiview_core::FocusEventKind::Focus {
                let _ = stop.set_if_changed(Some(i));
            }
        })
        .theme_type("tree-row")
        .disabled(opt.disabled)
        .bind_semantics(move || {
            let e = &model.entries[i];
            let mut sem = NodeSemantics::new(SemanticRole::TreeItem, &e.node.label).with_selected(
                model
                    .selected
                    .with(|key| key.as_ref() == Some(&e.node.key))?,
            );
            if e.branch {
                sem.expanded = Some(model.expanded.with(|open| open.contains(&e.node.key))?);
            }
            Ok(Some(sem))
        })
        .on_action(
            Action::new("tree.activate", "Select row"),
            move |_, _, _| choose.activate(i),
        )
        .activate_with("tree.activate")
        .style_patch(layout(LayoutPatch {
            position: Some(Position::Relative),
            height: Some(px(outline.height)),
            flex_shrink: Some(0.),
            padding: Some(Edges {
                left: px(6. + entry.depth as f64 * outline.indent),
                right: px(6.),
                ..Edges::all(px(0.))
            }),
            align_items: Some(Alignment::Center),
            column_gap: Some(px(4.)),
            ..Default::default()
        }));
    for depth in 0..entry.depth {
        row = row.child(stripe(
            "tree-guide",
            6. + (depth as f64 + 0.5) * outline.indent,
            1.,
        ));
    }
    row = row.child(disclosure(outline, i));
    if let Some(icon) = opt.icon {
        row = row.child(Icon::new(icon).size(14.).view());
    }
    row = row.child(
        label(&opt.label, style, TypeRole::BodySm, "tree-label")
            .ellipsis()
            .style_patch(layout(LayoutPatch {
                min_width: Some(px(0.)),
                flex_grow: Some(1.),
                ..Default::default()
            })),
    );
    if let Some(badge) = &opt.badge {
        row = row.child(label(
            badge,
            TextStyle::default(),
            TypeRole::TabularSm,
            "tree-badge",
        ));
    }
    row = bind_selection(row, outline, i);
    let keys = Keymap::new(KEYS.map(|(key, name)| {
        KeyBinding::new(
            name,
            [KeyChord::logical(
                LogicalKey::Named(key),
                KeyModifiers::default(),
            )],
        )
        .repeatable()
    }))
    .map_err(|e| UiError::View(e.to_string()))?;
    for (key, name) in KEYS {
        let model = outline.clone();
        row = row.on_action(Action::new(name, name), move |_, _, commands| {
            navigate(&model, i, key, commands);
        });
    }
    Ok(entry.handle.mount(row.keymap(keys)))
}

fn bind_selection<K: Clone + Ord + 'static>(
    mut row: View,
    outline: &Rc<Outline<K>>,
    i: usize,
) -> View {
    let key = outline.entries[i].node.key.clone();
    let selected = outline.selected;
    row = row.child(stripe("tree-bar", 0., 2.).on_binding(move |id, sender| {
        effect(move || {
            sender
                .set_visible(id, selected.with(|v| v.as_ref() == Some(&key))?)
                .map_err(reactive_ui_error)
        })
        .map(|_| ())
        .map_err(ui_reactive_error)
    }));
    let model = outline.clone();
    row.on_binding(move |id, sender| {
        effect(move || {
            let active = model
                .selected
                .with(|key| key.as_ref() == Some(&model.entries[i].node.key))?;
            let stop = model.tab_stop.get()? == Some(i);
            sender
                .update(id, move |tree| {
                    tree.set_focus_policy(
                        id,
                        if stop {
                            FocusPolicy::Tab
                        } else {
                            FocusPolicy::Programmatic
                        },
                    )?;
                    if active {
                        tree.set_theme_variant(id, "tree-row", "tree-selected")
                            .map(|_| ())
                    } else {
                        tree.set_theme_type(id, "tree-row").map(|_| ())
                    }
                })
                .map_err(reactive_ui_error)
        })
        .map(|_| ())
        .map_err(ui_reactive_error)
    })
}

fn navigate<K: Clone + Ord + 'static>(
    model: &Outline<K>,
    i: usize,
    key: KeyCode,
    commands: &mut UiCommands,
) {
    let entry = &model.entries[i];
    let open = model
        .expanded
        .with(|v| v.contains(&entry.node.key))
        .unwrap_or(false);
    if entry.branch
        && matches!(
            (key, open),
            (KeyCode::ArrowLeft, true) | (KeyCode::ArrowRight, false)
        )
    {
        model.toggle(i);
        return;
    }
    let target = model.visible.with(|rows| {
        let mut enabled = rows
            .iter()
            .copied()
            .filter(|&j| !model.entries[j].node.disabled);
        match key {
            KeyCode::ArrowUp => enabled.take_while(|&j| j < i).last(),
            KeyCode::ArrowDown => enabled.find(|&j| j > i),
            KeyCode::Home => enabled.next(),
            KeyCode::End => enabled.next_back(),
            KeyCode::ArrowRight => enabled.find(|&j| model.entries[j].parent == Some(i)),
            KeyCode::ArrowLeft => std::iter::successors(entry.parent, |&p| model.entries[p].parent)
                .find(|&j| !model.entries[j].node.disabled),
            _ => None,
        }
    });
    if let Ok(Some(id)) = target.map(|t| t.and_then(|j| model.entries[j].handle.node())) {
        commands.focus(id);
    }
}

fn disclosure<K: Clone + Ord + 'static>(model: &Rc<Outline<K>>, i: usize) -> View {
    let entry = &model.entries[i];
    let mut slot = node().style_patch(layout(LayoutPatch {
        width: Some(px(16.)),
        height: Some(px(16.)),
        flex_shrink: Some(0.),
        ..Default::default()
    }));
    if entry.branch {
        let toggle = model.clone();
        slot = slot
            .semantics(NodeSemantics::new(
                SemanticRole::Button,
                format!("Toggle {}", entry.node.label),
            ))
            .on_action(
                Action::new("tree.toggle", "Toggle expansion"),
                move |_, _, _| toggle.toggle(i),
            )
            .activate_with("tree.toggle");
        for (name, expanded) in [
            (IconName::ChevronDown, true),
            (IconName::ChevronRight, false),
        ] {
            let key = entry.node.key.clone();
            let signal = model.expanded;
            slot = slot.child(
                Icon::new(name)
                    .view()
                    .style_patch(layout(LayoutPatch {
                        position: Some(Position::Absolute),
                        ..Default::default()
                    }))
                    .on_binding(move |id, sender| {
                        effect(move || {
                            sender
                                .set_visible(id, signal.with(|v| v.contains(&key) == expanded)?)
                                .map_err(reactive_ui_error)
                        })
                        .map(|_| ())
                        .map_err(ui_reactive_error)
                    }),
            );
        }
    }
    slot
}
fn layout(layout: LayoutPatch) -> StylePatch {
    StylePatch {
        layout,
        ..Default::default()
    }
}
fn stripe(role: &str, left: f64, width: f64) -> View {
    node().theme_type(role).style_patch(StylePatch {
        hit_test: Some(false),
        layout: LayoutPatch {
            position: Some(Position::Absolute),
            width: Some(px(width)),
            inset: Some(Edges {
                left: px(left),
                top: px(0.),
                bottom: px(0.),
                right: Length::Auto,
            }),
            ..Default::default()
        },
        ..Default::default()
    })
}
