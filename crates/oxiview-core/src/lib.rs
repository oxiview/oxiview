//! Unstable retained UI and reactive mounting.
//! Trees use logical coordinates; Scenes use physical pixels. Rendering and clocks
//! remain selected by the application composition root.

mod ui;
mod ui_projection;

pub use oxiview_platform::{FramePolicy, FramePolicyKind, LayerId};
pub use oxiview_text::{
    Affinity, Caret, EditCommand, EditError, EditMode, Editor, InlineBoxSpec, NativeEdit, RichText,
    Selection, TextAlign, TextOverflow, TextSpan, TextSpanStyle, TextStyle, TextSystem,
};
pub use ui::{
    Action, ActionEvent, ActionSource, AnchorPlacement, AnchoredPlacement, AnimationStatus,
    BoxModel, CheckedState, DismissReason, Editable, EditorInputError, EditorWindowState,
    ExternalTextureSource, FocusEvent, FocusEventKind, FocusPolicy, ImageFit, ImageView,
    InlineView, InspectHighlight, InspectNode, InspectNodeKind, InspectOptions, InspectSnapshot,
    InspectStateFlags, InspectStyleSummary, KEY_SEQUENCE_TIMEOUT, KeyBinding, KeyChord, Keymap,
    KeymapError, NodeId, NodeMeasure, NodeSemantics, NumericSemantics, OverlayLayer,
    OverlayOptions, OverlayPlacement, PointPlacement, PointerEventKind, PreferenceSignals,
    PresenceSpec, ReducedMotionPolicy, ScrollAxes, ScrollState, SemanticRole, ShortcutKey,
    UiBatchReport, UiCommandOutcome, UiCommandSender, UiCommands, UiDiagnostics, UiDispatchResult,
    UiError, UiPointerEvent, UiTree, View, ViewportAlign, ViewportPlacement, component,
    editable_text, for_each, image, image_mask, keyed_for, node, presence_show, rich_text,
    rich_text_inlines, show, text,
};

/// Builds a Linear Precision paragraph style with logical-pixel size and tracking
/// and a straight-sRGB text color.
pub fn linear_text_style(
    role: oxiview_style::linear::TypeRole,
    color: oxiview_base::Color,
) -> TextStyle {
    let metrics = role.metrics();
    TextStyle {
        font_size: metrics.size,
        color,
        family: Some(metrics.font_stack.to_owned()),
        weight: metrics.weight,
        line_height: metrics.line_height / metrics.size,
        tracking: metrics.tracking,
        tabular_nums: metrics.tabular_nums,
        ..TextStyle::default()
    }
}

/// Builds the role's logical-pixel paragraph style with straight-sRGB ink,
/// requesting OpenType tabular figures from its usual font stack.
pub fn linear_tabular_text_style(
    role: oxiview_style::linear::TypeRole,
    color: oxiview_base::Color,
) -> TextStyle {
    TextStyle {
        tabular_nums: true,
        ..linear_text_style(role, color)
    }
}

impl From<UiError> for oxiview_window::Error {
    fn from(error: UiError) -> Self {
        Self::Ui(Box::new(error))
    }
}
