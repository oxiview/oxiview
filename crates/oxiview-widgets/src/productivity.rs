//! Modal commands, numeric controls and window-local notifications.

mod modal;
mod palette;
mod presentation;
mod progress;
mod shortcut;
mod slider;
mod toast;

pub use modal::Dialog;
pub use palette::{CommandItem, CommandPalette};
pub use progress::Progress;
pub use slider::Slider;
pub use toast::{ToastHost, ToastId, ToastQueue, ToastSpec, ToastTone};

use presentation::{enter, typography};
