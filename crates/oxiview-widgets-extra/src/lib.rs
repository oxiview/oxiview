//! Opt-in Linear Precision 2D extension surfaces built on the retained UI tree.
//!
//! `oxiview-widgets-extra` belongs to the `widgets` bounded context (`role = "context"`,
//! `pure-domain = true`) with an empty default feature set. Downstream crates opt into
//! `canvas`, `charts`, `graph`, or `devtools` individually without adding compile or binary
//! overhead to standard form and document applications.

#[cfg(feature = "canvas")]
pub mod canvas;
#[cfg(feature = "charts")]
pub mod charts;
#[cfg(feature = "devtools")]
pub mod devtools;
#[cfg(feature = "canvas")]
pub mod error;
#[cfg(feature = "graph")]
pub mod graph;
#[cfg(feature = "canvas")]
pub mod palette;
#[cfg(feature = "canvas")]
pub mod theme;

#[cfg(feature = "canvas")]
pub use canvas::{
    CanvasGridStyle, CanvasMinimapOptions, CanvasPinMode, CanvasWheelMode, CanvasWorldItem,
    InteractiveCanvas, Viewport2D, paint_grid,
};
#[cfg(feature = "charts")]
pub use charts::{
    BandScale, BarChart, BarMode, BarOrientation, BarSeries, ChartCrosshair, ChartLegend,
    ChartSeries, CurveInterpolation, DataPoint, DonutChart, DonutSlice, LegendItem, LineChart,
    LinearScale, ReferenceLine, ReferenceTone, ScatterChart, ScatterPoint, ScatterSeries,
    Sparkline, SparklineKind, decimate_lttb, decimate_min_max, format_tick, nice_ticks,
};
#[cfg(feature = "devtools")]
pub use devtools::{
    DiffDocument, DiffHunk, DiffLayoutMode, DiffLine, DiffLineKind, DiffView, FlameLayout,
    FlameSpan, FlameTrace, Flamegraph,
};
#[cfg(feature = "canvas")]
pub use error::{Error, ExtraError};
#[cfg(feature = "graph")]
pub use graph::{
    DagDirection, DagEdge, DagLayout, DagNode, DagNodeStatus, DagView, EdgeCurve, GraphDocument,
    GraphHistory, GraphNode, GraphPort, GraphWire, NodeEditor, PortType, compute_dag_layout,
    dag_lineage, edge_path, hit_test_edge,
};
#[cfg(feature = "canvas")]
pub use palette::{SceneAppearance, SeriesPalette};
