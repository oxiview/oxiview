//! Keyboard routing within the modal search editor.

use super::{PaletteState, sync_pill_and_rows};
use oxiview_core::{Action, KeyBinding, KeyChord, Keymap, NodeId, UiError, UiTree};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_widgets::TextField;
use std::rc::Rc;

pub(super) fn install_palette_navigation(
    tree: &mut UiTree,
    editor: NodeId,
    state: Rc<PaletteState>,
    field: &TextField,
) -> Result<(), UiError> {
    let mut shortcuts = Vec::new();
    for (key, action_id, desc) in [
        (
            KeyCode::ArrowDown,
            "oxiview.luminous.palette.next",
            state.language.text("Next command", "下一条命令"),
        ),
        (
            KeyCode::ArrowUp,
            "oxiview.luminous.palette.prev",
            state.language.text("Previous command", "上一条命令"),
        ),
        (
            KeyCode::Enter,
            "oxiview.luminous.palette.execute",
            state.language.text("Execute command", "执行命令"),
        ),
        (
            KeyCode::Escape,
            "oxiview.luminous.palette.dismiss",
            state.language.text("Dismiss palette", "关闭命令面板"),
        ),
    ] {
        let chord = KeyChord::logical(LogicalKey::Named(key), KeyModifiers::default());
        let binding = KeyBinding::new(action_id, [chord]);
        shortcuts.push(if matches!(key, KeyCode::ArrowDown | KeyCode::ArrowUp) {
            binding.repeatable()
        } else {
            binding
        });
        let st = Rc::clone(&state);
        let input = field.editor();
        tree.register_action(
            editor,
            Action::new(action_id, desc),
            move |_, _, commands| {
                if input
                    .try_borrow()
                    .is_ok_and(|e| e.presentation().marked.is_some())
                {
                    return;
                }
                match key {
                    KeyCode::ArrowDown => {
                        st.navigate_keyboard(1);
                        if let Some(list_id) = st.list_node.get() {
                            let sync = Rc::clone(&st);
                            commands.update(list_id, move |tree| sync_pill_and_rows(tree, &sync));
                        }
                    }
                    KeyCode::ArrowUp => {
                        st.navigate_keyboard(-1);
                        if let Some(list_id) = st.list_node.get() {
                            let sync = Rc::clone(&st);
                            commands.update(list_id, move |tree| sync_pill_and_rows(tree, &sync));
                        }
                    }
                    KeyCode::Enter => st.execute_selected(),
                    KeyCode::Escape => {
                        let _ = st.open.set_if_changed(false);
                    }
                    _ => {}
                }
            },
        )?;
    }
    shortcuts.push(KeyBinding::new(
        "oxiview.luminous.palette.dismiss",
        [KeyChord::logical(
            LogicalKey::Character("k".into()),
            KeyModifiers {
                meta: cfg!(target_os = "macos"),
                control: !cfg!(target_os = "macos"),
                ..Default::default()
            },
        )],
    ));
    if let Some(existing) = tree.keymap(editor)? {
        let preserved = existing
            .effective_bindings()
            .filter(|binding| {
                !shortcuts
                    .iter()
                    .any(|new| binding.sequence.starts_with(&new.sequence))
            })
            .cloned()
            .collect::<Vec<_>>();
        shortcuts.extend(preserved);
    }
    let keymap = Keymap::new(shortcuts).map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(editor, keymap)
}
