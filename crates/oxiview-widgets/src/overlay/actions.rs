//! Action entries and the anchored and pointer-invoked menus that present them.

use super::menu::{Menu, Row};
use crate::{IconName, theme::ensure_theme};
use oxiview_core::{PointerEventKind, View, node};
use oxiview_platform::PointerButton;
use oxiview_style::StylePatch;
use std::cell::RefCell;

/// A command or a non-interactive group divider in a floating action menu.
#[must_use]
pub struct MenuEntry(Option<ActionItem>);

struct ActionItem {
    label: String,
    icon: Option<IconName>,
    shortcut: Option<String>,
    destructive: bool,
    disabled: bool,
    on_select: Box<dyn FnMut()>,
}

impl MenuEntry {
    /// Creates a command invoked on the owning window thread after selection.
    pub fn item(label: impl Into<String>, on_select: impl FnMut() + 'static) -> Self {
        Self(Some(ActionItem {
            label: label.into(),
            icon: None,
            shortcut: None,
            destructive: false,
            disabled: false,
            on_select: Box::new(on_select),
        }))
    }

    /// Separates two groups of commands without participating in selection.
    pub fn separator() -> Self {
        Self(None)
    }

    /// Displays a vector icon before the command's label.
    pub fn icon(mut self, icon: IconName) -> Self {
        if let Some(item) = &mut self.0 {
            item.icon = Some(icon);
        }
        self
    }

    /// Displays a trailing keycap denoting the application's shortcut.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        if let Some(item) = &mut self.0 {
            item.shortcut = Some(shortcut.into());
        }
        self
    }

    /// Uses the semantic error color for a destructive command.
    pub fn destructive(mut self, destructive: bool) -> Self {
        if let Some(item) = &mut self.0 {
            item.destructive = destructive;
        }
        self
    }

    /// Disables activation and skips this command during keyboard navigation.
    pub fn disabled(mut self, disabled: bool) -> Self {
        if let Some(item) = &mut self.0 {
            item.disabled = disabled;
        }
        self
    }
}

/// An action menu anchored to a user-supplied trigger.
#[must_use]
pub struct DropdownMenu {
    trigger: View,
    entries: Vec<MenuEntry>,
}

impl DropdownMenu {
    /// Associates the trigger with commands in display order.
    pub fn new(trigger: View, entries: Vec<MenuEntry>) -> Self {
        Self { trigger, entries }
    }

    /// Builds a host containing the supplied focusable trigger and its popup.
    /// The trigger retains its intrinsic measurement while the menu is open.
    #[must_use = "mount the returned view to install the control"]
    pub fn view(self) -> View {
        action_menu(self.entries).anchored(self.trigger)
    }
}

/// A target region with a secondary-button action menu.
#[must_use]
pub struct ContextMenu {
    target: View,
    entries: Vec<MenuEntry>,
}

impl ContextMenu {
    /// Associates a target subtree with commands in display order.
    pub fn new(target: View, entries: Vec<MenuEntry>) -> Self {
        Self { target, entries }
    }

    /// Builds the target and opens its menu at the secondary press in logical window points.
    #[must_use = "mount the returned view to install the control"]
    pub fn view(self) -> View {
        let menu = action_menu(self.entries);
        // A passive ancestor observes bubbling presses without replacing target handlers.
        let region = node()
            .style_patch(StylePatch {
                hit_test: Some(false),
                ..Default::default()
            })
            .child(self.target)
            .on_pointer(move |event, _, commands| {
                if event.kind == PointerEventKind::Down
                    && event.button == Some(PointerButton::Secondary)
                {
                    let owner = event.current_target;
                    let point = event.position;
                    let menu = menu.clone();
                    commands.stop_propagation();
                    commands.update(owner, move |tree| menu.open_at(tree, owner, point));
                }
            });
        ensure_theme(region)
    }
}

fn action_menu(entries: Vec<MenuEntry>) -> Menu {
    let (rows, callbacks): (Vec<_>, Vec<_>) = entries
        .into_iter()
        .map(|entry| match entry.0 {
            None => (Row::Separator, None),
            Some(item) => (
                Row::item(item.label, item.icon, item.shortcut, item.disabled)
                    .destructive(item.destructive),
                Some(RefCell::new(item.on_select)),
            ),
        })
        .unzip();
    Menu::actions(rows, move |index| {
        if let Some(Some(callback)) = callbacks.get(index)
            && let Ok(mut invoke) = callback.try_borrow_mut()
        {
            invoke();
        }
    })
}
