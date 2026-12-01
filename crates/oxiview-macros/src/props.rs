//! Generates a checked Builder for named props, preserving field types and generic constraints.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Expr, Field, Fields, Ident, Result, Token};

enum DefaultValue {
    Required,
    Trait,
    Expression(Box<Expr>),
}

#[derive(Default)]
struct BuilderFields {
    storage: Vec<TokenStream>,
    empty: Vec<TokenStream>,
    setters: Vec<TokenStream>,
    values: Vec<TokenStream>,
    defaults: Vec<TokenStream>,
}

pub(crate) fn expand(input: DeriveInput) -> Result<TokenStream> {
    let name = &input.ident;
    let visibility = &input.vis;
    let generics = &input.generics;
    let builder = format_ident!("{name}Builder");
    let error = format_ident!("{name}BuildError");
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            name,
            "Props can only be derived for structs",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            name,
            "Props requires a struct with named fields",
        ));
    };
    let mut generated = BuilderFields::default();
    for field in &fields.named {
        generated.push(field, &error)?;
    }
    let BuilderFields {
        storage,
        empty,
        setters,
        values,
        defaults,
    } = generated;
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    let default_where = if defaults.is_empty() {
        quote!()
    } else {
        quote!(where #(#defaults,)*)
    };
    Ok(quote! {
        #[doc = "Generated checked props Builder."]
        #[must_use]
        #visibility struct #builder #generics #where_clause {
            #(#storage,)*
        }

        #[doc = "A missing required prop."]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #visibility struct #error {
            #[doc = "Name of the missing prop."]
            pub field: &'static str,
        }

        impl ::core::fmt::Display for #error {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                write!(f, "missing required prop {}", self.field)
            }
        }
        impl ::std::error::Error for #error {}

        impl #impl_generics #name #type_generics #where_clause {
            #[doc = "Creates a Builder for these props."]
            pub fn builder() -> #builder #type_generics {
                #builder { #(#empty,)* }
            }
        }

        impl #impl_generics #builder #type_generics #where_clause {
            #(#setters)*

            #[doc = "Builds props or identifies the first missing required field."]
            #[doc = ""]
            #[doc = "# Errors"]
            #[doc = "Returns the name of the first unset required prop."]
            pub fn build(self) -> ::core::result::Result<#name #type_generics, #error> #default_where {
                ::core::result::Result::Ok(#name { #(#values,)* })
            }
        }
    })
}

impl BuilderFields {
    fn push(&mut self, field: &Field, error: &Ident) -> Result<()> {
        let Some(name) = &field.ident else {
            return Err(syn::Error::new_spanned(
                field,
                "Props requires named fields",
            ));
        };
        if name == "build" {
            return Err(syn::Error::new(
                name.span(),
                "the prop name build conflicts with the generated Builder method",
            ));
        }
        let ty = &field.ty;
        self.storage
            .push(quote!(#name: ::core::option::Option<#ty>));
        self.empty.push(quote!(#name: ::core::option::Option::None));
        let documentation = format!("Sets the {name} prop.");
        self.setters.push(quote! {
            #[doc = #documentation]
            pub fn #name(mut self, value: #ty) -> Self {
                self.#name = ::core::option::Option::Some(value);
                self
            }
        });
        let value = match field_default(field)? {
            DefaultValue::Required => quote! {
                match self.#name {
                    ::core::option::Option::Some(value) => value,
                    ::core::option::Option::None => {
                        return ::core::result::Result::Err(#error { field: stringify!(#name) });
                    }
                }
            },
            DefaultValue::Trait => {
                self.defaults.push(quote!(#ty: ::core::default::Default));
                quote!(self.#name.unwrap_or_default())
            }
            DefaultValue::Expression(expression) => {
                quote!(self.#name.unwrap_or_else(|| #expression))
            }
        };
        self.values.push(quote!(#name: #value));
        Ok(())
    }
}

fn field_default(field: &Field) -> Result<DefaultValue> {
    let mut default = DefaultValue::Required;
    for attr in &field.attrs {
        if !attr.path().is_ident("prop") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("default") {
                return Err(meta.error("supported prop attribute: default or default = expression"));
            }
            if !matches!(default, DefaultValue::Required) {
                return Err(meta.error("duplicate prop default"));
            }
            default = if meta.input.peek(Token![=]) {
                DefaultValue::Expression(Box::new(meta.value()?.parse()?))
            } else {
                DefaultValue::Trait
            };
            Ok(())
        })?;
    }
    Ok(default)
}
