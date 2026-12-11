//! Text field construction and synchronization with the retained editor.

use super::theme::ensure_theme;
use super::{px, reactive_ui_error, typography, ui_reactive_error, update_semantics};
use alert::Alert;
use oxiview_core::{Editable, NodeId, TextStyle, UiCommands, UiError, UiTree, View, node};
use oxiview_reactive::{Signal, effect, untrack};
use oxiview_style::{FlexDirection, LayoutPatch, Length, StylePatch, linear::TypeRole};
use oxiview_text::{EditMode, Editor};
use std::{cell::RefCell, rc::Rc};

mod alert;
mod shell;
pub(super) use shell::sync_focus;

const MIN_WIDTH: f64 = 50.;

/// Single-line M6 editing surface with a stable handle for the native input bridge.
#[derive(Clone)]
pub struct TextField {
    editable: Editable,
    pub(super) area_height: Option<f64>,
    placeholder: String,
    leading: Option<Rc<dyn Fn() -> View>>,
    trailing: Option<Rc<dyn Fn() -> View>>,
    validation: Rc<RefCell<Option<Validation>>>,
}

impl Default for TextField {
    fn default() -> Self {
        Self::new("")
    }
}

struct Validation {
    host: NodeId,
    style: TextStyle,
    explanation: Option<Alert>,
}

impl TextField {
    /// Semantic Action identifier for toggling password masking on a secure field.
    pub const TOGGLE_REVEAL_ACTION: &'static str = "text-field.toggle-reveal";

    /// Creates a field with its initial committed text.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self::with_mode(value, EditMode::SingleLine)
    }

    pub(super) fn with_mode(value: impl Into<String>, mode: EditMode) -> Self {
        Self {
            area_height: None,
            editable: Editable::new(value, mode),
            placeholder: String::new(),
            leading: None,
            trailing: None,
            validation: Rc::default(),
        }
    }

    /// Configures the initial hint shown while both committed text and IME preedit are empty.
    #[must_use]
    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Builds a fresh inline decoration before the editor at each mount.
    #[must_use]
    pub fn with_leading(mut self, decoration: impl Fn() -> View + 'static) -> Self {
        self.leading = Some(Rc::new(decoration));
        self
    }

    /// Builds a fresh inline decoration after the editor and before any validation icon,
    /// for example `.with_trailing(|| keycap("⌘F"))` when the button feature is enabled.
    #[must_use]
    pub fn with_trailing(mut self, decoration: impl Fn() -> View + 'static) -> Self {
        self.trailing = Some(Rc::new(decoration));
        self
    }

    /// Configures whether the field starts in read-only mode (focusable, selectable, copyable, non-mutating).
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.editable = self.editable.read_only(read_only);
        self
    }

    /// Configures whether the field masks entered text and blocks clipboard copy/cut.
    #[must_use]
    pub fn secure(mut self, secure: bool) -> Self {
        self.editable = self.editable.secure(secure);
        self
    }

    /// Returns whether the field is currently read-only.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.editable.is_read_only()
    }

    /// Returns whether the field currently masks text in secure mode.
    #[must_use]
    pub fn is_secure(&self) -> bool {
        self.editable.is_secure()
    }

    /// Updates read-only mode on the mounted editor and reports whether it changed.
    ///
    /// # Errors
    /// Returns a tree error if the mounted editing node cannot be updated.
    pub fn set_read_only(&self, tree: &mut UiTree, read_only: bool) -> Result<bool, UiError> {
        let Some(editor) = self.node() else {
            return Ok(false);
        };
        tree.set_editor_read_only(editor, read_only)
    }

    /// Updates secure masking on the mounted editor and reports whether it changed.
    ///
    /// # Errors
    /// Returns a tree error if the mounted editing node cannot be updated.
    pub fn set_secure(&self, tree: &mut UiTree, secure: bool) -> Result<bool, UiError> {
        let Some(editor) = self.node() else {
            return Ok(false);
        };
        tree.set_editor_secure(editor, secure)
    }

    /// Toggles password masking on the mounted editor without disturbing focus or selection.
    ///
    /// # Errors
    /// Returns a tree error if the mounted editing node cannot be updated.
    pub fn toggle_reveal(&self, tree: &mut UiTree) -> Result<bool, UiError> {
        self.set_secure(tree, !self.is_secure())
    }

    /// Replaces the hint on the mounted editor. An empty string clears it.
    ///
    /// # Errors
    /// Returns a tree error if the mounted editing node cannot be updated.
    pub fn set_placeholder(
        &self,
        tree: &mut UiTree,
        placeholder: impl Into<String>,
    ) -> Result<bool, UiError> {
        let Some(editor) = self.node() else {
            return Ok(false);
        };
        tree.set_editor_placeholder(editor, placeholder)
    }

    /// Returns the mounted editing node.
    #[must_use]
    pub fn node(&self) -> Option<NodeId> {
        self.editable.node()
    }

    /// Returns the window-thread model used for committed text and preedit.
    #[must_use]
    pub fn editor(&self) -> Rc<RefCell<Editor>> {
        self.editable.editor()
    }

    /// Builds the field and its validation host. Supply an associated visible label where appropriate.
    ///
    /// Use [Self::node] to address the editor inside this container.
    #[must_use = "mount the returned view to install the control"]
    pub fn view(&self, name: &str, style: TextStyle) -> View {
        let validation = self.validation.clone();
        let mut alert_style = typography(TextStyle::default(), TypeRole::BodySm);
        if style.family.is_some() {
            alert_style.family.clone_from(&style.family);
        }
        let shell = self.field(name, style);
        let area_height = self.area_height;
        ensure_theme(
            node()
                .theme_type("text-field-host")
                .style_patch(StylePatch {
                    layout: LayoutPatch {
                        min_width: Some(px(MIN_WIDTH)),
                        flex_grow: Some(1.),
                        flex_basis: Some(px(0.)),
                        flex_direction: Some(FlexDirection::Column),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_setup(move |tree, host| {
                    // A caller's final height declaration sizes the editing row even while
                    // a separate error caption occupies the next line.
                    let height = match tree.style(host)?.layout.height {
                        Length::Auto => px(area_height.unwrap_or(36.)),
                        Length::Percent(_) => Length::Percent(1.),
                        points => points,
                    };
                    tree.mount(
                        host,
                        shell.style_patch(StylePatch {
                            layout: LayoutPatch {
                                height: Some(height),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    )?;
                    *validation
                        .try_borrow_mut()
                        .map_err(|_| UiError::HandlerBusy)? = Some(Validation {
                        host,
                        style: alert_style,
                        explanation: None,
                    });
                    Ok(())
                }),
        )
    }

    /// Builds the single-line field with support for [Self::set_error].
    #[must_use = "mount the returned view to install the control"]
    pub fn view_with_validation(&self, name: &str, style: TextStyle) -> View {
        self.view(name, style)
    }

    /// Installs a callback invoked whenever committed text changes.
    #[must_use = "mount the returned view to install the control"]
    pub fn on_change(
        &self,
        view: View,
        callback: impl FnMut(&str, &UiTree, &mut UiCommands) + 'static,
    ) -> View {
        let field = self.clone();
        view.on_setup(move |tree, _| {
            let editor_id = field
                .node()
                .ok_or_else(|| UiError::View("TextField editor is not mounted".into()))?;
            tree.set_editor_commit_handler(editor_id, callback)
        })
    }

    /// Builds a single-line field two-way bound to `value` with IME-safe external staging.
    #[must_use = "mount the returned view to install the control"]
    pub fn bound_view(&self, name: &str, style: TextStyle, value: Signal<String>) -> View {
        self.bind_value(self.view(name, style), value)
    }

    /// Builds a validated single-line field two-way bound to `value` and reactive `error`.
    #[must_use = "mount the returned view to install the control"]
    pub fn bound_view_with_validation(
        &self,
        name: &str,
        style: TextStyle,
        value: Signal<String>,
        error: Signal<Option<String>>,
    ) -> View {
        let view = self.bind_value(self.view_with_validation(name, style), value);
        self.bind_error(view, error)
    }

    /// Binds validation error presentation to a reactive signal on the field.
    #[must_use = "mount the returned view to install the control"]
    pub fn bind_error(&self, view: View, error: Signal<Option<String>>) -> View {
        let field = self.clone();
        view.on_binding(move |host_id, sender| {
            effect(move || {
                let next = error.get()?;
                let field = field.clone();
                sender
                    .update(host_id, move |tree| field.set_error(tree, next.as_deref()))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    /// Binds availability to a reactive signal within the mounted node's scope.
    #[must_use = "mount the returned view to install the control"]
    pub fn bind_enabled(&self, view: View, enabled: Signal<bool>) -> View {
        let field = self.clone();
        view.on_binding(move |id, sender| {
            effect(move || {
                let is_enabled = enabled.get()?;
                let field = field.clone();
                sender
                    .update(id, move |tree| field.set_enabled(tree, is_enabled))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    fn bind_value(&self, view: View, value: Signal<String>) -> View {
        let setup_field = self.clone();
        let bind_field = self.clone();
        view.on_setup(move |tree, _| {
            let editor_id = setup_field
                .node()
                .ok_or_else(|| UiError::View("TextField editor is not mounted".into()))?;
            let initial = untrack(|| value.get()).map_err(ui_reactive_error)?;
            tree.set_editor_source(editor_id, initial)?;
            tree.set_editor_commit_handler(editor_id, move |committed, _, _| {
                let _ = value.set_if_changed(committed.to_owned());
            })
        })
        .on_binding(move |_, sender| {
            let editor_id = bind_field
                .node()
                .ok_or_else(|| UiError::View("TextField editor is not mounted".into()))?;
            effect(move || {
                let next = value.get()?;
                sender
                    .set_editor_source(editor_id, next)
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    /// Shows or clears a validation error on the field.
    /// The editable identity, input session and committed semantic value are preserved.
    ///
    /// # Errors
    /// Returns an error if the mounted field cannot be updated.
    pub fn set_error(&self, tree: &mut UiTree, message: Option<&str>) -> Result<(), UiError> {
        self.update_error(tree, message).map(|_| ())
    }

    pub(super) fn update_error(
        &self,
        tree: &mut UiTree,
        message: Option<&str>,
    ) -> Result<bool, UiError> {
        let Some(id) = self.node() else {
            return Ok(false);
        };
        let message = message.filter(|message| !message.is_empty());
        let mut validation = self
            .validation
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let validation = validation
            .as_mut()
            .ok_or_else(|| UiError::View("missing text field host".into()))?;
        let shell = shell::parent(tree, id)?;
        match (validation.explanation, message) {
            (None, Some(message)) => {
                let explanation = Alert::mount(
                    tree,
                    validation.host,
                    shell,
                    validation.style.clone(),
                    message,
                )?;
                validation.explanation = Some(explanation);
            }
            (Some(explanation), Some(message)) => {
                if explanation.message(tree)? == message {
                    return Ok(false);
                }
                explanation.set_message(tree, message)?;
            }
            (Some(explanation), None) => {
                explanation.remove(tree)?;
                validation.explanation = None;
            }
            (None, None) => return Ok(false),
        }
        update_semantics(tree, id, |sem| sem.invalid = message.is_some())?;
        shell::sync_focus(tree, id)?;
        Ok(true)
    }

    /// Publishes committed text as the semantic value, redacting secure fields.
    ///
    /// # Errors
    /// Returns an error if the editor is borrowed or the mounted semantics cannot be updated.
    pub fn sync_value(&self, tree: &mut UiTree) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            let source = if self.editable.is_secure() {
                String::new()
            } else {
                let model = self.editor();
                let model = model.try_borrow().map_err(|_| UiError::HandlerBusy)?;
                model.source().to_owned()
            };
            update_semantics(tree, id, |sem| sem.value = source)?;
        }
        Ok(())
    }

    /// Updates availability and lets the tree end its input session if needed.
    ///
    /// # Errors
    /// Returns an error if the tree cannot update input availability.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            let shell = shell::parent(tree, id)?;
            let target = tree
                .parent(shell)?
                .ok_or_else(|| UiError::View("missing text field host".into()))?;
            tree.set_disabled(target, !enabled)?;
        }
        Ok(())
    }
}
