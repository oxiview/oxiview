use super::{Handle, activating, face, label, px, semantic, value};
use oxiview_base::{Affine, Point};
use oxiview_core::{FocusPolicy, NodeId, TextStyle, TextSystem, UiError, UiTree, View, node};
use oxiview_style::{
    Edges, LayoutPatch, Length, Position, StylePatch,
    linear::{LinearMetrics, TypeRole},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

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
        system: Rc<RefCell<TextSystem>>,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        self.view_of_kind(Kind::Standard, system, name, typography, callback)
    }

    /// Builds a filled button for the primary action with the same activation as [Self::view].
    pub fn primary_view(
        &self,
        system: Rc<RefCell<TextSystem>>,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        self.view_of_kind(Kind::Primary, system, name, typography, callback)
    }

    fn view_of_kind(
        &self,
        kind: Kind,
        system: Rc<RefCell<TextSystem>>,
        name: &str,
        typography: TextStyle,
        callback: impl FnMut() + 'static,
    ) -> View {
        let state = self.state.clone();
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
            .semantics(semantic("button", name, ""))
            .child(self.label.mount(label(
                system,
                name,
                typography,
                TypeRole::LabelLg,
                kind.label(),
            )))
            .on_mount(move |_| {
                state.set(State {
                    kind,
                    ..State::default()
                });
            }),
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
        value(tree, id, if loading { "loading" } else { "" })?;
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
