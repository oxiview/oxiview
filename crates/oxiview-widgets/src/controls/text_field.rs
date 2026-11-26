use super::{label, px, semantic, typography, value};
use oxiview_core::{
    Editable, NodeId, TextStyle, TextSystem, UiError, UiTree, View, editable_text, node,
};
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

struct Validation {
    host: NodeId,
    system: Rc<RefCell<TextSystem>>,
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
    pub fn view(&self, system: Rc<RefCell<TextSystem>>, name: &str, style: TextStyle) -> View {
        self.field(system, name, style, true)
    }

    /// Builds a field that can show a validation message below the editor.
    ///
    /// Use [Self::node] to address the editor inside this container.
    pub fn view_with_validation(
        &self,
        system: Rc<RefCell<TextSystem>>,
        name: &str,
        style: TextStyle,
    ) -> View {
        let validation = self.validation.clone();
        let fonts = system.clone();
        let mut alert_style = typography(TextStyle::default(), TypeRole::BodySm);
        if style.family.is_some() {
            alert_style.family.clone_from(&style.family);
        }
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
            .child(self.field(system, name, style, false))
            .on_mount(move |host| {
                *validation.borrow_mut() = Some(Validation {
                    host,
                    system: fonts,
                    style: alert_style,
                    explanation: None,
                });
            })
    }

    fn field(
        &self,
        system: Rc<RefCell<TextSystem>>,
        name: &str,
        style: TextStyle,
        flex: bool,
    ) -> View {
        let editing = editable_text(
            system,
            self.editable.clone(),
            typography(style, TypeRole::BodyMd),
        )
        .theme_type(FIELD)
        .semantics(semantic("textbox", name, self.editor().borrow().source()))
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
            editing.on_mount(move |_| *validation.borrow_mut() = None)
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
                let explanation = tree.mount(
                    validation.host,
                    alert(validation.system.clone(), validation.style.clone(), message),
                )?;
                validation.explanation = Some(explanation);
            }
            (Some(explanation), Some(message)) => {
                tree.set_text(explanation, message)?;
                tree.set_semantics(explanation, Some(semantic("alert", message, "")))?;
            }
            (Some(explanation), None) => {
                tree.remove(explanation)?;
                validation.explanation = None;
            }
            (None, None) => {}
        }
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
            value(tree, id, model.source())?;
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

fn alert(system: Rc<RefCell<TextSystem>>, style: TextStyle, message: &str) -> View {
    label(
        system,
        message,
        style,
        TypeRole::BodySm,
        "text-field-validation",
    )
    .semantics(semantic("alert", message, ""))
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
