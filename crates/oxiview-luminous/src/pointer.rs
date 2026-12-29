//! Node-owned visual feedback for pointer events on the window thread.
//!
//! The tree delivers Leave and Cancel before unmounting a subtree. Their visual
//! updates drain afterwards and must expire with the target. Explicit actions,
//! model changes and input routing keep ordinary command semantics.

use oxiview_core::{NodeId, UiCommandSender, UiCommands, UiError, UiTree};
use oxiview_style::Style;

pub(crate) fn set_style(tree: &UiTree, commands: &mut UiCommands, id: NodeId, style: Style) {
    queue(tree, commands, id, |sender| sender.set_style(id, style));
}

pub(crate) fn wake(tree: &UiTree, commands: &mut UiCommands, id: NodeId) {
    queue(tree, commands, id, |sender| {
        sender.wake_animation_driver(id)
    });
}

pub(crate) fn update(
    tree: &UiTree,
    commands: &mut UiCommands,
    id: NodeId,
    apply: impl FnOnce(&mut UiTree) -> Result<(), UiError> + 'static,
) {
    queue(tree, commands, id, |sender| sender.update(id, apply));
}

fn queue(
    tree: &UiTree,
    commands: &mut UiCommands,
    id: NodeId,
    send: impl FnOnce(UiCommandSender) -> Result<(), UiError>,
) {
    if let Err(error) = tree.scoped_command_sender(id).and_then(send) {
        // Surface invalid targets and enqueue errors through the caller's batch.
        commands.update(id, move |_| Err(error));
    }
}
