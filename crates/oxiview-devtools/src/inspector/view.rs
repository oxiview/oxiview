//! Top-level Inspector window view assembling the Linear Precision shell and four tabs.

use super::{
    InspectorCommand, InspectorSnapshot, InspectorTab,
    elements::{elements_tab, reactive_err, reactive_inline, reactive_view},
    performance::performance_tab,
    recording::recording_tab,
    signals::signals_tab,
    theme::{badge, column, flex_fill, install_theme, row, ui_text},
};
use oxiview_core::{NodeSemantics, SemanticRole, TextStyle, UiError, View, component};
use oxiview_reactive::{Signal, signal};
use oxiview_style::{
    Alignment, AppearanceMode, ContentAlignment, Edges, LayoutPatch, Length, Overflow, StylePatch,
    linear::TypeRole,
};
use oxiview_widgets::{TabItem, Tabs};
use std::rc::Rc;

/// Callbacks bridging user actions inside [`InspectorView`] to the hosting window or tests.
#[derive(Clone)]
pub struct InspectorCallbacks {
    on_command: Rc<dyn Fn(InspectorCommand)>,
    on_export_trace: Rc<dyn Fn(String)>,
}

impl Default for InspectorCallbacks {
    fn default() -> Self {
        Self {
            on_command: Rc::new(|_| {}),
            on_export_trace: Rc::new(|_| {}),
        }
    }
}

impl InspectorCallbacks {
    /// Creates callbacks with a command sink and a Chrome trace JSON export handler.
    #[must_use]
    pub fn new(
        on_command: impl Fn(InspectorCommand) + 'static,
        on_export_trace: impl Fn(String) + 'static,
    ) -> Self {
        Self {
            on_command: Rc::new(on_command),
            on_export_trace: Rc::new(on_export_trace),
        }
    }

    pub(super) fn send_command(&self, command: InspectorCommand) {
        (self.on_command)(command);
    }

    pub(super) fn export_trace(&self, json: String) {
        (self.on_export_trace)(json);
    }
}

/// Declarative Linear Precision Inspector view suitable for both the live Inspector window
/// and standalone headless snapshot tests.
#[must_use]
pub struct InspectorView {
    snapshot: Signal<InspectorSnapshot>,
    active_tab: Option<Signal<InspectorTab>>,
    appearance: Option<Signal<AppearanceMode>>,
    export_status: Option<Signal<Option<String>>>,
    callbacks: InspectorCallbacks,
}

impl InspectorView {
    /// Creates an Inspector view bound to a reactive [`InspectorSnapshot`] signal.
    pub fn new(snapshot: Signal<InspectorSnapshot>) -> Self {
        Self {
            snapshot,
            active_tab: None,
            appearance: None,
            export_status: None,
            callbacks: InspectorCallbacks::default(),
        }
    }

    /// Binds the active tab to an external reactive signal.
    pub fn active_tab(mut self, tab: Signal<InspectorTab>) -> Self {
        self.active_tab = Some(tab);
        self
    }

    /// Binds the Light/Dark appearance mode for custom-painted surfaces (DAG, Flamegraph).
    pub fn appearance(mut self, appearance: Signal<AppearanceMode>) -> Self {
        self.appearance = Some(appearance);
        self
    }

    /// Binds an optional status line displaying export results in Performance and Recording tabs.
    pub fn export_status(mut self, status: Signal<Option<String>>) -> Self {
        self.export_status = Some(status);
        self
    }

    /// Sets the command and export callbacks invoked by Inspector controls.
    pub fn callbacks(mut self, callbacks: InspectorCallbacks) -> Self {
        self.callbacks = callbacks;
        self
    }

    /// Builds the retained Inspector view for mounting on a [`oxiview_core::UiTree`].
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || {
            let tab = match self.active_tab {
                Some(sig) => sig,
                None => signal(InspectorTab::Elements).map_err(reactive_err)?,
            };
            let appearance = match self.appearance {
                Some(sig) => sig,
                None => signal(AppearanceMode::Light).map_err(reactive_err)?,
            };
            let export_status = match self.export_status {
                Some(sig) => sig,
                None => signal(None).map_err(reactive_err)?,
            };

            let header = inspector_header(self.snapshot, tab)?;
            let snapshot = self.snapshot;
            let callbacks = self.callbacks;

            let body = reactive_view(move || {
                let current = tab.get().map_err(reactive_err)?;
                Ok(match current {
                    InspectorTab::Elements => elements_tab(snapshot, callbacks.clone()),
                    InspectorTab::Signals => signals_tab(snapshot, appearance, callbacks.clone()),
                    InspectorTab::Performance => {
                        performance_tab(snapshot, appearance, export_status, callbacks.clone())
                    }
                    InspectorTab::Recording => {
                        recording_tab(snapshot, export_status, callbacks.clone())
                    }
                })
            });

            Ok(flex_fill(
                column(0.0)
                    .theme_type("inspector-shell")
                    .semantics(NodeSemantics::new(
                        SemanticRole::Region,
                        "oxiview Inspector",
                    ))
                    .style_patch(StylePatch {
                        layout: LayoutPatch {
                            width: Some(Length::Percent(100.0)),
                            height: Some(Length::Percent(100.0)),
                            ..Default::default()
                        },
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    })
                    .on_setup(|tree, _| {
                        install_theme(tree)?;
                        Ok(())
                    })
                    .child(header)
                    .child(flex_fill(body)),
            ))
        })
    }
}

fn inspector_header(
    snapshot: Signal<InspectorSnapshot>,
    active_tab: Signal<InspectorTab>,
) -> Result<View, UiError> {
    let tabs = Tabs::new(
        active_tab,
        vec![
            TabItem::new(InspectorTab::Elements, "Elements"),
            TabItem::new(InspectorTab::Signals, "Signals"),
            TabItem::new(InspectorTab::Performance, "Performance"),
            TabItem::new(InspectorTab::Recording, "Recording"),
        ],
    )
    .view("Inspector tabs", TextStyle::default())?;

    let window_badge = reactive_inline(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        Ok(badge(
            format!("Window #{}", snap.target_window.as_u64()),
            false,
        ))
    });

    Ok(row(12.0)
        .theme_type("inspector-header")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(44.0)),
                padding: Some(Edges::symmetric(Length::Points(12.0), Length::Points(0.0))),
                border_width: Some(Edges {
                    top: 0.0,
                    right: 0.0,
                    bottom: 1.0,
                    left: 0.0,
                }),
                align_items: Some(Alignment::Center),
                justify_content: Some(ContentAlignment::SpaceBetween),
                flex_shrink: Some(0.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            row(12.0)
                .child(ui_text(
                    "Inspector",
                    TypeRole::TitleSm,
                    "inspector-text-primary",
                ))
                .child(tabs),
        )
        .child(window_badge))
}
