//! Multiline native editing with a committed Unicode scalar count.

use super::{TextField, label, reactive_ui_error, ui_reactive_error};
use oxiview_core::{NodeId, TextStyle, UiError, UiTree, View};
use oxiview_reactive::{Signal, effect};
use oxiview_style::{Alignment, LayoutPatch, StylePatch, linear::TypeRole};
use oxiview_text::{EditMode, Editor};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Window-thread handle for a multiline editor with optional validation and character count.
#[derive(Clone)]
pub struct TextArea {
    field: TextField,
    limit: Option<usize>,
    counter: bool,
}

impl Default for TextArea {
    fn default() -> Self {
        Self::new("")
    }
}

impl TextArea {
    /// Creates a multiline editing surface with the supplied committed text.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        let mut field = TextField::with_mode(value, EditMode::MultiLine);
        field.area_height = Some(88.);
        Self {
            field,
            limit: None,
            counter: false,
        }
    }
    /// Supplies the hint shown while committed text and preedit are empty.
    #[must_use]
    pub fn with_placeholder(mut self, hint: impl Into<String>) -> Self {
        self.field = self.field.with_placeholder(hint);
        self
    }
    /// Sets the minimum shell height in logical points, with a 56-point lower bound.
    #[must_use]
    pub fn min_height(mut self, points: f64) -> Self {
        if points.is_finite() {
            self.field.area_height = Some(points.max(56.));
        }
        self
    }
    /// Limits committed text to this many Unicode scalar values.
    #[must_use]
    pub fn max_chars(mut self, limit: Option<usize>) -> Self {
        self.limit = limit;
        self
    }
    /// Configures whether the text area starts in read-only mode.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.field = self.field.read_only(read_only);
        self
    }
    /// Returns whether the text area is currently read-only.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.field.is_read_only()
    }
    /// Updates read-only mode on the mounted editor and reports whether it changed.
    ///
    /// # Errors
    /// Returns a tree error if the mounted editor cannot be updated.
    pub fn set_read_only(&self, tree: &mut UiTree, read_only: bool) -> Result<bool, UiError> {
        self.field.set_read_only(tree, read_only)
    }
    /// Shows the committed character count in the lower right corner.
    #[must_use]
    pub fn show_character_count(mut self, show: bool) -> Self {
        self.counter = show;
        self
    }
    /// Returns the mounted native editing target.
    #[must_use]
    pub fn node(&self) -> Option<NodeId> {
        self.field.node()
    }
    /// Returns the native editor and its composition state.
    #[must_use]
    pub fn editor(&self) -> Rc<RefCell<Editor>> {
        self.field.editor()
    }
    /// Updates the mounted placeholder.
    ///
    /// # Errors
    /// Returns a tree error if the editor is stale.
    pub fn set_placeholder(
        &self,
        tree: &mut UiTree,
        hint: impl Into<String>,
    ) -> Result<bool, UiError> {
        self.field.set_placeholder(tree, hint)
    }
    /// Changes the validation message and reports whether it changed.
    ///
    /// # Errors
    /// Returns a tree error if the editor or alert cannot be updated.
    pub fn set_error(&self, tree: &mut UiTree, message: Option<&str>) -> Result<bool, UiError> {
        self.field.update_error(tree, message)
    }
    /// Changes availability of the editor and its shell.
    ///
    /// # Errors
    /// Returns a tree error if the mounted host cannot be updated.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<bool, UiError> {
        let Some(id) = self.node() else {
            return Ok(false);
        };
        let was_disabled = tree.interaction_state(id)?.disabled;
        self.field.set_enabled(tree, enabled)?;
        Ok(was_disabled != tree.interaction_state(id)?.disabled)
    }
    /// Builds the editor and its inline validation host.
    #[must_use = "mount the returned view"]
    pub fn view(&self, name: &str, style: TextStyle) -> View {
        self.build(name, style, None)
    }
    /// Builds the same editor with inline validation support.
    #[must_use = "mount the returned view"]
    pub fn view_with_validation(&self, name: &str, style: TextStyle) -> View {
        self.view(name, style)
    }
    /// Binds committed text bidirectionally, staging external edits during preedit.
    #[must_use = "mount the returned view"]
    pub fn bound_view(&self, name: &str, style: TextStyle, value: Signal<String>) -> View {
        self.build(name, style, Some(value))
    }
    fn build(&self, name: &str, style: TextStyle, value: Option<Signal<String>>) -> View {
        let counter = Rc::new(Cell::new(None));
        let mut field = self.field.clone();
        let limit = self.limit;
        if self.counter {
            let target = counter.clone();
            field = field.with_trailing(move || {
                let target = target.clone();
                label("", TextStyle::default(), TypeRole::TabularSm, "area-count")
                    .style_patch(StylePatch {
                        layout: LayoutPatch {
                            align_self: Some(Some(Alignment::End)),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_setup(move |_, id| {
                        target.set(Some(id));
                        Ok(())
                    })
            });
        }
        let view = field.view(name, style);
        let mounted = field.clone();
        let target = counter.clone();
        let view = view.on_setup(move |tree, _| {
            let id = mounted
                .node()
                .ok_or_else(|| UiError::View("missing text area editor".into()))?;
            tree.set_editor_max_chars(id, limit)?;
            let model = mounted.editor();
            let initial = model
                .try_borrow()
                .map_err(|_| UiError::HandlerBusy)?
                .source()
                .to_owned();
            apply(tree, id, target.get(), &initial, limit, &mounted)?;
            tree.set_editor_commit_handler(id, move |source, _, commands| {
                if let Some(counter) = target.get() {
                    commands.set_text(counter, count(source, limit));
                }
                if let Some(value) = value {
                    let _ = value.set_if_changed(source.to_owned());
                }
            })
        });
        let Some(value) = value else { return view };
        view.on_binding(move |_, sender| {
            let id = field
                .node()
                .ok_or_else(|| UiError::View("missing text area editor".into()))?;
            let target = counter.get();
            effect(move || {
                let source = value.get()?;
                let next = limited(&source, limit);
                if next != source {
                    value.set_if_changed(next.to_owned())?;
                }
                let next = next.to_owned();
                let mounted = field.clone();
                sender
                    .update(id, move |tree| {
                        apply(tree, id, target, &next, limit, &mounted)
                    })
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }
}

fn limited(text: &str, limit: Option<usize>) -> &str {
    limit
        .and_then(|limit| text.char_indices().nth(limit))
        .map_or(text, |(end, _)| &text[..end])
}
fn count(text: &str, limit: Option<usize>) -> String {
    let n = text.chars().count();
    limit.map_or_else(|| n.to_string(), |limit| format!("{n} / {limit}"))
}
fn apply(
    tree: &mut UiTree,
    id: NodeId,
    counter: Option<NodeId>,
    source: &str,
    limit: Option<usize>,
    field: &TextField,
) -> Result<(), UiError> {
    let source = limited(source, limit);
    tree.set_editor_source(id, source)?;
    if let Some(counter) = counter {
        let model = field.editor();
        let model = model.try_borrow().map_err(|_| UiError::HandlerBusy)?;
        tree.set_text(counter, count(model.source(), limit))?;
    }
    Ok(())
}
