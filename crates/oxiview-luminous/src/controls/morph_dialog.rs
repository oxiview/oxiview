//! FLIP-morphed modal dialog with `OverlayLayer::Modal`, `shared_layout`, `presence_show`,
//! `ESC` / scrim dismissal, and automatic focus restoration.

use crate::controls::primitives::LuminousKeycap;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{
    FocusPolicy, NodeSemantics, OverlayOptions, OverlayPlacement, PresenceSpec, SemanticRole,
    UiError, View, ViewportPlacement, node, presence_show, text,
};
use oxiview_reactive::Signal;
use oxiview_style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow,
    Style,
    motion::{Easing, MotionSpec},
};
use std::{rc::Rc, time::Duration};

/// Modal dialog that morphs from a [`crate::ProximityRimCard`] via `shared_layout` FLIP
/// and exits smoothly through [`presence_show`], restoring focus on `ESC` or scrim click.
#[must_use]
pub struct FlipMorphDialog {
    palette: LuminousPalette,
    open: Signal<bool>,
    title: String,
    shared_layout_key: Option<String>,
    width: f64,
    dismissible: bool,
    close_label: Option<String>,
    overline: Option<String>,
    body_factory: Rc<dyn Fn() -> Result<View, UiError>>,
}

impl FlipMorphDialog {
    /// Creates a FLIP-morphing modal dialog bound to `open`.
    pub fn new(
        palette: LuminousPalette,
        open: Signal<bool>,
        title: impl Into<String>,
        body_factory: impl Fn() -> Result<View, UiError> + 'static,
    ) -> Self {
        Self {
            palette,
            open,
            title: title.into(),
            shared_layout_key: None,
            width: 520.0,
            dismissible: true,
            close_label: None,
            overline: None,
            body_factory: Rc::new(body_factory),
        }
    }

    /// Links this dialog card to a source card's `shared_layout` key for FLIP morphing.
    pub fn shared_layout_key(mut self, key: impl Into<String>) -> Self {
        self.shared_layout_key = Some(key.into());
        self
    }

    /// Sets the dialog card maximum width in logical points (default `520.0`).
    pub const fn width(mut self, width: f64) -> Self {
        self.width = width;
        self
    }

    /// Adds a localized dismiss button in the title bar in place of the passive keycap.
    pub fn close_button(mut self, label: impl Into<String>) -> Self {
        self.close_label = Some(label.into());
        self
    }

    /// Displays a short technical caption above the dialog title.
    pub fn overline(mut self, caption: impl Into<String>) -> Self {
        self.overline = Some(caption.into());
        self
    }

    /// Controls whether `ESC` and scrim clicks dismiss the dialog.
    pub const fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// Builds the retained [`View`] using `OverlayLayer::Modal` and [`presence_show`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let open = self.open;
        let title = self.title;
        let shared_key = self.shared_layout_key;
        let width = self.width;
        let dismissible = self.dismissible;
        let body_factory = self.body_factory;
        let close_label = self.close_label;

        let presence = PresenceSpec::new(
            MotionSpec::Spring(LuminousSprings::CARD_MORPH),
            MotionSpec::Timed {
                duration: Duration::from_millis(160),
                easing: Easing::cubic_bezier([0.23, 1., 0.32, 1.]).unwrap_or(Easing::EaseOut),
            },
        )
        .with_hidden_opacity(0.0)
        .with_hidden_scale(0.96)
        .with_hidden_blur(4.0);

        let options = OverlayOptions::modal()
            .placement(OverlayPlacement::Viewport(
                ViewportPlacement::center().padding(20.0),
            ))
            .scrim(Some(palette.scrim))
            .dismiss_on_escape(dismissible)
            .dismiss_on_outside_press(dismissible);

        // Overlay painting starts at the overlay node. Put Presence there so that
        // the card and its descendants share the same presentation transform.
        let dialog = NodeSemantics::new(SemanticRole::Dialog, &title);
        presence_show(open, presence, move || {
            let header = node()
                .style(header_style())
                .child(heading(palette, &title, self.overline.as_deref()))
                .child(if let Some(label) = &close_label {
                    crate::LuminousButton::new(palette, label)
                        .variant(crate::ButtonVariant::Secondary)
                        .on_click(move || {
                            let _ = open.set_if_changed(false);
                        })
                        .view()
                } else {
                    LuminousKeycap::new(palette, "ESC").view()
                });

            let body = (body_factory)()?;
            let mut card = node()
                .style(dialog_glass_style(palette, width))
                .child(header)
                .child(body);
            if let Some(key) = &shared_key {
                card = card
                    .shared_layout(key.clone(), MotionSpec::Spring(LuminousSprings::CARD_MORPH));
            }

            Ok(card.focusable(FocusPolicy::Programmatic))
        })
        .on_setup(|tree, id| tree.set_visible(id, false))
        .semantics(dialog)
        .overlay(options)
        .on_dismiss(move |_, _, _| {
            let _ = open.set_if_changed(false);
        })
    }
}

fn dialog_glass_style(palette: LuminousPalette, width: f64) -> Style {
    Style {
        background: palette.glass_fill,
        backdrop_blur: 24.0,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(16.0),
        overflow: Overflow::Clip,
        box_shadow: vec![BoxShadow {
            color: palette.catchlight,
            offset_x: 0.0,
            offset_y: 1.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        }],
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            width: Length::Points(width),
            max_width: Length::Percent(1.0),
            padding: Edges::all(Length::Points(20.0)),
            row_gap: Length::Points(14.0),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn heading(palette: LuminousPalette, title: &str, caption: Option<&str>) -> View {
    let mut label = luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary);
    if caption.is_some() {
        label.font_size = 20.;
    }
    let heading = text(title, label).semantics(NodeSemantics::new(SemanticRole::Heading, title));
    let Some(caption) = caption else {
        return heading;
    };
    let mut tint = palette;
    tint.text_secondary = palette.cyan;
    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                align_items: Alignment::Start,
                row_gap: Length::Points(8.),
                min_width: Length::Points(0.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            crate::StatusCapsule::new(tint, caption)
                .pulsing(false)
                .view(),
        )
        .child(heading)
}

fn header_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
