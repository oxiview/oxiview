//! Retained source-diff and hierarchical time-profile inspectors.

mod diff;
mod document;
mod flame;
mod trace;
pub use diff::{DiffLayoutMode, DiffView};
pub use document::{DiffDocument, DiffHunk, DiffLine, DiffLineKind};
pub use flame::{FlameLayout, Flamegraph};
pub use trace::{FlameSpan, FlameTrace};

use oxiview_reactive::{ReactiveError, Signal, signal};

fn state<T: 'static>(external: Option<Signal<T>>, initial: T) -> Result<Signal<T>, ReactiveError> {
    external.map_or_else(|| signal(initial), Ok)
}
