//! Shared retained labels, key bindings and resize-aware scene layers.

use crate::{error::Error, palette::SceneAppearance};
use oxiview_base::{Point, Size};
use oxiview_core::{KeyBinding, KeyChord, Keymap, UiError, View, linear_text_style, text};
use oxiview_platform::{KeyModifiers, LogicalKey};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_scene::Primitive;
use oxiview_style::{
    AppearanceMode, Length, Position, Style,
    linear::{LinearPalette, TypeRole},
};

pub(crate) fn label(value: impl Into<String>, role: TypeRole, theme: &str) -> View {
    let mut style = linear_text_style(role, LinearPalette::light().text_primary);
    if let Some(family) = &mut style.family {
        family.push_str(r#", "Noto Sans""#);
    }
    text(value, style).theme_type(theme)
}
pub(crate) fn button(title: &str, activate: impl Fn() + 'static) -> View {
    oxiview_widgets::Button::default().view(title, Default::default(), activate)
}
pub(crate) fn keys(bindings: Vec<(&str, LogicalKey)>) -> Result<Keymap, UiError> {
    let mut chords = Vec::with_capacity(bindings.len());
    for (action, key) in bindings {
        if matches!(&key,LogicalKey::Character(c) if c=="+") {
            let shifted = KeyModifiers {
                shift: true,
                ..Default::default()
            };
            chords.push(
                KeyBinding::new(action, [KeyChord::logical(key.clone(), shifted)]).repeatable(),
            );
        }
        chords.push(
            KeyBinding::new(action, [KeyChord::logical(key, KeyModifiers::default())]).repeatable(),
        );
    }
    Keymap::new(chords).map_err(|e| UiError::Style(e.to_string()))
}
pub(crate) fn absolute(origin: Point, size: Size) -> Style {
    let mut s = Style::default();
    s.layout.position = Position::Absolute;
    s.layout.inset.left = Length::Points(origin.x());
    s.layout.inset.top = Length::Points(origin.y());
    s.layout.width = Length::Points(size.width());
    s.layout.height = Length::Points(size.height());
    s
}
pub(crate) fn layer_style() -> Style {
    let mut s = absolute(Point::default(), Size::default());
    s.layout.width = Length::Percent(1.);
    s.layout.height = Length::Percent(1.);
    s.hit_test = false;
    s
}
pub(crate) fn scene(
    view: View,
    appearance: Option<Signal<AppearanceMode>>,
    paint: impl Fn(Size, LinearPalette) -> Result<Vec<Primitive>, ReactiveError> + 'static,
) -> View {
    view.on_setup(move |tree, id| {
        tree.set_scroll_content_extent(id, Size::default())?;
        let size = tree.scroll_signal(id)?;
        let palette = SceneAppearance::new(tree, appearance);
        let sender = tree.scoped_command_sender(id)?;
        effect(move || {
            sender
                .set_content(id, paint(size.get()?.viewport, palette.palette()?)?)
                .map_err(|e| ReactiveError::User(e.to_string()))
        })
        .map_err(|e| Error::from(e).into_ui_error())?;
        Ok(())
    })
}

/// Applies only box geometry so a theme role can still supply surface colors.
pub(crate) fn layout_patch(style: Style) -> oxiview_style::StylePatch {
    oxiview_style::StylePatch {
        layout: style.layout.into(),
        overflow: Some(style.overflow),
        ..Default::default()
    }
}
