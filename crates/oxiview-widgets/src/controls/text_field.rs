//! Text field construction and synchronization with the retained editor.

use super::theme::ensure_theme;
use super::{label, px, reactive_ui_error, typography, ui_reactive_error, update_semantics};
use oxiview_core::{
    Editable, NodeId, NodeSemantics, SemanticRole, TextStyle, UiCommands, UiError, UiTree, View,
    editable_text, node,
};
use oxiview_reactive::{Signal, effect, untrack};
use oxiview_style::{
    Edges, FlexDirection, LayoutPatch, Overflow, StylePatch,
    linear::{LinearMetrics, TypeRole},
};
use oxiview_text::{EditMode, Editor};
use std::{cell::RefCell, rc::Rc};

const MIN_WIDTH: f64 = 50.;
const FIELD: &str = "text-field";
const ERROR_FIELD: &str = "text-field-error";

/// Single-line M6 editing surface with a stable handle for the native input bridge.
#[derive(Clone)]
pub struct TextField {
    editable: Editable,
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
    explanation: Option<NodeId>,
}

impl TextField {
    /// Creates a field with its initial committed text.
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            editable: Editable::new(value, EditMode::SingleLine),
            validation: Rc::default(),
        }
    }

    /// Returns the mounted editing node.
    pub fn node(&self) -> Option<NodeId> {
        self.editable.node()
    }

    /// Returns the window-thread model used for committed text and preedit.
    pub fn editor(&self) -> Rc<RefCell<Editor>> {
        self.editable.editor()
    }

    /// Builds the field. Supply an associated visible label where appropriate.
    pub fn view(&self, name: &str, style: TextStyle) -> View {
        ensure_theme(self.field(name, style, true))
    }

    /// Builds a field that can show a validation message below the editor.
    ///
    /// Use [Self::node] to address the editor inside this container.
    pub fn view_with_validation(&self, name: &str, style: TextStyle) -> View {
        let validation = self.validation.clone();
        let mut alert_style = typography(TextStyle::default(), TypeRole::BodySm);
        if style.family.is_some() {
            alert_style.family.clone_from(&style.family);
        }
        ensure_theme(
            node()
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
                .child(self.field(name, style, false))
                .on_setup(move |_, host| {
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

    /// Installs a callback invoked whenever committed text changes.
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
    pub fn bound_view(&self, name: &str, style: TextStyle, value: Signal<String>) -> View {
        self.bind_value(self.view(name, style), value)
    }

    /// Builds a validated single-line field two-way bound to `value` and reactive `error`.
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

    /// Binds validation error presentation to a reactive signal on a field built with [Self::view_with_validation].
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

    fn field(&self, name: &str, style: TextStyle, flex: bool) -> View {
        let initial_source = self
            .editor()
            .try_borrow()
            .map(|model| model.source().to_owned())
            .unwrap_or_default();
        let editing = editable_text(self.editable.clone(), typography(style, TypeRole::BodyMd))
            .theme_type(FIELD)
            .semantics(NodeSemantics::new(SemanticRole::TextBox, name).with_value(initial_source))
            .style_patch(StylePatch {
                overflow: Some(Overflow::Clip),
                layout: LayoutPatch {
                    height: Some(px(LinearMetrics::COMFORTABLE_CONTROL_MAX)),
                    min_width: Some(px(MIN_WIDTH)),
                    flex_grow: flex.then_some(1.),
                    flex_basis: flex.then_some(px(0.)),
                    flex_shrink: (!flex).then_some(0.),
                    border_width: Some(LinearMetrics::BORDER_WIDTH),
                    padding: Some(Edges {
                        left: px(LinearMetrics::SPACE_3),
                        right: px(LinearMetrics::SPACE_3),
                        top: px(LinearMetrics::SPACE_2 - LinearMetrics::BORDER_WIDTH),
                        bottom: px(LinearMetrics::SPACE_2 - LinearMetrics::BORDER_WIDTH),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            });
        if flex {
            let validation = self.validation.clone();
            editing.on_setup(move |_, _| {
                *validation
                    .try_borrow_mut()
                    .map_err(|_| UiError::HandlerBusy)? = None;
                Ok(())
            })
        } else {
            editing
        }
    }

    /// Shows or clears a validation error on a field built with [Self::view_with_validation].
    /// The editable identity, input session and committed semantic value are preserved.
    pub fn set_error(&self, tree: &mut UiTree, message: Option<&str>) -> Result<(), UiError> {
        let Some(id) = self.node() else {
            return Ok(());
        };
        let message = message.filter(|message| !message.is_empty());
        let mut validation = self
            .validation
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let Some(validation) = validation.as_mut() else {
            return if message.is_some() {
                Err(UiError::View(
                    "TextField validation requires view_with_validation".into(),
                ))
            } else {
                Ok(())
            };
        };
        match (validation.explanation, message) {
            (None, Some(message)) => {
                let explanation =
                    tree.mount(validation.host, alert(validation.style.clone(), message))?;
                validation.explanation = Some(explanation);
            }
            (Some(explanation), Some(message)) => {
                tree.set_text(explanation, message)?;
                tree.set_semantics(
                    explanation,
                    Some(NodeSemantics::new(SemanticRole::Alert, message)),
                )?;
            }
            (Some(explanation), None) => {
                tree.remove(explanation)?;
                validation.explanation = None;
            }
            (None, None) => {}
        }
        update_semantics(tree, id, |sem| sem.invalid = message.is_some())?;
        if message.is_some() {
            tree.set_theme_variant(id, FIELD, ERROR_FIELD)?;
        } else {
            tree.set_theme_type(id, FIELD)?;
        }
        Ok(())
    }

    /// Publishes committed text as the semantic value.
    pub fn sync_value(&self, tree: &mut UiTree) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            let model = self.editor();
            let model = model.try_borrow().map_err(|_| UiError::HandlerBusy)?;
            let source = model.source().to_owned();
            update_semantics(tree, id, |sem| sem.value = source)?;
        }
        Ok(())
    }

    /// Updates availability and lets the tree end its input session if needed.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            let target = self
                .validation
                .try_borrow()
                .map_err(|_| UiError::HandlerBusy)?
                .as_ref()
                .map_or(id, |validation| validation.host);
            tree.set_disabled(target, !enabled)?;
        }
        Ok(())
    }
}

fn alert(style: TextStyle, message: &str) -> View {
    label(message, style, TypeRole::BodySm, "text-field-validation")
        .semantics(NodeSemantics::new(SemanticRole::Alert, message))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                margin: Some(Edges {
                    top: px(LinearMetrics::SPACE_1),
                    ..Edges::all(px(0.))
                }),
                ..Default::default()
            },
            ..Default::default()
        })
}
