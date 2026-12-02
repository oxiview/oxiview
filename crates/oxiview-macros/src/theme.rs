//! Connects the application's build-time theme compiler to typed Rust role constants.

use proc_macro2::TokenStream;
use quote::quote;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};
use syn::{Ident, LitStr, Result};

struct ThemeFile {
    path: String,
    registration: String,
}

impl ThemeFile {
    fn from_literal(name: &LitStr) -> Result<Self> {
        let relative = name.value();
        let path = Path::new(&relative);
        if relative.contains(['\r', '\n'])
            || path.is_absolute()
            || path.extension().is_none_or(|extension| extension != "toml")
        {
            return Err(syn::Error::new(
                name.span(),
                "expected a package-relative .toml file",
            ));
        }
        let package = env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| syn::Error::new(name.span(), "expected a Cargo package directory"))?;
        Self::open(&PathBuf::from(package).join(path))
            .map_err(|error| syn::Error::new(name.span(), error))
    }

    fn open(path: &Path) -> std::result::Result<Self, String> {
        let canonical = path
            .canonicalize()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let path = canonical.to_str().ok_or("theme path must be valid UTF-8")?;
        if path.contains(['\r', '\n']) {
            return Err("theme path must fit on a single Cargo directive line".to_owned());
        }
        let mut hash = DefaultHasher::new();
        path.hash(&mut hash);
        Ok(Self {
            path: path.to_owned(),
            registration: format!("OXIVIEW_THEME_{:016X}", hash.finish()),
        })
    }

    fn roles(&self) -> std::result::Result<BTreeSet<String>, String> {
        let missing = || {
            format!(
                "{}: register this theme with prepare_oxi_theme! in build.rs",
                self.path
            )
        };
        env::var_os(&self.registration).ok_or_else(missing)?;
        let output = env::var_os("OUT_DIR").ok_or("expected a Cargo build output directory")?;
        let index = PathBuf::from(output).join(&self.registration);
        let text =
            fs::read_to_string(&index).map_err(|error| format!("{}: {error}", index.display()))?;
        let mut lines = text.lines();
        // The full path guards against collisions between the per-theme Cargo keys.
        if lines.next() != Some(self.path.as_str()) {
            return Err(format!(
                "{}: the registered role index belongs to a different theme",
                self.path
            ));
        }
        Ok(lines.map(str::to_owned).collect())
    }
}

pub(crate) fn read_roles(path: &Path) -> std::result::Result<BTreeSet<String>, String> {
    ThemeFile::open(path)?.roles()
}

pub(crate) fn prepare(name: LitStr) -> Result<TokenStream> {
    let ThemeFile { path, registration } = ThemeFile::from_literal(&name)?;
    Ok(quote! {
        (|| -> ::core::result::Result<(), ::std::boxed::Box<dyn ::std::error::Error>> {
            use ::std::io::Write as _;
            // Cargo supplies the output directory to the running build script.
            let output = ::std::env::var_os("OUT_DIR")
                .ok_or("prepare_oxi_theme! requires a Cargo build script")?;
            let index = ::std::path::PathBuf::from(output).join(#registration);
            let source = ::core::include_str!(::core::concat!(::core::env!("CARGO_MANIFEST_DIR"), "/", #name));
            let theme = ::oxiview_style::Theme::from_toml(source)
                .map_err(|error| ::std::format!("{}: {}", #name, error))?;
            let mut roles = ::std::string::String::from(#path);
            for name in theme.widget_types() {
                roles.push('\n');
                roles.push_str(name);
            }
            ::std::fs::write(&index, roles)?;
            let mut cargo = ::std::io::stdout().lock();
            ::std::writeln!(cargo, "cargo::rerun-if-changed={}", #name)?;
            ::std::writeln!(cargo, "cargo::rustc-env={}=1", #registration)?;
            Ok(())
        })()
    })
}

pub(crate) fn expand(name: LitStr) -> Result<TokenStream> {
    let file = ThemeFile::from_literal(&name)?;
    let roles = file
        .roles()
        .map_err(|error| syn::Error::new(name.span(), error))?;
    let registration = file.registration;
    let constants = role_constants(roles, &name)?;
    Ok(quote! {
        const _: () = {
            let _ = ::core::env!(#registration);
            let _ = ::core::include_bytes!(::core::concat!(::core::env!("OUT_DIR"), "/", #registration));
        };
        #[doc = "The roles declared by this compiled theme."]
        pub mod roles {
            #[doc = "A widget role declared by this theme."]
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
            pub struct Role(&'static str);

            impl Role {
                #[doc = "Returns the exact rule key from the theme document."]
                pub const fn as_str(self) -> &'static str { self.0 }
            }

            impl ::core::convert::From<Role> for ::std::string::String {
                fn from(role: Role) -> Self { Self::from(role.as_str()) }
            }

            #(#constants)*
        }
    })
}

fn role_constants(roles: BTreeSet<String>, name: &LitStr) -> Result<Vec<TokenStream>> {
    let mut names = BTreeMap::new();
    let mut constants = Vec::new();
    for role in roles {
        let mut symbol = role.to_ascii_uppercase().replace('-', "_");
        if symbol == "_" || symbol.starts_with(|ch: char| ch.is_ascii_digit()) {
            symbol.insert_str(0, "ROLE_");
        }
        let ident = syn::parse_str::<Ident>(&symbol).map_err(|_| {
            syn::Error::new(
                name.span(),
                format!("invalid Rust role constant for `{role}`"),
            )
        })?;
        if let Some(previous) = names.insert(symbol.clone(), role.clone()) {
            return Err(syn::Error::new(
                name.span(),
                format!("roles `{previous}` and `{role}` both generate `{symbol}`"),
            ));
        }
        let doc = format!("The `{role}` widget role.");
        constants.push(quote! { #[doc = #doc] pub const #ident: Role = Role(#role); });
    }
    Ok(constants)
}
