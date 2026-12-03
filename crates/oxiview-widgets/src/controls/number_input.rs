//! A window-thread numeric editor with committed formatting and bounded step actions.

use super::{
    TextField, label, px, reactive_ui_error, text_field::sync_focus, typography, ui_reactive_error,
};
use oxiview_core::{
    Action, FocusEventKind, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics,
    NumericSemantics, SemanticRole, TextStyle, UiError, UiTree, View, component, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_reactive::{Signal, effect, untrack};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, LayoutPatch, StylePatch, linear::TypeRole,
};
use std::ops::RangeInclusive;

/// A numeric text field whose steppers and keyboard actions update a shared value.
#[must_use]
pub struct NumberInput {
    model: Model,
    unit: String,
    label: String,
    disabled: bool,
}

#[derive(Clone, Copy)]
struct Model {
    value: Signal<f64>,
    min: f64,
    max: f64,
    step: f64,
    precision: usize,
}

impl NumberInput {
    /// Creates a bounded input. Reversed bounds are sorted and a lone finite endpoint is retained.
    pub fn new(value: Signal<f64>, range: RangeInclusive<f64>) -> Self {
        let (a, b) = range.into_inner();
        let (min, max) = match (a.is_finite(), b.is_finite()) {
            (true, true) => (a.min(b), a.max(b)),
            (true, false) => (a, a),
            (false, true) => (b, b),
            (false, false) => (0., 0.),
        };
        Self {
            model: Model {
                value,
                min,
                max,
                step: 1.,
                precision: 0,
            },
            unit: String::new(),
            label: "Value".into(),
            disabled: false,
        }
    }
    /// Sets a positive finite increment. Invalid increments use one.
    pub fn step(mut self, step: f64) -> Self {
        self.model.step = if step.is_finite() && step > 0. {
            step
        } else {
            1.
        };
        self
    }
    /// Sets the number of displayed decimal places, up to eight.
    pub fn precision(mut self, precision: usize) -> Self {
        self.model.precision = precision.min(8);
        self
    }
    /// Adds a trailing unit label.
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }
    /// Sets the accessible name.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    /// Sets availability for both editing and stepping.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Builds a single-line native editor and two compact stepper buttons.
    #[must_use = "mount the returned view"]
    pub fn view(self, style: TextStyle) -> View {
        component(move || {
            let model = self.model;
            let initial = untrack(|| model.value.get()).map_err(ui_reactive_error)?;
            let field =
                TextField::new(model.format(model.bound(initial))).with_trailing(move || {
                    let mut row = node().style_patch(StylePatch {
                        layout: LayoutPatch {
                            align_items: Some(Alignment::Center),
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                    if !self.unit.is_empty() {
                        row = row.child(label(
                            &self.unit,
                            TextStyle::default(),
                            TypeRole::TabularSm,
                            "area-count",
                        ));
                    }
                    row.child(model.button(-1., self.disabled))
                        .child(model.button(1., self.disabled))
                });
            let mut style = typography(style, TypeRole::TabularSm);
            style.tabular_nums = true;
            let view = field.view(&self.label, style).disabled(self.disabled);
            let setup = field.clone();
            let name = self.label;
            Ok(view
                .on_setup(move |tree, _| {
                    let id = editor_id(&setup)?;
                    model.keys(tree, id, &setup)?;
                    tree.set_semantics(
                        id,
                        Some(NodeSemantics::new(SemanticRole::SpinButton, name)),
                    )?;
                    let editor = setup.editor();
                    tree.set_focus_handler(id, move |event, _, commands| {
                        let editor = editor.clone();
                        let blur = event.kind == FocusEventKind::Blur;
                        commands.update(id, move |tree| {
                            if blur {
                                model.commit(tree, id, &editor)?;
                            }
                            sync_focus(tree, id)
                        });
                    })
                })
                .on_binding(move |_, sender| {
                    let id = editor_id(&field)?;
                    effect(move || {
                        let value = model.value.get()?;
                        let bounded = model.bound(value);
                        if bounded != value {
                            model.value.set_if_changed(bounded)?;
                        }
                        sender
                            .update(id, move |tree| model.display(tree, id, bounded))
                            .map_err(reactive_ui_error)
                    })
                    .map(|_| ())
                    .map_err(ui_reactive_error)
                }))
        })
    }
}

impl Model {
    fn bound(self, x: f64) -> f64 {
        if x.is_nan() {
            self.min
        } else {
            x.max(self.min).min(self.max)
        }
    }
    fn format(self, x: f64) -> String {
        format!("{:.*}", self.precision, x)
    }
    fn display(self, tree: &mut UiTree, id: NodeId, value: f64) -> Result<(), UiError> {
        let text = self.format(value);
        tree.set_editor_source(id, &text)?;
        super::update_semantics(tree, id, |sem| {
            sem.numeric = Some(NumericSemantics::new(value).range(self.min, self.max));
            sem.value = format!("{text}, step {}", self.step);
        })
    }
    fn commit(
        self,
        tree: &mut UiTree,
        id: NodeId,
        editor: &std::cell::RefCell<oxiview_text::Editor>,
    ) -> Result<(), UiError> {
        let editor = editor.try_borrow().map_err(|_| UiError::HandlerBusy)?;
        if editor.presentation().marked.is_some() {
            return Ok(());
        }
        let current = self.value.get().map_err(ui_reactive_error)?;
        let source = editor.source();
        // Leaving an untouched, rounded display must preserve the model's full precision.
        let next = if source == self.format(current) {
            current
        } else {
            source
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .unwrap_or(current)
        };
        drop(editor);
        let next = self.bound(next);
        self.value.set_if_changed(next).map_err(ui_reactive_error)?;
        self.display(tree, id, next)
    }
    fn step_by(self, n: f64) {
        if let Ok(current) = untrack(|| self.value.get()) {
            let _ = self
                .value
                .set_if_changed(self.bound(self.step.mul_add(n, self.bound(current))));
        }
    }
    fn button(self, n: f64, whole_disabled: bool) -> View {
        let (glyph, name) = if n < 0. {
            ("−", "Decrease")
        } else {
            ("+", "Increase")
        };
        node()
            .theme_type("number-step")
            .focusable(FocusPolicy::Programmatic)
            .semantics(NodeSemantics::new(SemanticRole::Button, name))
            .on_action(Action::new("number.step", name), move |_, _, _| {
                self.step_by(n);
            })
            .activate_with("number.step")
            .on_binding(move |id, sender| {
                effect(move || {
                    let x = self.bound(self.value.get()?);
                    let at_bound = if n < 0. { x <= self.min } else { x >= self.max };
                    sender
                        .update(id, move |tree| {
                            tree.set_disabled(id, at_bound)?;
                            tree.set_theme_type(
                                id,
                                if at_bound && !whole_disabled {
                                    "number-step-limit"
                                } else {
                                    "number-step"
                                },
                            )?;
                            Ok(())
                        })
                        .map_err(reactive_ui_error)
                })
                .map(|_| ())
                .map_err(ui_reactive_error)
            })
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    height: Some(px(30.)),
                    width: Some(px(26.)),
                    align_items: Some(Alignment::Center),
                    justify_content: Some(ContentAlignment::Center),
                    border_width: Some(Edges {
                        left: 1.,
                        ..Edges::all(0.)
                    }),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(label(
                glyph,
                TextStyle::default(),
                TypeRole::LabelLg,
                "number-step-label",
            ))
    }
    fn keys(self, tree: &mut UiTree, id: NodeId, field: &TextField) -> Result<(), UiError> {
        use KeyCode::{ArrowDown, ArrowUp, End, Enter, Home, PageDown, PageUp};
        let mut bindings: Vec<_> = tree
            .keymap(id)?
            .into_iter()
            .flat_map(Keymap::effective_bindings)
            .cloned()
            .collect();
        for (code, name) in [
            (ArrowUp, "number.increase"),
            (ArrowDown, "number.decrease"),
            (PageUp, "number.page-up"),
            (PageDown, "number.page-down"),
            (Home, "number.minimum"),
            (End, "number.maximum"),
            (Enter, "number.commit"),
        ] {
            let chord = KeyChord::logical(LogicalKey::Named(code), KeyModifiers::default());
            bindings.retain(|b| b.sequence != [chord.clone()]);
            bindings.push(KeyBinding::new(name, [chord]).repeatable());
            let editor = field.editor();
            tree.register_action(id, Action::new(name, name), move |_, _, commands| {
                let editor = editor.clone();
                commands.update(id, move |tree| {
                    if editor
                        .try_borrow()
                        .map_err(|_| UiError::HandlerBusy)?
                        .presentation()
                        .marked
                        .is_some()
                    {
                        return Ok(());
                    }
                    match code {
                        ArrowUp => self.step_by(1.),
                        ArrowDown => self.step_by(-1.),
                        PageUp => self.step_by(10.),
                        PageDown => self.step_by(-10.),
                        Home | End => {
                            self.value
                                .set_if_changed(if code == Home { self.min } else { self.max })
                                .map_err(ui_reactive_error)?;
                        }
                        _ => return self.commit(tree, id, &editor),
                    }
                    self.display(tree, id, self.value.get().map_err(ui_reactive_error)?)
                });
            })?;
        }
        tree.set_keymap(
            id,
            Keymap::new(bindings).map_err(|e| UiError::View(e.to_string()))?,
        )
    }
}
fn editor_id(field: &TextField) -> Result<NodeId, UiError> {
    field
        .node()
        .ok_or_else(|| UiError::View("missing number editor".into()))
}
