//! Centered window-modal surfaces and signal-controlled dialog content.

use super::typography;
use crate::theme::ensure_theme;
use oxiview_core::{
    FocusPolicy, NodeSemantics, OverlayOptions, OverlayPlacement, PointerEventKind, ScrollAxes,
    SemanticRole, UiError, View, ViewportPlacement, node, text,
};
use oxiview_platform::PointerButton;
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutPatch, Length, Overflow, StylePatch,
    linear::TypeRole,
};

/// A window-thread modal dialog. Closing it retains the body and footer for the next opening.
#[must_use]
pub struct Dialog {
    open: Signal<bool>,
    title: String,
    body: View,
    description: Option<String>,
    footer: Option<View>,
    dismissible: bool,
}

impl Dialog {
    /// Creates a centered dialog bound to the application's open state.
    pub fn new(open: Signal<bool>, title: impl Into<String>, body: View) -> Self {
        Self {
            open,
            title: title.into(),
            body,
            description: None,
            footer: None,
            dismissible: true,
        }
    }

    /// Displays supporting text between the title and body.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Places a custom action region below the body.
    pub fn footer(mut self, footer: View) -> Self {
        self.footer = Some(footer);
        self
    }

    /// Controls both Escape and backdrop dismissal. The owner can always close the dialog.
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// Builds a centered card with a modal focus scope and focus restoration on close.
    pub fn view(self) -> View {
        let open = self.open;
        let title = text(&self.title, typography(TypeRole::HeadlineMd))
            .theme_type("productivity-modal-title")
            .semantics(NodeSemantics::new(SemanticRole::Heading, &self.title));
        let mut panel = card(20.).auto_scroll(ScrollAxes::VERTICAL).child(title);
        if let Some(description) = self.description {
            panel = panel.child(
                text(&description, typography(TypeRole::BodyMd))
                    .theme_type("productivity-modal-description")
                    .semantics(NodeSemantics::new(SemanticRole::Label, description)),
            );
        }
        let panel = panel.child(self.body).children(self.footer);
        surface(open, self.title, panel, 440., self.dismissible)
    }
}

pub(super) fn ui_error(error: ReactiveError) -> UiError {
    UiError::Reactive(error.to_string())
}

pub(super) fn surface(
    open: Signal<bool>,
    title: String,
    panel: View,
    width: f64,
    dismissible: bool,
) -> View {
    let options = OverlayOptions::modal()
        .placement(OverlayPlacement::Viewport(
            ViewportPlacement::center().padding(0.),
        ))
        .scrim(None)
        .dismiss_on_escape(dismissible);
    let backdrop = node()
        .theme_type("productivity-modal-backdrop")
        .semantics(NodeSemantics::new(SemanticRole::Dialog, title))
        .overlay(options)
        .focusable(FocusPolicy::Programmatic)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Percent(1.)),
                height: Some(Length::Percent(1.)),
                align_items: Some(Alignment::Center),
                justify_content: Some(ContentAlignment::Center),
                padding: Some(Edges::all(Length::Points(16.))),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            node()
                .style_patch(StylePatch {
                    hit_test: Some(false),
                    layout: LayoutPatch {
                        flex_direction: Some(FlexDirection::Column),
                        width: Some(Length::Percent(1.)),
                        max_width: Some(Length::Points(width)),
                        max_height: Some(Length::Percent(1.)),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(panel),
        )
        // Install overlays while hidden. This preserves the current editor session
        // until the open signal actually activates the modal scope.
        .on_setup(|tree, id| tree.set_visible(id, false))
        .on_binding(move |id, sender| {
            let mut previous = false;
            effect(move || {
                let visible = open.get()?;
                if std::mem::replace(&mut previous, visible) == visible {
                    return Ok(());
                }
                sender
                    .update(id, move |tree| {
                        tree.set_visible(id, visible)?;
                        if visible && let Some(&card) = tree.children(id)?.first() {
                            super::enter(tree, card)?;
                        }
                        Ok(())
                    })
                    .map_err(|error| ReactiveError::User(error.to_string()))
            })
            .map(|_| ())
            .map_err(ui_error)
        })
        .on_dismiss(move |_, _, _| {
            let _ = open.set_if_changed(false);
        })
        .on_pointer(move |event, _, commands| {
            if dismissible
                && event.target == event.current_target
                && event.kind == PointerEventKind::Down
                && event.button == Some(PointerButton::Primary)
            {
                commands.stop_propagation();
                let _ = open.set_if_changed(false);
            }
        });
    ensure_theme(backdrop)
}

pub(super) fn card(padding: f64) -> View {
    node()
        .theme_type("productivity-modal-card")
        .style_patch(StylePatch {
            overflow: Some(Overflow::Clip),
            layout: LayoutPatch {
                width: Some(Length::Percent(1.)),
                max_height: Some(Length::Percent(1.)),
                flex_direction: Some(FlexDirection::Column),
                padding: Some(Edges::all(Length::Points(padding))),
                row_gap: Some(Length::Points(12.)),
                ..Default::default()
            },
            ..Default::default()
        })
}
