//! Editor keyboard shortcuts and caret movement on the owning window thread.

use super::{
    EditorNode, NodeId, Rect, UiError, UiTree, display_caret, display_selection, real_caret,
    ui_edit_error,
};
use crate::{Action, KeyBinding, KeyChord, Keymap};
use oxiview_platform::{
    KeyCode, KeyModifiers, LogicalKey, ShortcutPlatform, TextEditingCommand as Command,
};
use oxiview_text::{Caret, EditCommand, EditMode, Selection};
use std::time::Duration;

#[derive(Clone, Copy)]
pub(super) enum EditorAction {
    Command(Command),
    Copy,
    Cut,
    Paste,
    SelectAll,
    Undo,
    Redo,
}

#[derive(Clone, Copy)]
enum Motion {
    Horizontal(bool),
    Word(bool),
    Vertical(bool),
    LineEdge(bool),
    DocumentEdge(bool),
}

pub(super) fn install(tree: &mut UiTree, id: NodeId, mode: EditMode) -> Result<(), UiError> {
    install_for_platform(tree, id, mode, ShortcutPlatform::current())
}

pub(super) fn install_for_platform(
    tree: &mut UiTree,
    id: NodeId,
    mode: EditMode,
    platform: ShortcutPlatform,
) -> Result<(), UiError> {
    let primary = platform.primary_modifier();
    let word = if platform == ShortcutPlatform::MacOs {
        KeyModifiers {
            alt: true,
            ..Default::default()
        }
    } else {
        primary
    };
    let normal = KeyModifiers::default();
    let mut bindings = Vec::new();

    let mut register = |name: &str,
                        description: &'static str,
                        action,
                        keys: Vec<(LogicalKey, KeyModifiers)>,
                        repeat| {
        let name = format!("editor.{name}");
        for (key, modifiers) in keys {
            let binding = KeyBinding::new(&name, [KeyChord::logical(key, modifiers)]);
            bindings.push(if repeat {
                binding.repeatable()
            } else {
                binding
            });
        }
        tree.register_action(
            id,
            Action::new(name, description),
            move |event, _, commands| {
                let now = event.timestamp.unwrap_or_default();
                commands.push(super::Command::Mutation(
                    id,
                    Box::new(move |tree, _, _| tree.run_editor_action(id, action, now)),
                ));
            },
        )
    };

    register_directions(&mut register, normal, word)?;
    register_edges(&mut register, platform, normal, primary)?;
    register_deletion(&mut register, platform, mode, normal, word, primary)?;
    register_history(&mut register, platform, primary)?;
    register_clipboard(&mut register, platform, primary)?;
    let keymap = Keymap::new(bindings).map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(id, keymap)
}

type Register<'a> = dyn FnMut(
        &str,
        &'static str,
        EditorAction,
        Vec<(LogicalKey, KeyModifiers)>,
        bool,
    ) -> Result<(), UiError>
    + 'a;

fn register_movement(
    register: &mut Register<'_>,
    name: &str,
    description: &'static str,
    extend_name: &str,
    command: fn(bool) -> Command,
    keys: &[(KeyCode, KeyModifiers)],
) -> Result<(), UiError> {
    register(
        name,
        description,
        EditorAction::Command(command(false)),
        keys.iter()
            .map(|&(key, modifiers)| (LogicalKey::Named(key), modifiers))
            .collect(),
        true,
    )?;
    register(
        extend_name,
        description,
        EditorAction::Command(command(true)),
        keys.iter()
            .map(|&(key, modifiers)| (LogicalKey::Named(key), shifted(modifiers)))
            .collect(),
        true,
    )
}

fn register_directions(
    register: &mut Register<'_>,
    normal: KeyModifiers,
    word: KeyModifiers,
) -> Result<(), UiError> {
    register_movement(
        register,
        "left",
        "Move caret left",
        "select-left",
        |select| Command::MoveLeft { select },
        &[(KeyCode::ArrowLeft, normal)],
    )?;
    register_movement(
        register,
        "right",
        "Move caret right",
        "select-right",
        |select| Command::MoveRight { select },
        &[(KeyCode::ArrowRight, normal)],
    )?;
    register_movement(
        register,
        "up",
        "Move caret up",
        "select-up",
        |select| Command::MoveUp { select },
        &[(KeyCode::ArrowUp, normal)],
    )?;
    register_movement(
        register,
        "down",
        "Move caret down",
        "select-down",
        |select| Command::MoveDown { select },
        &[(KeyCode::ArrowDown, normal)],
    )?;
    register_movement(
        register,
        "word-left",
        "Move caret left by word",
        "select-word-left",
        |select| Command::MoveWordLeft { select },
        &[(KeyCode::ArrowLeft, word)],
    )?;
    register_movement(
        register,
        "word-right",
        "Move caret right by word",
        "select-word-right",
        |select| Command::MoveWordRight { select },
        &[(KeyCode::ArrowRight, word)],
    )?;
    Ok(())
}

fn register_edges(
    register: &mut Register<'_>,
    platform: ShortcutPlatform,
    normal: KeyModifiers,
    primary: KeyModifiers,
) -> Result<(), UiError> {
    let mut line_start = vec![(KeyCode::Home, normal)];
    let mut line_end = vec![(KeyCode::End, normal)];
    let mut document_start = vec![(KeyCode::Home, primary)];
    let mut document_end = vec![(KeyCode::End, primary)];
    if platform == ShortcutPlatform::MacOs {
        line_start.push((KeyCode::ArrowLeft, primary));
        line_end.push((KeyCode::ArrowRight, primary));
        document_start.push((KeyCode::ArrowUp, primary));
        document_end.push((KeyCode::ArrowDown, primary));
    }
    register_movement(
        register,
        "line-start",
        "Move caret to line start",
        "select-to-line-start",
        |select| Command::MoveLineStart { select },
        &line_start,
    )?;
    register_movement(
        register,
        "line-end",
        "Move caret to line end",
        "select-to-line-end",
        |select| Command::MoveLineEnd { select },
        &line_end,
    )?;
    register_movement(
        register,
        "document-start",
        "Move caret to document start",
        "select-to-document-start",
        |select| Command::MoveDocumentStart { select },
        &document_start,
    )?;
    register_movement(
        register,
        "document-end",
        "Move caret to document end",
        "select-to-document-end",
        |select| Command::MoveDocumentEnd { select },
        &document_end,
    )?;
    Ok(())
}

fn register_deletion(
    register: &mut Register<'_>,
    platform: ShortcutPlatform,
    mode: EditMode,
    normal: KeyModifiers,
    word: KeyModifiers,
    primary: KeyModifiers,
) -> Result<(), UiError> {
    for (name, description, command, key, modifiers) in [
        (
            "delete-backward",
            "Delete backward",
            Command::DeleteBackward,
            KeyCode::Backspace,
            normal,
        ),
        (
            "delete-forward",
            "Delete forward",
            Command::DeleteForward,
            KeyCode::Delete,
            normal,
        ),
        (
            "delete-word-backward",
            "Delete previous word",
            Command::DeleteWordBackward,
            KeyCode::Backspace,
            word,
        ),
        (
            "delete-word-forward",
            "Delete next word",
            Command::DeleteWordForward,
            KeyCode::Delete,
            word,
        ),
    ] {
        register(
            name,
            description,
            EditorAction::Command(command),
            vec![(LogicalKey::Named(key), modifiers)],
            true,
        )?;
    }
    if platform == ShortcutPlatform::MacOs {
        for (name, description, command, key) in [
            (
                "delete-to-line-start",
                "Delete to line start",
                Command::DeleteToLineStart,
                KeyCode::Backspace,
            ),
            (
                "delete-to-line-end",
                "Delete to line end",
                Command::DeleteToLineEnd,
                KeyCode::Delete,
            ),
        ] {
            register(
                name,
                description,
                EditorAction::Command(command),
                vec![(LogicalKey::Named(key), primary)],
                true,
            )?;
        }
    }
    if mode == EditMode::MultiLine {
        register(
            "newline",
            "Insert newline",
            EditorAction::Command(Command::InsertNewline),
            vec![(LogicalKey::Named(KeyCode::Enter), normal)],
            true,
        )?;
    }
    Ok(())
}

fn register_history(
    register: &mut Register<'_>,
    platform: ShortcutPlatform,
    primary: KeyModifiers,
) -> Result<(), UiError> {
    let character = |letter: &str| LogicalKey::Character(letter.into());
    register(
        "select-all",
        "Select all text",
        EditorAction::SelectAll,
        vec![(character("a"), primary)],
        false,
    )?;
    register(
        "undo",
        "Undo text edit",
        EditorAction::Undo,
        vec![(character("z"), primary)],
        false,
    )?;
    let mut redo = vec![(character("z"), shifted(primary))];
    if platform != ShortcutPlatform::MacOs {
        redo.push((character("y"), primary));
    }
    register("redo", "Redo text edit", EditorAction::Redo, redo, false)
}

fn register_clipboard(
    register: &mut Register<'_>,
    platform: ShortcutPlatform,
    primary: KeyModifiers,
) -> Result<(), UiError> {
    let character = |letter: &str| LogicalKey::Character(letter.into());
    let mut copy = vec![(character("c"), primary)];
    let mut cut = vec![(character("x"), primary)];
    let mut paste = vec![(character("v"), primary)];
    if platform != ShortcutPlatform::MacOs {
        copy.push((LogicalKey::Named(KeyCode::Insert), primary));
        cut.push((
            LogicalKey::Named(KeyCode::Delete),
            shifted(KeyModifiers::default()),
        ));
        paste.push((
            LogicalKey::Named(KeyCode::Insert),
            shifted(KeyModifiers::default()),
        ));
    }
    register(
        "copy",
        "Copy selected text",
        EditorAction::Copy,
        copy,
        false,
    )?;
    register("cut", "Cut selected text", EditorAction::Cut, cut, false)?;
    register(
        "paste",
        "Paste clipboard text",
        EditorAction::Paste,
        paste,
        false,
    )
}

pub(super) fn is_mutating_command(command: Command) -> bool {
    matches!(
        command,
        Command::DeleteBackward
            | Command::DeleteForward
            | Command::DeleteWordBackward
            | Command::DeleteWordForward
            | Command::DeleteToLineStart
            | Command::DeleteToLineEnd
            | Command::InsertNewline
    )
}

fn shifted(modifiers: KeyModifiers) -> KeyModifiers {
    KeyModifiers {
        shift: true,
        ..modifiers
    }
}

impl UiTree {
    pub(super) fn run_editor_action(
        &mut self,
        id: NodeId,
        action: EditorAction,
        now: Duration,
    ) -> Result<(), UiError> {
        if !self.interaction_available(id)? {
            return Ok(());
        }
        match action {
            EditorAction::Copy => return self.editor_copy(id),
            EditorAction::Cut => return self.editor_cut(id),
            EditorAction::Paste => return self.editor_paste(id),
            _ => {}
        }
        let editor = self.editor(id)?;
        let read_only = editor.control.is_read_only();
        let (changed, desired) = match action {
            EditorAction::SelectAll => {
                let mut model = editor.control.model_mut()?;
                let selection = Selection::new(0, model.source().len());
                (model.set_selection(selection).map_err(ui_edit_error)?, None)
            }
            EditorAction::Undo if !read_only => (
                editor.control.model_mut()?.undo().map_err(ui_edit_error)?,
                None,
            ),
            EditorAction::Redo if !read_only => (
                editor.control.model_mut()?.redo().map_err(ui_edit_error)?,
                None,
            ),
            EditorAction::Undo | EditorAction::Redo => return Ok(()),
            EditorAction::Command(command) if read_only && is_mutating_command(command) => {
                return Ok(());
            }
            EditorAction::Command(command) => {
                let Some((command, column)) =
                    editor.resolve_command(self.editor_viewport(id)?, command)?
                else {
                    return Ok(());
                };
                (
                    editor
                        .control
                        .model_mut()?
                        .apply_command(command, now)
                        .map_err(ui_edit_error)?,
                    column,
                )
            }
            EditorAction::Copy | EditorAction::Cut | EditorAction::Paste => return Ok(()),
        };
        editor.desired_x.set(desired);
        if changed {
            editor.note_edit(false)?;
            self.dirty_editor(id);
        }
        self.sync_editor_committed(id)?;
        Ok(())
    }
}

impl EditorNode {
    pub(super) fn resolve_command(
        &self,
        viewport: Rect,
        command: Command,
    ) -> Result<Option<(EditCommand, Option<f64>)>, UiError> {
        let (motion, extend) = match command {
            Command::MoveLeft { select } => (Motion::Horizontal(false), select),
            Command::MoveRight { select } => (Motion::Horizontal(true), select),
            Command::MoveUp { select } => (Motion::Vertical(false), select),
            Command::MoveDown { select } => (Motion::Vertical(true), select),
            Command::MoveWordLeft { select } => (Motion::Word(false), select),
            Command::MoveWordRight { select } => (Motion::Word(true), select),
            Command::MoveLineStart { select } => (Motion::LineEdge(false), select),
            Command::MoveLineEnd { select } => (Motion::LineEdge(true), select),
            Command::MoveDocumentStart { select } => (Motion::DocumentEdge(false), select),
            Command::MoveDocumentEnd { select } => (Motion::DocumentEdge(true), select),
            Command::DeleteBackward => {
                return resolved(EditCommand::DeleteBackward { word: false });
            }
            Command::DeleteForward => return resolved(EditCommand::DeleteForward { word: false }),
            Command::DeleteWordBackward => {
                return resolved(EditCommand::DeleteBackward { word: true });
            }
            Command::DeleteWordForward => {
                return resolved(EditCommand::DeleteForward { word: true });
            }
            Command::InsertNewline => return resolved(EditCommand::InsertNewline),
            Command::DeleteToLineStart | Command::DeleteToLineEnd => {
                let active = self.control.model()?.selection().active;
                let geometry = self.prepare_geometry(viewport)?;
                let (layout, masked) = self.committed_geometry(&geometry)?;
                let active_display = display_caret(masked.as_ref(), active);
                let caret = real_caret(
                    masked.as_ref(),
                    layout.line_edge(active_display, command == Command::DeleteToLineEnd),
                );
                return resolved(EditCommand::DeleteTo(caret.offset));
            }
            _ => return Ok(None),
        };

        let (selection, length) = {
            let model = self.control.model()?;
            (model.selection(), model.source().len())
        };
        let (caret, column) = if let Motion::DocumentEdge(end) = motion {
            (Caret::new(if end { length } else { 0 }), None)
        } else {
            let geometry = self.prepare_geometry(viewport)?;
            let (layout, masked) = self.committed_geometry(&geometry)?;
            let display_sel = display_selection(masked.as_ref(), selection);
            let display_active = display_sel.active;
            let (display_target, column) = match motion {
                Motion::Horizontal(right) if !extend && !selection.is_empty() => {
                    (layout.selection_edge(display_sel, right), None)
                }
                Motion::Horizontal(right) => (layout.move_visual(display_active, right), None),
                Motion::Word(right) => (layout.move_word(display_active, right), None),
                Motion::LineEdge(end) => (layout.line_edge(display_active, end), None),
                Motion::Vertical(down) => {
                    let x = self.desired_x.get().or_else(|| {
                        layout
                            .caret_rect(display_active)
                            .map(|rect| rect.origin().x())
                    });
                    let caret = x.map_or(display_active, |x| {
                        layout.move_vertical(display_active, down, x)
                    });
                    (caret, x)
                }
                Motion::DocumentEdge(_) => (display_active, None),
            };
            (real_caret(masked.as_ref(), display_target), column)
        };
        let anchor = if extend { selection.anchor } else { caret };
        Ok(Some((
            EditCommand::Select(Selection {
                anchor,
                active: caret,
            }),
            column,
        )))
    }
}

fn resolved(command: EditCommand) -> Result<Option<(EditCommand, Option<f64>)>, UiError> {
    Ok(Some((command, None)))
}
