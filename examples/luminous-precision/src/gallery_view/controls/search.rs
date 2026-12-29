//! Local search remains inside the gallery frame, with editor-owned shortcuts and preedit handling.

mod highlight;
use highlight::Selection;

use super::{
    LuminousLanguage, LuminousPalette, StudioState, action, column, icon, label, mono, row, spacer,
    to_ui_err,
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

const ROWS: [(&str, &str, IconName); 5] = [
    ("Open Optical Loupe", "打开光学放大镜", IconName::Search),
    (
        "Switch Density · Precision / Airy",
        "切换密度 · 紧凑 / 宽松",
        IconName::Sliders,
    ),
    (
        "Inspect WGSL Glass Surface",
        "查看 WGSL 玻璃表面",
        IconName::File,
    ),
    ("Toggle Reduce Motion", "切换减少动态效果", IconName::Eye),
    ("Open Frame Telemetry", "打开帧遥测", IconName::ExternalLink),
];

// Keep both spellings searchable when switching the interface language.
fn matching_commands(query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    ROWS.iter()
        .enumerate()
        .filter_map(|(id, (en, zh, _))| {
            (en.to_lowercase().contains(&query) || zh.to_lowercase().contains(&query)).then_some(id)
        })
        .collect()
}

#[derive(Clone)]
struct Search {
    lang: LuminousLanguage,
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
                self.state.open_flip("bento-dag");
            }
            1 => {
                let _ = self.density.set(!self.density.get().unwrap_or(false));
            }
            2 => {
                self.state.navigate(crate::app::StudioCommand::Glass);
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
    lang: LuminousLanguage,
) -> Result<View, UiError> {
    let query_text = state.gallery.search_query;
    let initial = query_text.get().map_err(to_ui_err)?;
    let matches = signal(matching_commands(&initial)).map_err(to_ui_err)?;
    let active = signal(Selection::default()).map_err(to_ui_err)?;
    let model = Search {
        lang,
        state: state.clone(),
        open,
        density,
        matches,
        active,
    };
    let editor = TextField::new(initial)
        .with_placeholder(lang.text("optical", "光学"))
        .with_leading(move || icon(IconName::Search, p.iris));
    let input = editor.view(
        lang.text("Search optical commands", "搜索光学命令"),
        luminous_text_style(LuminousTypeRole::Body, p.text_primary),
    );
    let input = editor.on_change(input, move |query, _, _| {
        let _ = query_text.set_if_changed(query.to_owned());
        let hits = matching_commands(query);
        let _ = active.set_if_changed(Selection::default());
        let _ = matches.set_if_changed(hits);
    });
    let search = row(10.).child(input).child(action(
        mono("ESC", p.text_secondary),
        lang.text("Close optical search", "关闭光学搜索"),
        move || {
            let _ = open.set(false);
        },
    ));
    let list = results(p, &model);
    let footer = row(14.)
        .child(mono(
            lang.text("↑↓  Navigate · 0 ms", "↑↓  切换 · 0 ms"),
            p.text_secondary,
        ))
        .child(mono(
            lang.text("Enter  Execute", "Enter  执行"),
            p.text_secondary,
        ))
        .child(spacer())
        .child(mono(
            lang.text("ESC  Dismiss", "ESC  关闭"),
            p.text_secondary,
        ));
    let panel = node()
        .style(sheet_style(p))
        .semantics(NodeSemantics::new(
            SemanticRole::Dialog,
            lang.text("Optical command search", "光学命令搜索"),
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

fn results(p: LuminousPalette, model: &Search) -> View {
    let items = model.clone();
    let lang = model.lang;
    let matches = model.matches;
    reactive_col(
        false,
        move || matches.get(),
        move |ids| {
            let mut list = column(3.);
            if ids.is_empty() {
                return Ok(list.child(label(
                    lang.text("No matching commands", "没有匹配的命令"),
                    13.,
                    450,
                    p.text_secondary,
                )));
            }
            for (pos, &idx) in ids.iter().enumerate() {
                if pos == 0 || (idx >= 3 && ids[pos - 1] < 3) {
                    let group = if idx < 3 {
                        lang.text("OPTICAL PRIMITIVES", "光学原语")
                    } else {
                        lang.text("WORKSPACE ACTIONS", "工作区操作")
                    };
                    list = list.child(mono(group, p.text_secondary));
                }
                list = list.child(entry(p, &items, pos, idx));
            }
            Ok(highlight::follow(list, p, &items))
        },
    )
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
    let (en, zh, glyph) = ROWS[idx];
    let name = model.lang.text(en, zh);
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
    let lang = model.lang;
    for (code, id, label) in [
        (
            KeyCode::ArrowDown,
            "gallery.next",
            lang.text("Next command", "下一条命令"),
        ),
        (
            KeyCode::ArrowUp,
            "gallery.previous",
            lang.text("Previous command", "上一条命令"),
        ),
        (
            KeyCode::Enter,
            "gallery.execute",
            lang.text("Execute command", "执行命令"),
        ),
        (
            KeyCode::Escape,
            "gallery.close",
            lang.text("Dismiss search", "关闭搜索"),
        ),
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
        tree.register_action(editor, Action::new(id, label), move |_, _, _| {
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

#[cfg(test)]
mod tests {
    use super::matching_commands;

    #[test]
    fn either_language_keeps_the_same_command_indices() {
        assert_eq!(matching_commands("  密度 "), [1]);
        assert_eq!(matching_commands("AIRY"), [1]);
        assert_eq!(matching_commands("WGSL"), [2]);
        assert_eq!(matching_commands("打开"), [0, 4]);
        assert!(matching_commands("不存在").is_empty());
    }
}
