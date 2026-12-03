//! Window-thread single-choice groups with shared arrow navigation.

use super::{
    Handle,
    choice::{self, Axis, Navigation},
    label, px,
    theme::ensure_theme,
    ui_reactive_error, update_semantics,
};
use oxiview_core::{NodeSemantics, SemanticRole, TextStyle, UiError, View, node};
use oxiview_reactive::{Signal, untrack};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutPatch, StylePatch, linear::TypeRole,
};
use std::rc::Rc;

/// Arrangement of radio options in logical layout space.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioOrientation {
    /// Stack options top to bottom.
    #[default]
    Vertical,
    /// Place options side by side.
    Horizontal,
}

/// A labeled value offered by a radio group.
pub struct RadioOption<T> {
    value: T,
    label: String,
    description: Option<String>,
    disabled: bool,
}

impl<T> RadioOption<T> {
    /// Creates an enabled option.
    #[must_use]
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            description: None,
            disabled: false,
        }
    }
    /// Sets availability.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Adds explanatory text below the label.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

impl<T> RadioOption<T> {
    fn accessible_name(&self) -> String {
        self.description
            .as_ref()
            .map_or_else(|| self.label.clone(), |d| format!("{}. {d}", self.label))
    }

    fn labels(&self, typography: TextStyle) -> View {
        let mut labels = node()
            .style_patch(layout(LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                ..Default::default()
            }))
            .child(label(
                &self.label,
                typography.clone(),
                TypeRole::LabelLg,
                "toggle-label",
            ));
        if let Some(d) = &self.description {
            labels = labels.child(label(d, typography, TypeRole::BodyMd, "radio-description"));
        }
        labels
    }
}

/// A group of mutually exclusive choices backed by a window-thread signal.
pub struct RadioGroup<T> {
    selected: Signal<T>,
    options: Vec<RadioOption<T>>,
    orientation: RadioOrientation,
    label: String,
    disabled: bool,
}

impl<T: Clone + PartialEq + 'static> RadioGroup<T> {
    /// Creates a vertical group. Option values should be unique.
    #[must_use]
    pub fn new(selected: Signal<T>, options: Vec<RadioOption<T>>) -> Self {
        Self {
            selected,
            options,
            orientation: RadioOrientation::Vertical,
            label: String::new(),
            disabled: false,
        }
    }
    /// Sets the layout direction.
    #[must_use]
    pub fn orientation(mut self, orientation: RadioOrientation) -> Self {
        self.orientation = orientation;
        self
    }
    /// Sets the accessible group name.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    /// Sets group availability.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Builds the radio group and its roving tab stop.
    ///
    /// # Errors
    /// Returns an error if the selection signal or navigation keymap is unavailable.
    #[must_use = "mount the returned group"]
    pub fn view(self, typography: TextStyle) -> Result<View, UiError> {
        let selected = self.selected;
        let current = untrack(|| selected.get()).map_err(ui_reactive_error)?;
        let entries: Vec<_> = self
            .options
            .into_iter()
            .map(|option| {
                (
                    option,
                    Handle::default(),
                    Handle::default(),
                    Handle::default(),
                )
            })
            .collect();
        let entries = Rc::new(entries);
        let nav = Navigation::new(
            Axis::Both,
            entries
                .iter()
                .map(|(opt, row, ..)| (row.clone(), opt.disabled)),
        )?;
        let choices = entries.clone();
        let choose: Rc<dyn Fn(usize)> = Rc::new(move |index| {
            if let Some((opt, ..)) = choices.get(index) {
                let _ = selected.set_if_changed(opt.value.clone());
            }
        });
        let direction = match self.orientation {
            RadioOrientation::Vertical => FlexDirection::Column,
            RadioOrientation::Horizontal => FlexDirection::Row,
        };
        let mut group = node()
            .disabled(self.disabled)
            .semantics(NodeSemantics::new(SemanticRole::RadioGroup, self.label))
            .style_patch(layout(LayoutPatch {
                flex_direction: Some(direction),
                ..Default::default()
            }));
        let stop = |current: &T, entries: &[(RadioOption<T>, Handle, Handle, Handle)]| {
            entries
                .iter()
                .position(|(o, ..)| !o.disabled && &o.value == current)
                .or_else(|| entries.iter().position(|(o, ..)| !o.disabled))
        };
        let initial = stop(&current, &entries);
        for (index, (option, row, ring, dot)) in entries.iter().enumerate() {
            let active = option.value == current;
            let face = node()
                .theme_type("radio-option")
                .focusable(choice::focus_policy(initial == Some(index)))
                .semantics(
                    NodeSemantics::new(SemanticRole::Radio, option.accessible_name())
                        .with_checked(active.into()),
                )
                .style_patch(layout(LayoutPatch {
                    min_height: Some(px(28.)),
                    align_items: Some(Alignment::Center),
                    column_gap: Some(px(8.)),
                    ..Default::default()
                }))
                .child(mark(ring, dot, active))
                .child(option.labels(typography.clone()));
            group = group.child(row.mount(nav.item(face, index, &option.label, choose.clone())));
        }
        Ok(ensure_theme(choice::bind_selection(
            group,
            selected,
            move |tree, value| {
                let stop = stop(&value, &entries);
                for (i, (o, row, ring, dot)) in entries.iter().enumerate() {
                    if let (Some(id), Some(r), Some(d)) = (row.node(), ring.node(), dot.node()) {
                        let active = o.value == value;
                        tree.set_theme_type(r, ring_type(active))?;
                        tree.set_visible(d, active)?;
                        tree.set_focus_policy(id, choice::focus_policy(stop == Some(i)))?;
                        update_semantics(tree, id, |sem| sem.checked = Some(active.into()))?;
                    }
                }
                Ok(())
            },
        )))
    }
}

fn layout(layout: LayoutPatch) -> StylePatch {
    StylePatch {
        layout,
        ..Default::default()
    }
}
fn ring_type(active: bool) -> &'static str {
    if active {
        "radio-selected"
    } else {
        "radio-ring"
    }
}
fn mark(ring: &Handle, dot: &Handle, active: bool) -> View {
    ring.mount(
        node()
            .theme_type(ring_type(active))
            .style_patch(layout(LayoutPatch {
                width: Some(px(16.)),
                height: Some(px(16.)),
                border_width: Some(Edges::all(1.)),
                flex_shrink: Some(0.),
                align_items: Some(Alignment::Center),
                justify_content: Some(ContentAlignment::Center),
                ..Default::default()
            }))
            .child(
                dot.mount(
                    node()
                        .theme_type("radio-dot")
                        .style_patch(layout(LayoutPatch {
                            width: Some(px(6.)),
                            height: Some(px(6.)),
                            ..Default::default()
                        }))
                        .on_setup(move |tree, id| tree.set_visible(id, active)),
                ),
            ),
    )
}
