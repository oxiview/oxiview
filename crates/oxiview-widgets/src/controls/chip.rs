//! Retained filter chips for independently selectable categories.

use super::checked::{CheckedControl, bind_checked, flip_signal};
use super::theme::ensure_theme;
use super::{Handle, face, label, px};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{FocusPolicy, NodeId, SemanticRole, TextStyle, UiError, UiTree, View, node};
use oxiview_reactive::Signal;
use oxiview_style::{
    LayoutPatch, StylePatch,
    linear::{LinearMetrics, TypeRole},
};

/// Window-thread handle for one category in a multi-select filter.
#[derive(Clone, Default)]
pub struct FilterChip {
    control: CheckedControl,
    label: Handle,
    dot: Handle,
}

impl FilterChip {
    /// Returns the mounted chip's node identity.
    #[must_use]
    pub fn node(&self) -> Option<NodeId> {
        self.control.node()
    }

    /// Builds a controlled filter. Activation proposes a new value to the callback.
    ///
    /// `dot_color` supplies the optional category marker in straight sRGB. The chip
    /// reserves six logical points for that marker in either checked state.
    #[must_use = "mount the returned view to install the control"]
    pub fn view(
        &self,
        name: &str,
        typography: TextStyle,
        dot_color: Option<Color>,
        checked: bool,
        callback: impl FnMut(bool) + 'static,
    ) -> View {
        let mut body = face(
            "filter-chip",
            FocusPolicy::Tab,
            26.,
            9.,
            LinearMetrics::BORDER_WIDTH,
        )
        .style_patch(StylePatch {
            layout: LayoutPatch {
                column_gap: Some(px(5.)),
                ..Default::default()
            },
            ..Default::default()
        });
        if checked {
            body = body.theme_variant("filter-chip", "filter-chip-selected");
        }
        if let Some(color) = dot_color {
            body = body.child(self.dot.mount(dot(color, checked)));
        }
        let text = label(name, typography, TypeRole::CodeSm, label_role(checked));
        let body = body.child(self.label.mount(text));
        ensure_theme(
            self.control
                .mount(body, SemanticRole::Checkbox, name, checked, callback),
        )
    }

    /// Builds a filter synchronized in both directions with the checked signal.
    ///
    /// `dot_color` supplies an optional straight sRGB category marker.
    #[must_use = "mount the returned view to install the control"]
    pub fn bound_view(
        &self,
        name: &str,
        typography: TextStyle,
        dot_color: Option<Color>,
        checked: Signal<bool>,
    ) -> View {
        let chip = self.clone();
        bind_checked(
            checked,
            |initial| self.view(name, typography, dot_color, initial, flip_signal(checked)),
            move |tree, next| chip.set_checked(tree, next),
        )
    }

    /// Updates the mounted face, marker and accessible checked state.
    ///
    /// # Errors
    /// Returns the tree error if a mounted node cannot be updated.
    pub fn set_checked(&self, tree: &mut UiTree, checked: bool) -> Result<(), UiError> {
        self.control.set_checked(tree, checked, |tree, id| {
            if checked {
                tree.set_theme_variant(id, "filter-chip", "filter-chip-selected")?;
            } else {
                tree.set_theme_type(id, "filter-chip")?;
            }
            if let Some(label) = self.label.node() {
                tree.set_theme_type(label, label_role(checked))?;
            }
            if let Some(dot) = self.dot.node()
                && tree.children(id)?.contains(&dot)
            {
                tree.set_theme_type(dot, dot_role(checked))?;
            }
            Ok(())
        })
    }

    /// Enables or disables pointer, keyboard and accessibility activation.
    ///
    /// # Errors
    /// Returns the tree error if the mounted chip cannot be updated.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        self.control.set_enabled(tree, enabled)
    }
}

fn label_role(checked: bool) -> &'static str {
    if checked {
        "filter-chip-label-selected"
    } else {
        "filter-chip-label"
    }
}

fn dot_role(checked: bool) -> &'static str {
    if checked {
        "filter-chip-dot-selected"
    } else {
        "filter-chip-dot"
    }
}

fn dot(color: Color, checked: bool) -> View {
    node()
        .theme_type(dot_role(checked))
        .style_patch(StylePatch {
            background: Some(color),
            border_radii: Some(CornerRadii::uniform(3.)),
            hit_test: Some(false),
            layout: LayoutPatch {
                width: Some(px(6.)),
                height: Some(px(6.)),
                flex_shrink: Some(0.),
                ..Default::default()
            },
            ..Default::default()
        })
}
