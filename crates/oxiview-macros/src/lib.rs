//! Optional syntax sugar over oxiview's ordinary Rust view Builders.
//!
//! `view!` accepts XML-like nodes, Rust expression children, and function
//! components. It creates no retained tree or reactive runtime of its own.

use proc_macro::TokenStream;

mod props;
mod theme;

/// Lowers nested tags to ordinary `node()`, component, property, and child calls.
///
/// ```ignore
/// view! {
///     <Node style={panel_style}>
///         <Node bind_style={move || Ok(cell_style(score.get()?))} />
///         <score_panel props={ScoreProps { score }} />
///         { show(move || visible.get(), || Ok(details())) }
///     </Node>
/// }
/// ```
///
/// `Node` is the built-in node Builder. Other tags name function components:
/// `props={expr}` supplies their single props argument, or omit it for a
/// zero-argument component. Component functions return a View; fallible component
/// factories can be composed in an expression child. Attributes on Node map
/// directly to same-named Builder methods. Use `crate = path;` before the root
/// tag to select a renamed core or compatible facade path.
///
/// ```compile_fail
/// use oxiview_macros::view;
/// let _ = view! { <Node><Node /></Other> };
/// ```
#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    oxiview_syntax::inline(input)
}

/// Precompiles a package-relative `.oxi` file into Rust items in this module.
/// Ordinary Rust items, named `view` functions and typed `style` functions
/// can be freely combined. Place this invocation inside `mod name { ... }`
/// to give the exports a separate namespace.
/// Supply a second package-relative path, such as `"theme.toml"`, to check
/// literal roles against a theme registered by [`prepare_oxi_theme!`].
///
/// An optional leading `crate = path;` selects a compatible facade crate,
/// matching `view!`. `path::View`, `path::node`, and `path::style::Style`
/// resolve the generated items. Without that prefix, views use
/// `::oxiview_core` and styles use `::oxiview_style`. An explicit
/// `crate = ...;` written in the `.oxi` file still overrides the prefix.
#[proc_macro]
pub fn oxi_module(input: TokenStream) -> TokenStream {
    oxiview_syntax::include(input, oxiview_syntax::Source::Module, theme::read_roles)
}

/// Embeds a package-relative `.oxi` view fragment as a Builder expression.
/// Names resolve at the invocation site, including function-local bindings.
/// Uses the same tag and Rust-expression grammar and expansion as `view!`.
/// An optional second path selects a theme registered by [`prepare_oxi_theme!`]
/// as the complete catalog for literal roles in this fragment.
///
/// An optional leading `crate = path;` selects a compatible facade crate,
/// matching `view!`. `path::View`, `path::node`, and `path::style::Style`
/// resolve the generated items. Without that prefix, the fragment uses
/// `::oxiview_core`. An explicit `crate = ...;` written in the `.oxi` file
/// still overrides the prefix.
#[proc_macro]
pub fn oxi_view(input: TokenStream) -> TokenStream {
    oxiview_syntax::include(input, oxiview_syntax::Source::Fragment, theme::read_roles)
}

/// Validates a package-relative theme and registers its roles during the Cargo build.
///
/// Call this expression from `build.rs` with `oxiview-style` and `oxiview-macros`
/// as build dependencies. Its result is `Result<(), Box<dyn std::error::Error>>`.
/// The build script uses the same `Theme::from_toml` compiler as the application.
///
/// ```ignore
/// fn main() -> Result<(), Box<dyn std::error::Error>> {
///     oxiview_macros::prepare_oxi_theme!("theme.toml")
/// }
/// ```
#[proc_macro]
pub fn prepare_oxi_theme(input: TokenStream) -> TokenStream {
    syn::parse(input)
        .and_then(theme::prepare)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Declares a `roles` module for a theme registered by [`prepare_oxi_theme!`].
///
/// Each role is a copyable constant accepted directly by `theme_type` and
/// `theme_variant`. For example, `[rules.button-primary]` generates
/// `roles::BUTTON_PRIMARY`. Use a separate enclosing Rust module per theme.
///
/// ```ignore
/// oxiview_macros::oxi_theme!("theme.toml");
/// let toolbar = node().theme_type(roles::TOOLBAR);
/// ```
#[proc_macro]
pub fn oxi_theme(input: TokenStream) -> TokenStream {
    syn::parse(input)
        .and_then(theme::expand)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Generates a Builder for a named props struct without rerunning components.
///
/// Fields are required unless marked `#[prop(default)]` or
/// `#[prop(default = expression)]`. `PropsType::builder()` returns a Builder with
/// same-named field setters; `build()` returns a checked missing-field error.
#[proc_macro_derive(Props, attributes(prop))]
pub fn props(input: TokenStream) -> TokenStream {
    match syn::parse::<syn::DeriveInput>(input).and_then(props::expand) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}
