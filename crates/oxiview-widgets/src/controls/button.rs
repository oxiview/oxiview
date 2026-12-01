//! Retained button behavior and reactive state bindings.

use super::theme::ensure_theme;
use super::{
    Handle, activating, face, label, px, reactive_ui_error, ui_reactive_error, update_semantics,
};
use oxiview_base::{Affine, Point};
use oxiview_core::{
    FocusPolicy, NodeId, NodeSemantics, SemanticRole, TextStyle, UiError, UiTree, View, node,
};
use oxiview_reactive::{Signal, effect};
use oxiview_style::{
    Edges, LayoutPatch, Length, Position, StylePatch,
    linear::{LinearMetrics, TypeRole},
};
use std::{cell::Cell, rc::Rc, time::Duration};

const LOADING_PERIOD: Duration = Duration::from_millis(900);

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

    fn label(self) -> &'static str {
        match self {
            Self::Standard => "button-label",
            Self::Primary => "button-primary-label",
        }
    }

    fn indicator(self) -> &'static str {
        match self {
            Self::Standard => "button-loading-indicator",
            Self::Primary => "button-primary-loading-indicator",
        }
    }
}

#[derive(Clone, Copy)]
struct State {
    kind: Kind,
    enabled: bool,
    indicator: Option<NodeId>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            kind: Kind::Standard,
            enabled: true,
            indicator: None,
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
    pub fn node(&self) -> Option<NodeId> {
        self.face.node()
    }

    /// Builds a neutral button activated by a primary click, Space or Enter.
    /// Pass [TextStyle::default] for the Linear Precision label typography.
    pub fn view(
        &self,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        self.view_of_kind(Kind::Standard, name, typography, callback)
    }

    /// Builds a filled button for the primary action with the same activation as [Self::view].
    pub fn primary_view(
        &self,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        self.view_of_kind(Kind::Primary, name, typography, callback)
    }

    /// Binds availability to a reactive signal within the mounted node's scope.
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
                .child(
                    self.label
                        .mount(label(name, typography, TypeRole::LabelLg, kind.label())),
                )
                .on_setup(move |_, _| {
                    state.set(State {
                        kind,
                        ..State::default()
                    });
                    Ok(())
                }),
            ),
        )
    }

    /// Updates availability and lets the tree recover focus if needed.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            let mut state = self.state.get();
            tree.set_disabled(id, !enabled || state.indicator.is_some())?;
            state.enabled = enabled;
            self.state.set(state);
        }
        Ok(())
    }

    /// Shows the loading indicator, preserves the label's space, and blocks repeated activation.
    /// The indicator stays still when the tree reduces motion.
    pub fn set_loading(&self, tree: &mut UiTree, loading: bool) -> Result<(), UiError> {
        let (Some(id), Some(label)) = (self.node(), self.label.node()) else {
            return Ok(());
        };
        let mut state = self.state.get();
        if loading == state.indicator.is_some() {
            return Ok(());
        }
        tree.style(label)?;
        if loading {
            let indicator = tree.mount(id, loading_indicator(state.kind.indicator()))?;
            let center = LinearMetrics::ICON_SM / 2.;
            let start = tree
                .set_repeating_rotation(indicator, Point::new(center, center), LOADING_PERIOD)
                .and_then(|_| tree.set_disabled(id, true));
            if let Err(error) = start {
                tree.remove(indicator)?;
                return Err(error);
            }
            state.indicator = Some(indicator);
            tree.set_composite(label, Affine::IDENTITY, 0.)?;
            tree.set_theme_variant(id, state.kind.face(), state.kind.loading_face())?;
        } else if let Some(indicator) = state.indicator.take() {
            tree.remove(indicator)?;
            tree.clear_composite(label)?;
            tree.set_disabled(id, !state.enabled)?;
            tree.set_theme_type(id, state.kind.face())?;
        }
        update_semantics(tree, id, |sem| sem.busy = loading)?;
        self.state.set(state);
        Ok(())
    }
}

fn loading_indicator(widget: &'static str) -> View {
    let size = LinearMetrics::ICON_SM;
    let center = size / 2.;
    let stroke = LinearMetrics::ICON_STROKE;
    node()
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                width: Some(px(size)),
                height: Some(px(size)),
                ..Default::default()
            },
            ..Default::default()
        })
        .children((0..8).map(|index| {
            let angle = f64::from(index) * std::f64::consts::FRAC_PI_4;
            let (sin, cos) = angle.sin_cos();
            let radius = center - stroke / 2.;
            node().theme_type(widget).style_patch(StylePatch {
                hit_test: Some(false),
                opacity: Some(f64::from(index + 1) / 8.),
                layout: LayoutPatch {
                    position: Some(Position::Absolute),
                    width: Some(px(stroke)),
                    height: Some(px(stroke)),
                    inset: Some(Edges {
                        left: px(center + radius * cos - stroke / 2.),
                        top: px(center + radius * sin - stroke / 2.),
                        ..Edges::all(Length::Auto)
                    }),
                    ..Default::default()
                },
                ..Default::default()
            })
        }))
}
