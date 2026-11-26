//! Retained controls built from the same Actions, focus, and pointer routing as a View.
//! Install the adaptive control defaults with [install_theme].

#[cfg(feature = "button")]
mod button;
#[cfg(feature = "scrollbar")]
mod scrollbar;
#[cfg(feature = "segmented")]
mod segmented;
#[cfg(feature = "text-field")]
mod text_field;
mod theme;
#[cfg(feature = "toggle")]
mod toggle;

#[cfg(feature = "button")]
pub use button::Button;
#[cfg(feature = "scrollbar")]
pub use scrollbar::{Scrollbar, ScrollbarAxis, ScrollbarMetrics};
#[cfg(feature = "segmented")]
pub use segmented::Segmented;
#[cfg(feature = "text-field")]
pub use text_field::TextField;
pub use theme::{CONTROL_THEME, install_theme};
#[cfg(feature = "toggle")]
pub use toggle::{Toggle, ToggleKind};

use oxiview_core::{NodeId, NodeSemantics, UiError, UiTree, View};
use oxiview_style::Length;
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "scrollbar",
    feature = "toggle"
))]
use std::cell::Cell;
use std::rc::Rc;

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
use oxiview_core::{Action, FocusPolicy, node};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "text-field",
    feature = "toggle"
))]
use oxiview_core::{TextStyle, TextSystem, linear_text_style, text};
#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
use oxiview_style::{
    Alignment, ContentAlignment, Edges, LayoutPatch, Position, linear::LinearMetrics,
};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "text-field",
    feature = "toggle"
))]
use oxiview_style::{
    StylePatch,
    linear::{LinearPalette, TypeRole},
};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "text-field",
    feature = "toggle"
))]
use std::cell::RefCell;

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
const ACTIVATE: &str = "oxiview.control.activate";

fn px(value: f64) -> Length {
    Length::Points(value)
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "text-field",
    feature = "toggle"
))]
fn typography(style: TextStyle, role: TypeRole) -> TextStyle {
    if style == TextStyle::default() {
        linear_text_style(role, LinearPalette::light().text_primary)
    } else {
        style
    }
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "text-field",
    feature = "toggle"
))]
fn label(
    system: Rc<RefCell<TextSystem>>,
    value: &str,
    style: TextStyle,
    role: TypeRole,
    widget: &str,
) -> View {
    text(system, value, typography(style, role))
        .theme_type(widget)
        .style_patch(StylePatch {
            hit_test: Some(false),
            ..Default::default()
        })
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "scrollbar",
    feature = "toggle"
))]
#[derive(Clone, Default)]
struct Handle(Rc<Cell<Option<NodeId>>>);

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "scrollbar",
    feature = "toggle"
))]
impl Handle {
    fn mount(&self, view: View) -> View {
        let handle = self.clone();
        view.on_mount(move |id| handle.0.set(Some(id)))
    }

    fn node(&self) -> Option<NodeId> {
        self.0.get()
    }
}

fn semantic(role: &str, name: &str, value: &str) -> NodeSemantics {
    NodeSemantics {
        role: role.into(),
        label: name.into(),
        value: value.into(),
        ..Default::default()
    }
}

fn value(tree: &mut UiTree, id: NodeId, value: &str) -> Result<(), UiError> {
    if let Some(old) = tree.semantics(id)?
        && old.value != value
    {
        let mut semantics = old.clone();
        semantics.value = value.into();
        tree.set_semantics(id, Some(semantics))?;
    }
    Ok(())
}

#[cfg(any(feature = "segmented", feature = "toggle"))]
fn toggle_value(checked: bool) -> &'static str {
    if checked { "true" } else { "false" }
}

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
fn face(widget: &str, focus: FocusPolicy, height: f64, padding: f64, border_width: f64) -> View {
    node()
        .theme_type(widget)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Relative),
                height: Some(px(height)),
                border_width: Some(border_width),
                padding: Some(Edges {
                    left: px(padding),
                    right: px(padding),
                    ..Edges::all(px(0.))
                }),
                flex_shrink: Some(0.),
                column_gap: Some(px(LinearMetrics::SPACE_1)),
                align_items: Some(Alignment::Center),
                justify_content: Some(ContentAlignment::Center),
                ..Default::default()
            },
            ..Default::default()
        })
        .focusable(focus)
}

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
fn activating(view: View, name: &str, mut callback: impl FnMut() + 'static) -> View {
    view.on_action(Action::new(ACTIVATE, name), move |_, _, _| callback())
        .activate_with(ACTIVATE)
}

#[cfg(test)]
mod tests;
