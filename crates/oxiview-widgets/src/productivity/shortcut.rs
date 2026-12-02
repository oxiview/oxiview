//! Window-scoped command palette shortcut and mounted owner lifetime.

use oxiview_core::{
    Action, KeyBinding, KeyChord, Keymap, NodeId, UiCommandSender, UiError, UiTree,
};
use oxiview_platform::{KeyModifiers, LogicalKey};
use oxiview_reactive::Signal;

const OPEN: &str = "oxiview.command_palette.open";

struct Palettes {
    owners: Vec<NodeId>,
    keymaps: Option<(Keymap, Keymap)>,
}

pub(super) fn install(tree: &mut UiTree, owner: NodeId, open: Signal<bool>) -> Result<(), UiError> {
    let root = tree.root();
    if let Some(palettes) = tree.attachment_mut::<Palettes>(root)? {
        palettes.owners.push(owner);
    } else {
        let keymaps = bind_window(tree, root)?;
        if !tree.actions(root)?.iter().any(|action| action.id == OPEN) {
            tree.register_action(
                root,
                Action::new(OPEN, "Open command palette"),
                |_, tree, commands| {
                    if let Ok(Some(palettes)) = tree.attachment::<Palettes>(tree.root())
                        && let Some(&owner) =
                            palettes.owners.iter().rev().find(|id| tree.contains(**id))
                    {
                        commands.invoke_action(owner, OPEN);
                    }
                },
            )?;
        }
        tree.set_attachment(
            root,
            Palettes {
                owners: vec![owner],
                keymaps,
            },
        )?;
    }
    tree.register_action(
        owner,
        Action::new(OPEN, "Open command palette"),
        move |_, _, _| {
            let _ = open.set_if_changed(true);
        },
    )?;
    let sender = tree.scoped_command_sender(root)?;
    tree.set_attachment(
        owner,
        ShortcutLease {
            owner,
            root,
            sender,
        },
    )?;
    Ok(())
}

fn bind_window(tree: &mut UiTree, root: NodeId) -> Result<Option<(Keymap, Keymap)>, UiError> {
    let before = tree.keymap(root)?.cloned().unwrap_or_default();
    let modifiers = KeyModifiers {
        meta: cfg!(target_os = "macos"),
        control: !cfg!(target_os = "macos"),
        ..Default::default()
    };
    let chord = KeyChord::logical(LogicalKey::Character("k".into()), modifiers);
    let mut defaults = before.clone();
    defaults
        .set_overrides([])
        .map_err(|error| UiError::View(error.to_string()))?;
    if before
        .effective_bindings()
        .chain(defaults.effective_bindings())
        .any(|binding| binding.action == OPEN || binding.sequence.first() == Some(&chord))
    {
        return Ok(None);
    }
    let added = KeyBinding::new(OPEN, [chord]);
    let mut installed = Keymap::new(defaults.effective_bindings().cloned().chain([added]))
        .map_err(|error| UiError::View(error.to_string()))?;
    installed
        .set_overrides(before.effective_bindings().cloned())
        .map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(root, installed.clone())?;
    Ok(Some((before, installed)))
}

#[must_use]
struct ShortcutLease {
    owner: NodeId,
    root: NodeId,
    sender: UiCommandSender,
}

impl Drop for ShortcutLease {
    fn drop(&mut self) {
        let Self { owner, root, .. } = *self;
        let _ = self.sender.update(root, move |tree| {
            let Some(palettes) = tree.attachment_mut::<Palettes>(root)? else {
                return Ok(());
            };
            palettes.owners.retain(|id| *id != owner);
            if palettes.owners.is_empty()
                && let Some(palettes) = tree.remove_attachment::<Palettes>(root)?
                && let Some((before, installed)) = palettes.keymaps
                && tree.keymap(root)? == Some(&installed)
            {
                // An application's subsequent shortcut edits take precedence.
                tree.set_keymap(root, before)?;
            }
            Ok(())
        });
    }
}
