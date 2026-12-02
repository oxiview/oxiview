//! Window-local floating controls with adaptive Linear Precision surfaces.

mod actions;
mod menu;
mod select;
mod tooltip;

pub use actions::{ContextMenu, DropdownMenu, MenuEntry};
pub use select::{Select, SelectOption};
pub use tooltip::Tooltip;

use oxiview_core::{NodeId, TextStyle, UiCommandSender, UiError, UiTree, linear_text_style};
use oxiview_style::linear::{LinearPalette, TypeRole};

fn typography(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, LinearPalette::light().text_primary);
    // Applications using only the bundled headless face still get shaped labels.
    if let Some(family) = &mut style.family {
        family.push_str(r#", "Noto Sans""#);
    }
    style
}

// Measured targets must stay leaves. Their sibling surface follows the control's
// lifetime even when the application removes just the supplied target.
fn remove_with_target(tree: &mut UiTree, target: NodeId, transient: NodeId) -> Result<(), UiError> {
    let sender = tree.scoped_command_sender(transient)?;
    tree.set_attachment(target, OwnedSurface { transient, sender })?;
    Ok(())
}

struct OwnedSurface {
    transient: NodeId,
    sender: UiCommandSender,
}

impl Drop for OwnedSurface {
    fn drop(&mut self) {
        let _ = self.sender.remove(self.transient);
    }
}
