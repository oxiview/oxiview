//! Local search remains inside the gallery frame, with editor-owned shortcuts and preedit handling.

mod highlight;
use highlight::Selection;

use super::{
    LuminousPalette, StudioState, action, column, icon, label, mono, row, spacer, to_ui_err,
};
use crate::app::reactive_col;
use oxiview::desktop::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview::input::{
    Action, KeyBinding, KeyChord, Keymap, NodeSemantics, PointerEventKind, SemanticRole,
};
use oxiview::luminous::{LuminousTypeRole, luminous_text_style};
use oxiview::style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow,
    Style,
};
use oxiview::{
    Color, CornerRadii, IconName, Signal, TextField, UiError, UiTree, View, node, signal,
};

const ROWS: [(&str, IconName); 5] = [
    ("Open Optical Loupe", IconName::Search),
    ("Switch Density · Precision / Airy", IconName::Sliders),
    ("Inspect WGSL Glass Surface", IconName::File),
    ("Toggle Reduce Motion", IconName::Eye),
    ("Open Frame Telemetry", IconName::ExternalLink),
];

#[derive(Clone)]
struct Search {
    state: StudioState,
    open: Signal<bool>,
    density: Signal<bool>,
    matches: Signal<Vec<usize>>,
    active: Signal<Selection>,
}
impl Search {
    fn perform(&self, idx: usize) {
        let _ = self.open.set(false);
        match idx {
            0 => {
                self.state.open_flip("bento-dag", "Optical Loupe");
            }
            1 => {
                let _ = self.density.set(!self.density.get().unwrap_or(false));
            }
            2 => {
                let _ = self.state.active_view.set(3);
            }
            3 => self.state.toggle_reduced_motion(),
            4 => {
                let _ = self.state.gallery_screen.set(1);
            }
            _ => {}
        }
    }

    fn navigate(&self, key: KeyCode) {
        if key == KeyCode::Escape {
            let _ = self.open.set(false);
            return;
        }
        let Ok(rows) = self.matches.get() else {
            return;
        };
        if rows.is_empty() {
            return;
        }
        let pos = self
            .active
            .get()
            .unwrap_or_default()
            .index
            .min(rows.len() - 1);
        match key {
            KeyCode::ArrowDown => {
                let _ = self.active.set_if_changed(Selection {
                    index: (pos + 1).min(rows.len() - 1),
                    pointer_time: None,
                });
            }
            KeyCode::ArrowUp => {
                let _ = self.active.set_if_changed(Selection {
                    index: pos.saturating_sub(1),
                    pointer_time: None,
                });
            }
            KeyCode::Enter => self.perform(rows[pos]),
            _ => {}
        }
    }
}

pub(super) fn sheet(
    state: &StudioState,
    p: LuminousPalette,
    open: Signal<bool>,
    density: Signal<bool>,
) -> Result<View, UiError> {
    let matches = signal((0..ROWS.len()).collect::<Vec<_>>()).map_err(to_ui_err)?;
    let active = signal(Selection::default()).map_err(to_ui_err)?;
    let model = Search {
        state: state.clone(),
        open,
        density,
        matches,
        active,
    };
    let editor = TextField::new("")
        .with_placeholder("optical")
        .with_leading(move || icon(IconName::Search, p.iris));
    let input = editor.view(
        "Search optical commands",
        luminous_text_style(LuminousTypeRole::Body, p.text_primary),
    );
    let input = editor.on_change(input, move |query, _, _| {
        let q = query.trim().to_lowercase();
        let hits = ROWS
            .iter()
            .enumerate()
            .filter_map(|(id, (title, _))| title.to_lowercase().contains(&q).then_some(id))
            .collect();
        let _ = active.set_if_changed(Selection::default());
        let _ = matches.set_if_changed(hits);
    });
    let search = row(10.).child(input).child(action(
        mono("ESC", p.text_secondary),
        "Close optical search",
        move || {
            let _ = open.set(false);
        },
    ));
    let items = model.clone();
    let list = reactive_col(
        false,
        move || matches.get(),
        move |ids| {
            let mut list = column(3.);
            if ids.is_empty() {
                return Ok(list.child(label("No matching commands", 13., 450, p.text_secondary)));
            }
            for (pos, &idx) in ids.iter().enumerate() {
                if pos == 0 || (idx >= 3 && ids[pos - 1] < 3) {
                    let group = if idx < 3 {
                        "OPTICAL PRIMITIVES"
                    } else {
                        "WORKSPACE ACTIONS"
                    };
                    list = list.child(mono(group, p.text_secondary));
                }
                list = list.child(entry(p, &items, pos, idx));
            }
            Ok(highlight::follow(list, p, &items))
        },
    );
    let footer = row(14.)
        .child(mono("↑↓  Navigate · 0 ms", p.text_secondary))
        .child(mono("Enter  Execute", p.text_secondary))
        .child(spacer())
        .child(mono("ESC  Dismiss", p.text_secondary));
    let panel = node()
        .style(sheet_style(p))
        .semantics(NodeSemantics::new(
            SemanticRole::Dialog,
            "Optical command search",
        ))
        .child(search)
        .child(list)
        .child(footer)
        .on_setup(move |tree, _| install_keys(tree, editor, model));
    Ok(node()
        .style(Style {
            background: Color::from_rgba8(0, 0, 0, 150),
            backdrop_blur: 2.,
            layout: LayoutStyle {
                flex_grow: 1.,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::Center,
                ..Default::default()
            },
            ..Default::default()
        })
        .on_pointer(move |ev, _, cmd| {
            if ev.kind == PointerEventKind::Down
                && ev.button == Some(PointerButton::Primary)
                && ev.target == ev.current_target
            {
                let _ = open.set(false);
                cmd.stop_propagation();
            }
        })
        .child(panel))
}

fn sheet_style(p: LuminousPalette) -> Style {
    Style {
        background: p.glass_fill,
        backdrop_blur: 24.,
        border_color: p.border_strong,
        border_radii: CornerRadii::uniform(12.),
        overflow: Overflow::Clip,
        box_shadow: vec![
            BoxShadow {
                offset_y: 1.,
                inset: true,
                ..BoxShadow::new(p.catchlight)
            },
            BoxShadow {
                offset_y: 28.,
                blur: 70.,
                spread: -12.,
                ..BoxShadow::new(Color::from_rgba8(0, 0, 0, 155))
            },
        ],
        layout: LayoutStyle {
            width: Length::Points(580.),
            max_width: Length::Percent(0.95),
            padding: Edges::all(Length::Points(12.)),
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(16.),
            border_width: Edges::all(1.),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn entry(p: LuminousPalette, model: &Search, pos: usize, idx: usize) -> View {
    let active = model.active;
    let (name, glyph) = ROWS[idx];
    let row = node()
        .style(Style {
            cursor: Some(oxiview::PointerCursor::Hand),
            border_color: Color::from_rgba8(0, 0, 0, 0),
            border_radii: CornerRadii::uniform(8.),
            layout: LayoutStyle {
                align_items: Alignment::Center,
                height: Length::Points(36.),
                column_gap: Length::Points(12.),
                padding: Edges::symmetric(Length::Points(10.), Length::Points(0.)),
                border_width: Edges::all(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_pointer(move |ev, _, _| {
            if matches!(ev.kind, PointerEventKind::Enter | PointerEventKind::Move)
                && active.get().is_ok_and(|s| s.index != pos)
            {
                let _ = active.set_if_changed(Selection {
                    index: pos,
                    pointer_time: Some(ev.timestamp),
                });
            }
        })
        .child(icon(glyph, p.iris))
        .child(label(name, 13., 450, p.text_primary))
        .child(spacer())
        .child(mono("", p.text_secondary).bind_text(move || {
            Ok(if active.get()?.index == pos {
                "Enter"
            } else {
                ""
            }
            .into())
        }));
    let model = model.clone();
    action(row, name, move || model.perform(idx))
}

fn install_keys(tree: &mut UiTree, field: TextField, model: Search) -> Result<(), UiError> {
    let editor = field
        .node()
        .ok_or_else(|| to_ui_err("No optical command editor"))?;
    let mut shortcuts = Vec::new();
    for (code, id) in [
        (KeyCode::ArrowDown, "gallery.next"),
        (KeyCode::ArrowUp, "gallery.previous"),
        (KeyCode::Enter, "gallery.execute"),
        (KeyCode::Escape, "gallery.close"),
    ] {
        let chord = KeyChord::logical(LogicalKey::Named(code), KeyModifiers::default());
        let bind = KeyBinding::new(id, [chord]);
        shortcuts.push(if matches!(code, KeyCode::ArrowDown | KeyCode::ArrowUp) {
            bind.repeatable()
        } else {
            bind
        });
        let input = field.editor();
        let model = model.clone();
        tree.register_action(editor, Action::new(id, id), move |_, _, _| {
            if input
                .try_borrow()
                .is_ok_and(|e| e.presentation().marked.is_none())
            {
                model.navigate(code);
            }
        })?;
    }
    if let Some(existing) = tree.keymap(editor)? {
        let keep = existing
            .effective_bindings()
            .filter(|b| {
                !shortcuts
                    .iter()
                    .any(|s| b.sequence.starts_with(&s.sequence))
            })
            .cloned()
            .collect::<Vec<_>>();
        shortcuts.extend(keep);
    }
    tree.set_keymap(editor, Keymap::new(shortcuts).map_err(to_ui_err)?)?;
    // Visibility is committed after the new search subtree mounts.
    tree.scoped_command_sender(editor)?.focus(editor)
}
