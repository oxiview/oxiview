//! Retained button behavior and reactive state bindings.

use super::theme::ensure_theme;
use super::{
    Handle, activating, face, label, px, reactive_ui_error, ui_reactive_error, update_semantics,
};
use oxiview_core::{
    FocusPolicy, NodeId, NodeSemantics, SemanticRole, TextStyle, UiError, UiTree, View, node,
};
use oxiview_reactive::{Signal, effect};
use oxiview_style::{
    Alignment, Edges, LayoutStyle, Style, StylePatch, TransformOrigin,
    linear::{LinearMetrics, TypeRole},
};
use std::{cell::Cell, rc::Rc, time::Duration};

const LOADING_PERIOD: Duration = Duration::from_millis(720);
const INDICATOR_GAP: f64 = 6.;

mod spinner;
use spinner::loading_indicator;

/// Builds a passive shortcut label in the Linear Precision monospace typeface.
///
/// The keycap and its text leave pointer input to the enclosing control.
#[must_use = "mount the returned view to display the shortcut"]
pub fn keycap(label_text: &str) -> View {
    ensure_theme(super::glyph::keycap::keycap(label_text))
}

#[derive(Clone, Copy, Default)]
enum Kind {
    #[default]
    Standard,
    Primary,
}

impl Kind {
    fn face(self) -> &'static str {
        match self {
            Self::Standard => "button",
            Self::Primary => "button-primary",
        }
    }

    fn loading_face(self) -> &'static str {
        match self {
            Self::Standard => "button-loading",
            Self::Primary => "button-primary-loading",
        }
    }

    fn static_press_face(self) -> &'static str {
        match self {
            Self::Standard => "button-static-press",
            Self::Primary => "button-primary-static-press",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Standard => "button-label",
            Self::Primary => "button-primary-label",
        }
    }
}

#[derive(Clone, Copy)]
struct State {
    kind: Kind,
    enabled: bool,
    loading_row: Option<NodeId>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            kind: Kind::Standard,
            enabled: true,
            loading_row: None,
        }
    }
}

/// Window-thread handle for a push button.
#[derive(Clone, Default)]
pub struct Button {
    face: Handle,
    label: Handle,
    state: Rc<Cell<State>>,
}

impl Button {
    /// Returns the identity recorded during mount.
    #[must_use]
    pub fn node(&self) -> Option<NodeId> {
        self.face.node()
    }

    /// Builds a neutral button activated by a primary click, Space or Enter.
    /// Pass [TextStyle::default] for the Linear Precision label typography.
    #[must_use = "mount the returned view to install the control"]
    pub fn view(
        &self,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        self.view_of_kind(Kind::Standard, name, typography, callback)
    }

    /// Builds a filled button for the primary action with the same activation as [Self::view].
    #[must_use = "mount the returned view to install the control"]
    pub fn primary_view(
        &self,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        self.view_of_kind(Kind::Primary, name, typography, callback)
    }

    /// Binds availability to a reactive signal within the mounted node's scope.
    #[must_use = "mount the returned view to install the control"]
    pub fn bind_enabled(&self, view: View, enabled: Signal<bool>) -> View {
        let button = self.clone();
        view.on_binding(move |id, sender| {
            effect(move || {
                let is_enabled = enabled.get()?;
                let button = button.clone();
                sender
                    .update(id, move |tree| button.set_enabled(tree, is_enabled))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    /// Binds loading state to a reactive signal within the mounted node's scope.
    #[must_use = "mount the returned view to install the control"]
    pub fn bind_loading(&self, view: View, loading: Signal<bool>) -> View {
        let button = self.clone();
        view.on_binding(move |id, sender| {
            effect(move || {
                let is_loading = loading.get()?;
                let button = button.clone();
                sender
                    .update(id, move |tree| button.set_loading(tree, is_loading))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    fn view_of_kind(
        &self,
        kind: Kind,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        let state = self.state.clone();
        ensure_theme(
            self.face.mount(
                activating(
                    face(
                        kind.face(),
                        FocusPolicy::Tab,
                        LinearMetrics::COMFORTABLE_CONTROL_MIN,
                        LinearMetrics::SPACE_3,
                        LinearMetrics::BORDER_WIDTH,
                    ),
                    name,
                    callback,
                )
                .semantics(NodeSemantics::new(SemanticRole::Button, name))
                .style_patch(StylePatch {
                    transform_origin: Some(TransformOrigin::CENTER),
                    ..Default::default()
                })
                .child(
                    self.label
                        .mount(label(name, typography, TypeRole::LabelLg, kind.label())),
                )
                .on_setup(move |tree, id| {
                    state.set(State {
                        kind,
                        ..State::default()
                    });
                    bind_reduced_press(tree, id, kind)
                }),
            ),
        )
    }

    /// Updates availability and lets the tree recover focus if needed.
    ///
    /// # Errors
    /// Returns a tree error if the mounted button cannot update its input state.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            let mut state = self.state.get();
            tree.set_disabled(id, !enabled || state.loading_row.is_some())?;
            state.enabled = enabled;
            self.state.set(state);
        }
        Ok(())
    }

    /// Shows a leading loading indicator beside the visible label and blocks repeated activation.
    /// The indicator stays still when the tree reduces motion.
    ///
    /// # Errors
    /// Returns a tree error if the indicator cannot be mounted, animated or removed.
    pub fn set_loading(&self, tree: &mut UiTree, loading: bool) -> Result<(), UiError> {
        let (Some(id), Some(label)) = (self.node(), self.label.node()) else {
            return Ok(());
        };
        let mut state = self.state.get();
        if loading == state.loading_row.is_some() {
            return Ok(());
        }
        if loading {
            let row = tree.mount(id, loading_row(state.kind)?)?;
            if let Err(error) = tree
                .reparent(row, id, 0)
                .and_then(|()| tree.reparent(label, row, 1))
            {
                tree.remove(row)?;
                return Err(error);
            }
            if let Err(error) = tree.set_disabled(id, true) {
                tree.reparent(label, id, 0)?;
                tree.remove(row)?;
                return Err(error);
            }
            state.loading_row = Some(row);
            tree.set_theme_variant(id, state.kind.face(), state.kind.loading_face())?;
        } else if let Some(row) = state.loading_row.take() {
            // Restore the same public-facing text node before disposing its temporary parent.
            tree.reparent(label, id, 0)?;
            tree.remove(row)?;
            tree.set_disabled(id, !state.enabled)?;
            tree.set_theme_type(id, state.kind.face())?;
        }
        update_semantics(tree, id, |sem| sem.busy = loading)?;
        self.state.set(state);
        Ok(())
    }
}

// The inline group borrows equal space from each side of the resting face padding.
// Its natural width contribution stays equal to the label's even before the first layout.
fn loading_row(kind: Kind) -> Result<View, UiError> {
    let margin = px(-(LinearMetrics::ICON_SM + INDICATOR_GAP) / 2.);
    Ok(node()
        .style(Style {
            hit_test: false,
            layout: LayoutStyle {
                align_items: Alignment::Center,
                column_gap: px(INDICATOR_GAP),
                margin: Edges {
                    left: margin,
                    right: margin,
                    ..Edges::all(px(0.))
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .child(loading_indicator(kind)?))
}

// Under Reduce Motion a held button keeps its pressed colors and ring at full size. Observe
// the interaction itself so keyboard activation and changes to the OS preference share a path.
fn bind_reduced_press(tree: &UiTree, face: NodeId, kind: Kind) -> Result<(), UiError> {
    let interaction = tree.interaction_signal(face)?;
    let preferences = tree.preference_signals();
    let sender = tree.scoped_command_sender(face)?;
    let static_press = Rc::new(Cell::new(false));
    effect(move || {
        let pressed = interaction.get()?.pressed;
        let system_reduced = preferences.reduced_motion()? == Some(true);
        if !pressed && !static_press.get() {
            return Ok(());
        }
        let static_press = Rc::clone(&static_press);
        sender
            .update(face, move |tree| {
                let reduced = system_reduced
                    || tree.reduced_motion_policy() == oxiview_core::ReducedMotionPolicy::Always;
                let active = tree.interaction_state(face)?.pressed && reduced;
                if active != static_press.get() {
                    if active {
                        tree.set_theme_variant(face, kind.face(), kind.static_press_face())?;
                    } else if !tree.semantics(face)?.is_some_and(|state| state.busy) {
                        tree.set_theme_type(face, kind.face())?;
                    }
                    static_press.set(active);
                }
                Ok(())
            })
            .map_err(reactive_ui_error)
    })
    .map(|_| ())
    .map_err(ui_reactive_error)
}
