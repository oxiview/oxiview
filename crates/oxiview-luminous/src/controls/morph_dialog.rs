//! FLIP-morphed modal dialog with `OverlayLayer::Modal`, `shared_layout`, `presence_show`,
//! `ESC` / scrim dismissal, and automatic focus restoration.

use crate::controls::primitives::LuminousKeycap;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii};
use oxiview_core::{
    FocusPolicy, NodeSemantics, OverlayOptions, OverlayPlacement, PointerEventKind, PresenceSpec,
    SemanticRole, UiError, View, ViewportPlacement, node, presence_show, text,
};
use oxiview_platform::PointerButton;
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

        let presence = PresenceSpec::new(
            MotionSpec::Spring(LuminousSprings::DYNAMIC_ISLAND),
            MotionSpec::Timed {
                duration: Duration::from_millis(140),
                easing: Easing::EaseIn,
            },
        )
        .with_hidden_opacity(0.0)
        .with_hidden_scale(0.96)
        .with_hidden_blur(4.0);

        presence_show(open, presence, move || {
            let options = OverlayOptions::modal()
                .placement(OverlayPlacement::Viewport(
                    ViewportPlacement::center().padding(0.0),
                ))
                .scrim(Some(palette.scrim))
                .dismiss_on_escape(dismissible);

            let header = node()
                .style(header_style())
                .child(
                    text(
                        &title,
                        luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
                    )
                    .semantics(NodeSemantics::new(SemanticRole::Heading, &title)),
                )
                .child(LuminousKeycap::new(palette, "ESC").view());

            let body = (body_factory)()?;
            let mut card = node()
                .style(dialog_glass_style(palette, width))
                .child(header)
                .child(body);
            if let Some(key) = &shared_key {
                card = card.shared_layout(
                    key.clone(),
                    MotionSpec::Spring(LuminousSprings::DYNAMIC_ISLAND),
                );
            }

            Ok(node()
                .style(backdrop_style(palette.scrim))
                .semantics(NodeSemantics::new(SemanticRole::Dialog, &title))
                .overlay(options)
                .focusable(FocusPolicy::Programmatic)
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
                })
                .child(card))
        })
    }
}

fn backdrop_style(scrim: Color) -> Style {
    Style {
        background: scrim,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            padding: Edges::all(Length::Points(20.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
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
            width: Length::Percent(1.0),
            max_width: Length::Points(width),
            padding: Edges::all(Length::Points(20.0)),
            row_gap: Length::Points(14.0),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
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
