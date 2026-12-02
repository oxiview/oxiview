//! Keeps the captured divider's cursor over the window for the duration of a drag.

use oxiview_core::{
    NodeId, OverlayOptions, OverlayPlacement, UiCommands, UiTree, ViewportPlacement,
};
use oxiview_style::{LayoutStyle, Length, Style};

pub(super) fn begin(commands: &mut UiCommands, holder: NodeId, tree: &UiTree) -> Option<NodeId> {
    // The platform samples the geometric hit, even when events route to a capture holder.
    // A transparent child surface carries the handle's resolved cursor past its pane limits.
    let style = Style {
        cursor: tree.style(holder).ok()?.cursor,
        layout: LayoutStyle {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Default::default()
        },
        ..Default::default()
    };
    let surface = commands.append(holder, style).ok()?;
    let placement = OverlayPlacement::Viewport(ViewportPlacement::center().padding(0.0));
    let overlay = OverlayOptions::default()
        .placement(placement)
        .restore_focus(false)
        .dismiss_on_escape(false)
        .dismiss_on_outside_press(false);
    commands.set_overlay(surface, Some(overlay));
    Some(surface)
}

pub(super) fn end(commands: &mut UiCommands, tree: &UiTree, surface: Option<NodeId>) {
    if let Some(surface) = surface {
        // A cancellation caused by unmount removes the child before queued work runs.
        commands.update(tree.root(), move |tree| {
            if tree.contains(surface) {
                tree.remove(surface)?;
            }
            Ok(())
        });
    }
}
