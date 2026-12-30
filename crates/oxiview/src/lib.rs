//! Public facade for native desktop applications built with `oxiview`.
//!
//! Top-level exports cover managed window runners, retained UI views, reactive
//! signals, geometry primitives, and declarative view macros. Domain submodules
//! organize styling, typography, input, widgets, desktop integration, low-level
//! window turns, and deterministic headless testing without exposing concrete
//! platform or GPU rendering adapters.

/// Local video playback through the macOS system player.
#[cfg(target_os = "macos")]
pub mod media {
    pub use oxiview_app::media::*;
}

/// Shared native GPU device access and its pinned wgpu API.
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
pub mod gpu {
    pub use oxiview_app::gpu::{
        DeviceGeneration, FrameOutcome, FrameTexture, GpuContext, GpuError, GpuListenerGuard,
        GpuRequirements, GpuTexture, TextureConsumer, TextureProducer, TextureSubscription,
        TextureTripleBuffer, UnderlaySurface, mount_texture_consumer,
    };
    pub use wgpu;
}

/// Opt-in Rust binary hot patching via `subsecond` (`hot-patch` feature).
#[cfg(all(feature = "hot-patch", not(target_arch = "wasm32")))]
pub mod hot {
    pub use oxiview_app::hot::*;
}

/// Opt-in runtime Developer Tools (`devtools` feature): in-process Inspector window,
/// per-frame stage profiling, Chrome/Perfetto trace export, and deterministic event
/// recording and headless replay.
///
/// Enable the separate `extra-devtools` feature to embed the reusable
/// `DiffView` and `Flamegraph` widgets from `oxiview::extra` in an application.
#[cfg(all(feature = "devtools", not(target_arch = "wasm32")))]
pub mod devtools {
    pub use oxiview_app::{
        DevtoolsOptions, ReplayError, ReplayOptions, ReplayReport, TOGGLE_INSPECTOR_MENU_ID,
        replay_headless, replay_headless_with_options,
    };
    pub use oxiview_devtools::*;
}

#[cfg(target_arch = "wasm32")]
pub use oxiview_app::{HostTurn, ManagedWindow, WindowHost, ui_error, web};

#[cfg(not(target_arch = "wasm32"))]
pub use oxiview_app::{
    AppContext, AppError, AppRunOptions, AppWindow, HostTurn, ManagedWindow, WindowHost,
    WindowOpen, WindowOpenError, run_app, run_app_with_options, run_hosted,
    run_hosted_with_options, run_multi_window, run_multi_window_with_options, run_view,
    run_view as run, run_view_with_options, run_view_with_options as run_with_options, ui_error,
};
pub use oxiview_base::{
    Affine, Color, CornerRadii, NativeViewHandle, NativeViewId, NativeViewKeepAlive,
    NativeViewKind, NativeViewLease, PixelSize, Point, PointerCursor, Rect, RgbaImage, Size,
    UnderlayContent,
};
pub use oxiview_core::{
    AnchorPlacement, AnimationStatus, DismissReason, ImageFit, ImageView, InlineView, NodeId,
    OverlayLayer, OverlayOptions, OverlayPlacement, PresenceSpec, ScrollAxes, TextOverflow,
    UiCommands, UiError, UiTree, View, component, editable_text, for_each, image, image_mask,
    keyed_for, node, presence_show, rich_text, rich_text_inlines, show, text,
};
pub use oxiview_macros::Props;
pub use oxiview_platform::{FramePolicy, FramePolicyKind, LayerId, WindowAttributes};
pub use oxiview_reactive::{
    Memo, Owner, ReactiveError, Scope, Signal, batch, effect, memo, signal, spawn_local,
};
pub use oxiview_scene::{ExternalTexture, ExternalTextureId, TextureEncoding};
pub use oxiview_style::{
    BackgroundGradient, BlendMode, GradientStop, LinearGradient, TransformOrigin,
};

pub use oxiview_widgets::{
    Button, CellKey, CellSelection, CollectionError, CommandItem, CommandPalette, ContextMenu,
    Dialog, DropdownMenu, FilterChip, Icon, IconName, IconTone, ListAnchor, ListRow, MenuEntry,
    MountStats, NumberInput, Progress, RadioGroup, RadioOption, RadioOrientation, RowOrderChange,
    ScrollArea, ScrollViewport, Scrollbar, ScrollbarAxis, ScrollbarMetrics, SegmentOption,
    Segmented, Select, SelectOption, Slider, SplitAxis, SplitPane, TabItem, TabOrientation,
    TabStyleVariant, TableColumn, TableItem, TableMountStats, TableViewport, Tabs, TextArea,
    TextField, ToastHost, ToastId, ToastQueue, ToastSpec, ToastTone, Toggle, ToggleKind, Tooltip,
    TreeNode, TreeView, VirtualList, VirtualTable, icon, keycap,
};

#[doc(hidden)]
pub mod __macros {
    pub use oxiview_macros::{oxi_module, oxi_view, view};
}

/// Lowers nested XML-like tags to ordinary `oxiview` view Builders.
#[macro_export]
macro_rules! view {
    (crate = $($rest:tt)*) => {
        $crate::__macros::view!(crate = $($rest)*)
    };
    ($($tt:tt)*) => {
        $crate::__macros::view!(crate = $crate; $($tt)*)
    };
}

/// Embeds a package-relative `.oxi` view fragment resolved against `oxiview`.
#[macro_export]
macro_rules! oxi_view {
    (crate = $($rest:tt)*) => {
        $crate::__macros::oxi_view!(crate = $($rest)*)
    };
    ($($tt:tt)*) => {
        $crate::__macros::oxi_view!(crate = $crate; $($tt)*)
    };
}

/// Precompiles a package-relative `.oxi` module resolved against `oxiview`.
#[macro_export]
macro_rules! oxi_module {
    (crate = $($rest:tt)*) => {
        $crate::__macros::oxi_module! { crate = $($rest)* }
    };
    ($($tt:tt)*) => {
        $crate::__macros::oxi_module! { crate = $crate; $($tt)* }
    };
}

/// Safe geometry, color, and pointer cursor values.
pub mod base {
    pub use oxiview_base::{
        Affine, Color, CornerRadii, PixelSize, Point, PointerCursor, Rect, RgbaImage, Size,
    };
}

/// Fine-grained reactive signals, memos, effects, scopes, and local tasks.
pub mod reactive {
    pub use oxiview_reactive::*;
}

/// Typed layout styles, Linear Precision palettes, themes, and motion curves.
pub mod style {
    pub use oxiview_core::ImageFit;
    pub use oxiview_style::*;
}

/// Paragraph styling, rich text spans, editing models, and font management.
pub mod text {
    pub use oxiview_core::{
        InlineView, linear_tabular_text_style, linear_text_style, rich_text_inlines,
    };
    pub use oxiview_text::*;
}

/// Layout constraints, custom intrinsic measurement, overlay placement, and virtual extent indices.
pub mod layout {
    pub use oxiview_core::{
        AnchorPlacement, AnchoredPlacement, NodeMeasure, OverlayLayer, OverlayOptions,
        OverlayPlacement, PointPlacement, ScrollAxes, ScrollState, ViewportAlign,
        ViewportPlacement,
    };
    pub use oxiview_layout::*;
}

/// Focus, keyboard shortcuts, Actions, overlay dismissal, text editing bridges, and UI diagnostics.
pub mod input {
    pub use oxiview_base::PointerCursor;
    pub use oxiview_core::{
        Action, ActionEvent, ActionSource, BoxModel, CheckedState, DismissReason, Editable,
        EditorInputError, EditorWindowState, FocusEvent, FocusEventKind, FocusPolicy,
        InspectHighlight, InspectNode, InspectNodeKind, InspectOptions, InspectSnapshot,
        InspectStateFlags, InspectStyleSummary, KEY_SEQUENCE_TIMEOUT, KeyBinding, KeyChord, Keymap,
        KeymapError, NodeSemantics, NumericSemantics, PointerEventKind, PreferenceSignals,
        ReducedMotionPolicy, SemanticRole, ShortcutKey, UiBatchReport, UiCommandOutcome,
        UiCommandSender, UiDiagnostics, UiDispatchResult, UiPointerEvent,
    };
}

/// Official Linear Precision controls and virtual collections.
pub mod widgets {
    pub use oxiview_widgets::*;
}

/// Opt-in 2D extension surfaces: interactive canvases, charts, graphs, diffs, and flamegraphs.
///
/// The `extra-devtools` feature provides reusable `DiffView` and `Flamegraph` UI widgets
/// for application views, and is distinct from the runtime `devtools` feature (`oxiview::devtools`)
/// that hosts the framework's Inspector window, profiling, and recording/replay.
#[cfg(any(
    feature = "extra-canvas",
    feature = "extra-charts",
    feature = "extra-graph",
    feature = "extra-devtools",
))]
pub mod extra {
    pub use oxiview_widgets_extra::*;
}

/// Opt-in Luminous Precision optical visual design system and kinetic controls (`luminous` feature).
#[cfg(feature = "luminous")]
pub mod luminous {
    pub use oxiview_luminous::*;
}

/// Platform-neutral window events, menus, file panels, clipboard, and theme watching.
pub mod desktop {
    #[cfg(not(target_arch = "wasm32"))]
    pub use oxiview_app::{FileWatch, ThemeFile, ThemeReloadError};
    pub use oxiview_platform::*;
}

/// Low-level window scheduling, turn execution, and retained Scene primitives.
pub mod window {
    pub use oxiview_platform::{FramePolicy, FramePolicyKind, LayerId};
    pub use oxiview_scene::{
        BackdropGroup, BezierPath, BlendMode, BlurQuality, Brush, Clip, ColorStop,
        EncodedLayerBoundary, EncodedNode, EncodedNodes, EncodedOperation, EncodedScene,
        ExternalTexture, ExternalTextureId, FillRule, GaussianKernel, NodeId as SceneNodeId,
        NodeKind, PathCommand, PixelSize, Primitive, RgbaImage, Scene, StrokeCap, StrokeJoin,
        StrokeStyle, TextureEncoding,
    };
    pub use oxiview_window::*;
}

/// Deterministic headless event loop and CPU scene rasterization for tests.
#[cfg(not(target_arch = "wasm32"))]
pub mod headless {
    pub use oxiview_app::{
        HeadlessControl, HeadlessOutput, HeadlessPlatform, NativeChildViewState, Output, PixelSize,
        RgbaImage, render_headless_scene, run_headless, run_headless_multi_window,
        run_headless_multi_window_with_options, run_headless_with_options,
    };
}
