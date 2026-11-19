//! Experimental native desktop UI. Enable feature `unstable-desktop` to use this snapshot.
//! The facade follows the same Builder, component and typed-style contracts as the internal crates.

#[cfg(feature = "unstable-desktop")]
pub use oxiview_app::{self as app, api::*};
#[cfg(feature = "unstable-desktop")]
#[doc(hidden)]
pub use oxiview_macros as __macros;
#[cfg(feature = "unstable-desktop")]
pub use oxiview_macros::Props;

/// Constructs a View with the facade's Builder API.
#[cfg(feature = "unstable-desktop")]
#[macro_export]
macro_rules! view {
    (crate = $core:path; $($tree:tt)*) => { $crate::__macros::view!(crate = $core; $($tree)*) };
    ($($tree:tt)*) => { $crate::__macros::view!(crate = $crate::core; $($tree)*) };
}

/// Precompiles named views, styles and Rust items from a package-relative .oxi file.
#[cfg(feature = "unstable-desktop")]
#[macro_export]
macro_rules! oxi_module {
    ($file:literal $(,)?) => { $crate::__macros::oxi_module!($crate; $file); };
}

/// Precompiles a view fragment with names resolved at the embedding site.
#[cfg(feature = "unstable-desktop")]
#[macro_export]
macro_rules! oxi_view {
    ($file:literal $(,)?) => { $crate::__macros::oxi_view!($crate; $file) };
}
