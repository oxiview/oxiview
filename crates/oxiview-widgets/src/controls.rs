//! Retained controls built from the same Actions, focus, and pointer routing as a View.
//! Mounting a visual control ensures the Linear Precision fallback theme when the tree
//! has none. [install_theme] remains available for eager installation.

#[cfg(feature = "button")]
mod button;
#[cfg(feature = "toggle")]
mod checked;
#[cfg(feature = "toggle")]
mod chip;
#[cfg(any(feature = "button", feature = "text-field"))]
use crate::glyph;
#[cfg(any(feature = "segmented", feature = "tabs", feature = "toggle"))]
#[path = "controls/segmented/shared.rs"]
mod choice;
#[cfg(any(feature = "segmented", feature = "tabs"))]
#[path = "controls/segmented/thumb.rs"]
mod indicator;
#[cfg(feature = "scrollbar")]
mod scroll_area;
#[cfg(feature = "scrollbar")]
mod scrollbar;
#[cfg(feature = "segmented")]
mod segmented;
#[cfg(feature = "split-pane")]
mod split_pane;
#[cfg(feature = "tabs")]
mod tabs;
#[cfg(feature = "text-field")]
mod text_field;
use crate::theme;
#[cfg(feature = "toggle")]
mod toggle;

#[cfg(feature = "text-field")]
mod number_input;
#[cfg(feature = "toggle")]
mod radio;
#[cfg(feature = "text-field")]
mod text_area;
#[cfg(feature = "tree")]
mod tree;

#[cfg(feature = "button")]
pub use button::{Button, keycap};
#[cfg(feature = "toggle")]
pub use chip::FilterChip;
#[cfg(feature = "text-field")]
pub use number_input::NumberInput;
#[cfg(feature = "toggle")]
pub use radio::{RadioGroup, RadioOption, RadioOrientation};
#[cfg(feature = "scrollbar")]
pub use scroll_area::{ScrollArea, ScrollViewport};
#[cfg(feature = "scrollbar")]
pub use scrollbar::{Scrollbar, ScrollbarAxis, ScrollbarMetrics};
#[cfg(feature = "segmented")]
pub use segmented::{SegmentOption, Segmented};
#[cfg(feature = "split-pane")]
pub use split_pane::{SplitAxis, SplitPane};
#[cfg(feature = "tabs")]
pub use tabs::{TabItem, TabOrientation, TabStyleVariant, Tabs};
#[cfg(feature = "text-field")]
pub use text_area::TextArea;
#[cfg(feature = "text-field")]
pub use text_field::TextField;
pub use theme::{CONTROL_THEME, install_theme};
#[cfg(feature = "toggle")]
pub use toggle::{Toggle, ToggleKind};
#[cfg(feature = "tree")]
pub use tree::{TreeNode, TreeView};

use oxiview_core::{NodeId, NodeSemantics, UiError, UiTree};
use oxiview_style::Length;
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "scrollbar",
    feature = "toggle"
))]
use {
    oxiview_core::View,
    std::{cell::Cell, rc::Rc},
};

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "toggle"
))]
use oxiview_core::{Action, FocusPolicy, node};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "tree",
    feature = "toggle"
))]
use oxiview_core::{TextStyle, linear_text_style, text};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "toggle"
))]
use oxiview_style::{
    Alignment, ContentAlignment, Edges, LayoutPatch, Position, linear::LinearMetrics,
};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "tree",
    feature = "toggle"
))]
use oxiview_style::{
    StylePatch,
    linear::{LinearPalette, TypeRole},
};

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "toggle"
))]
const ACTIVATE: &str = "oxiview.control.activate";

fn px(value: f64) -> Length {
    Length::Points(value)
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "tree",
    feature = "toggle"
))]
fn typography(style: TextStyle, role: TypeRole) -> TextStyle {
    if style == TextStyle::default() {
        let mut style = linear_text_style(role, LinearPalette::light().text_primary);
        // A font registry without system fonts can still shape the standard controls
        // with the same Noto Sans face used by headless applications.
        if let Some(family) = &mut style.family {
            family.push_str(r#", "Noto Sans""#);
        }
        style
    } else {
        style
    }
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "tree",
    feature = "toggle"
))]
fn label(value: &str, style: TextStyle, role: TypeRole, widget: &str) -> oxiview_core::View {
    text(value, typography(style, role))
        .theme_type(widget)
        .style_patch(StylePatch {
            hit_test: Some(false),
            ..Default::default()
        })
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "scrollbar",
    feature = "toggle"
))]
#[derive(Clone, Default)]
struct Handle(Rc<Cell<Option<NodeId>>>);

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "scrollbar",
    feature = "toggle"
))]
impl Handle {
    fn mount(&self, view: View) -> View {
        let setup = self.clone();
        let mounted = self.clone();
        view.on_setup(move |_, id| {
            setup.0.set(Some(id));
            Ok(())
        })
        .on_mount(move |id| mounted.0.set(Some(id)))
    }

    fn node(&self) -> Option<NodeId> {
        self.0.get()
    }
}

fn update_semantics(
    tree: &mut UiTree,
    id: NodeId,
    mutate: impl FnOnce(&mut NodeSemantics),
) -> Result<(), UiError> {
    if let Some(old) = tree.semantics(id)? {
        let mut next = old.clone();
        mutate(&mut next);
        if &next != old {
            tree.set_semantics(id, Some(next))?;
        }
    }
    Ok(())
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "split-pane",
    feature = "tree",
    feature = "toggle"
))]
fn ui_reactive_error(error: oxiview_reactive::ReactiveError) -> UiError {
    UiError::Reactive(error.to_string())
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "text-field",
    feature = "split-pane",
    feature = "tree",
    feature = "toggle"
))]
fn reactive_ui_error(error: UiError) -> oxiview_reactive::ReactiveError {
    oxiview_reactive::ReactiveError::User(error.to_string())
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "toggle"
))]
fn face(widget: &str, focus: FocusPolicy, height: f64, padding: f64, uniform_width: f64) -> View {
    node()
        .theme_type(widget)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Relative),
                height: Some(px(height)),
                border_width: Some(Edges::all(uniform_width)),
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

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "tabs",
    feature = "toggle"
))]
fn activating(view: View, name: &str, mut callback: impl FnMut() + 'static) -> View {
    view.on_action(Action::new(ACTIVATE, name), move |_, _, _| callback())
        .activate_with(ACTIVATE)
}

#[cfg(all(
    test,
    any(
        feature = "button",
        feature = "toggle",
        feature = "segmented",
        feature = "tabs",
        feature = "text-field",
        feature = "scrollbar"
    )
))]
mod tests;
