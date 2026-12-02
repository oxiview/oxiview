//! Window command search with a native editor, ranked results, and shared command activation.

mod results;

use super::modal::{card, surface, ui_error};
use super::typography;
use crate::{Icon, IconName, controls::TextField, keycap};
use oxiview_core::{
    Action, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics, SemanticRole,
    UiCommands, UiError, UiTree, View, component, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{LayoutPatch, Length, Position, StylePatch, linear::TypeRole};
use results::Results;
use std::{collections::HashSet, rc::Rc};

/// One uniquely identified command and its window-thread execution callback.
#[derive(Clone)]
#[must_use]
pub struct CommandItem {
    /// Stable application-defined command identifier, unique within the palette.
    pub id: String,
    /// Visible, searchable command name.
    pub title: String,
    /// Optional category displayed next to the command.
    pub group: Option<String>,
    /// Optional leading icon.
    pub icon: Option<IconName>,
    /// Optional display-only keyboard shortcut.
    pub shortcut: Option<String>,
    /// Callback shared by pointer and keyboard activation.
    pub on_execute: Rc<dyn Fn()>,
}

impl CommandItem {
    /// Creates a command. Empty and duplicate identifiers are rejected at mount.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        on_execute: impl Fn() + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            group: None,
            icon: None,
            shortcut: None,
            on_execute: Rc::new(on_execute),
        }
    }

    /// Adds a visible category.
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Adds a decorative leading icon.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a trailing shortcut keycap.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
}

/// A window-local, searchable command list opened by the platform's primary K shortcut.
#[must_use]
pub struct CommandPalette {
    open: Signal<bool>,
    items: Vec<CommandItem>,
}

impl CommandPalette {
    /// Binds the modal palette to an open state and takes commands in display order.
    pub fn new(open: Signal<bool>, items: Vec<CommandItem>) -> Self {
        Self { open, items }
    }

    /// Builds a shortcut host and a fresh search session for each opening.
    pub fn view(self) -> View {
        let open = self.open;
        let items: Rc<[CommandItem]> = self.items.into();
        let catalog = Rc::clone(&items);
        node()
            .child(component(move || session(open, items)))
            .style_patch(StylePatch {
                hit_test: Some(false),
                layout: LayoutPatch {
                    position: Some(Position::Absolute),
                    width: Some(Length::Points(0.)),
                    height: Some(Length::Points(0.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_setup(move |tree, owner| {
                let mut ids = HashSet::new();
                for item in catalog.iter() {
                    if item.id.trim().is_empty() {
                        return Err(UiError::InvalidAction);
                    }
                    if !ids.insert(&item.id) {
                        return Err(UiError::DuplicateKey);
                    }
                }
                super::shortcut::install(tree, owner, open)
            })
    }
}

fn session(open: Signal<bool>, items: Rc<[CommandItem]>) -> Result<View, UiError> {
    let results = Results::new(open, items).map_err(ui_error)?;
    let field = TextField::default()
        .with_placeholder("Search commands…")
        .with_leading(|| Icon::new(IconName::Search).size(16.).view())
        .with_trailing(|| keycap("Esc"));
    let search = field
        .view("Search commands", typography(TypeRole::BodyMd))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(44.)),
                flex_grow: Some(0.),
                flex_shrink: Some(0.),
                flex_basis: Some(Length::Auto),
                ..Default::default()
            },
            ..Default::default()
        });
    let filter = results.clone();
    let editor = field.clone();
    let search = field.on_change(search, move |query, _, commands| {
        if let Some(id) = editor.node() {
            let results = filter.clone();
            let query = query.to_owned();
            commands.update(id, move |tree| results.on_query(tree, &query));
        }
    });
    let panel = card(12.)
        .theme_variant("productivity-modal-card", "productivity-command-card")
        .child(search)
        .child(results.view());
    Ok(surface(open, "Command palette".into(), panel, 560., true)
        .focusable(FocusPolicy::None)
        .on_setup(move |tree, _| {
            let editor = field.node().ok_or(UiError::StaleNode)?;
            tree.set_semantics(
                editor,
                Some(NodeSemantics::new(
                    SemanticRole::SearchBox,
                    "Search commands",
                )),
            )?;
            install_navigation(tree, editor, results.clone())?;
            let sender = tree.scoped_command_sender(editor)?;
            effect(move || {
                if !open.get()? {
                    let results = results.clone();
                    sender
                        .update(editor, move |tree| {
                            tree.set_editor_source(editor, "")?;
                            results.reset().map_err(ui_error)?;
                            results.scroll_to_start(tree)
                        })
                        .map_err(|e| ReactiveError::User(e.to_string()))?;
                }
                Ok(())
            })
            .map(|_| ())
            .map_err(ui_error)
        }))
}

fn install_navigation(tree: &mut UiTree, editor: NodeId, results: Results) -> Result<(), UiError> {
    let mut shortcuts = Vec::new();
    for (key, action, description) in [
        (KeyCode::ArrowDown, "oxiview.palette.next", "Next command"),
        (
            KeyCode::ArrowUp,
            "oxiview.palette.previous",
            "Previous command",
        ),
        (
            KeyCode::Enter,
            "oxiview.palette.execute",
            "Execute selected command",
        ),
        (
            KeyCode::Escape,
            "oxiview.palette.cancel",
            "Clear search or close palette",
        ),
    ] {
        let chord = KeyChord::logical(LogicalKey::Named(key), KeyModifiers::default());
        let binding = KeyBinding::new(action, [chord]);
        shortcuts.push(if matches!(key, KeyCode::ArrowDown | KeyCode::ArrowUp) {
            binding.repeatable()
        } else {
            binding
        });
        let results = results.clone();
        tree.register_action(
            editor,
            Action::new(action, description),
            move |_, _, commands| {
                handle_key(key, editor, &results, commands);
            },
        )?;
    }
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

fn handle_key(key: KeyCode, editor: NodeId, results: &Results, commands: &mut UiCommands) {
    let results = results.clone();
    commands.update(editor, move |tree| {
        match key {
            KeyCode::ArrowDown | KeyCode::ArrowUp => {
                if let Some(row) = results
                    .navigate(key == KeyCode::ArrowUp)
                    .map_err(ui_error)?
                {
                    tree.reveal_node(row)?;
                }
            }
            KeyCode::Enter => results.confirm().map_err(ui_error)?,
            KeyCode::Escape => {
                if results.has_query() {
                    tree.set_editor_source(editor, "")?;
                    results.on_query(tree, "")?;
                } else {
                    results.close().map_err(ui_error)?;
                }
            }
            _ => {}
        }
        Ok(())
    });
}
