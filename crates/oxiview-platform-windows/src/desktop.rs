//! Window-scoped desktop services. COM apartments own their dialogs, and only
//! owned completion events ever cross back into the window's endpoint queue.

#[cfg(windows)]
mod clipboard;
mod codec;
#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod native;
mod panels;
#[cfg(windows)]
mod preferences;
#[cfg(windows)]
pub(crate) use native::{Desktop, capabilities};
