//! Single-choice dropdown bound to an application Signal on the owning window thread.

use super::menu::{Menu, Row};
use crate::{Icon, IconName};
use oxiview_core::{NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{
    Alignment, Edges, LayoutPatch, Length, StylePatch, TransformOrigin,
    linear::{LinearMetrics, TypeRole},
};
use std::{cell::Cell, rc::Rc};

/// An application value and its presentation in a Select menu.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct SelectOption<T> {
    /// Application value written when the user confirms this choice.
    pub value: T,
    /// Visible and accessible option name.
    pub label: String,
    /// Optional decorative icon before the option name.
    pub icon: Option<IconName>,
    /// Whether input skips the option.
    pub disabled: bool,
}

impl<T> SelectOption<T> {
    /// Creates an enabled option.
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            icon: None,
            disabled: false,
        }
    }

    /// Adds a leading vector icon to the menu row.
    pub fn icon(mut self, name: IconName) -> Self {
        self.icon = Some(name);
        self
    }

    /// Sets the option's availability for pointer and keyboard selection.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn row(&self) -> Row {
        Row::item(self.label.clone(), self.icon, None, self.disabled)
    }
}

/// A window-thread dropdown whose displayed value tracks an application Signal.
///
/// The first matching option supplies the caption and checkmark. An unmatched
/// value displays the placeholder. Roaming through options preserves the value
/// until the user confirms a choice.
#[must_use]
pub struct Select<T> {
    value: Signal<T>,
    options: Vec<SelectOption<T>>,
    placeholder: String,
    label: String,
    disabled: bool,
}

impl<T> Select<T> {
    /// Binds a menu in declaration order to the supplied value.
    pub fn new(value: Signal<T>, options: Vec<SelectOption<T>>) -> Self {
        Self {
            value,
            options,
            placeholder: "Select…".into(),
            label: "Select".into(),
            disabled: false,
        }
    }

    /// Sets the caption for an application value with no matching option.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Sets the accessible name of the trigger, independently of its current value.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Sets the trigger's availability, including keyboard focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<T: Clone + PartialEq + 'static> Select<T> {
    /// Builds the focusable 32-logical-point trigger and its anchored options menu.
    pub fn view(self) -> View {
        let rows = self.options.iter().map(SelectOption::row).collect();
        let options: Rc<[SelectOption<T>]> = self.options.into();
        let choices = options.clone();
        let selected = Rc::new(Cell::new(None));
        let current = selected.clone();
        let value = self.value;
        let menu = Menu::selection(
            rows,
            move || current.get(),
            move |index| {
                if let Some(option) = choices.get(index) {
                    value
                        .set_if_changed(option.value.clone())
                        .map_err(|error| UiError::Reactive(error.to_string()))?;
                }
                Ok(())
            },
        );
        let popup = menu.clone();
        let caption = caption().on_setup(move |tree, caption| {
            let trigger = tree.parent(caption)?.ok_or(UiError::StaleNode)?;
            let sender = tree.scoped_command_sender(caption)?;
            effect(move || {
                let index =
                    value.with(|value| options.iter().position(|item| &item.value == value))?;
                selected.set(index);
                let title = index
                    .and_then(|i| options.get(i))
                    .map_or(&self.placeholder, |item| &item.label)
                    .clone();
                let popup = popup.clone();
                sender
                    .update(caption, move |tree| {
                        set_caption(tree, trigger, caption, index.is_some(), title)?;
                        popup.sync_selection(tree, index)
                    })
                    .map_err(|error| ReactiveError::User(error.to_string()))
            })
            .map(|_| ())
            .map_err(|error| UiError::Reactive(error.to_string()))
        });
        menu.anchored(trigger(self.label, self.disabled, caption))
    }
}

fn trigger(label: String, disabled: bool, caption: View) -> View {
    node()
        .theme_type("overlay-select")
        .style_patch(StylePatch {
            transform_origin: Some(TransformOrigin::CENTER),
            layout: LayoutPatch {
                height: Some(Length::Points(LinearMetrics::COMFORTABLE_CONTROL_MIN)),
                flex_shrink: Some(0.0),
                align_items: Some(Alignment::Center),
                border_width: Some(Edges::all(LinearMetrics::BORDER_WIDTH)),
                padding: Some(Edges {
                    left: Length::Points(LinearMetrics::SPACE_3),
                    right: Length::Points(LinearMetrics::SPACE_3),
                    ..Edges::all(Length::Points(0.0))
                }),
                column_gap: Some(Length::Points(LinearMetrics::SPACE_2)),
                ..Default::default()
            },
            ..Default::default()
        })
        .semantics(NodeSemantics::new(SemanticRole::ComboBox, label).with_expanded(false))
        .disabled(disabled)
        .child(caption)
        .child(
            Icon::new(IconName::ChevronDown)
                .size(LinearMetrics::ICON_SM)
                .view(),
        )
}

fn caption() -> View {
    let style = super::typography(TypeRole::LabelLg);
    text("", style)
        .ellipsis()
        .center_single_line_ink()
        .theme_type("overlay-select-label")
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                min_width: Some(Length::Points(0.0)),
                flex_grow: Some(1.0),
                ..Default::default()
            },
            ..Default::default()
        })
}

fn set_caption(
    tree: &mut UiTree,
    trigger: NodeId,
    caption: NodeId,
    matched: bool,
    title: String,
) -> Result<(), UiError> {
    tree.set_text(caption, &title)?;
    if matched {
        tree.set_theme_type(caption, "overlay-select-label")?;
    } else {
        tree.set_theme_variant(
            caption,
            "overlay-select-label",
            "overlay-select-placeholder",
        )?;
    }
    if let Some(mut semantics) = tree.semantics(trigger)?.cloned() {
        semantics.value = if matched { title } else { String::new() };
        tree.set_semantics(trigger, Some(semantics))?;
    }
    Ok(())
}
