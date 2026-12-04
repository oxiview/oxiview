//! Checks public naming, signature shape, and anti-corruption boundaries.

use std::path::Path;

use syn::{
    FnArg, ForeignItem, GenericParam, Generics, ImplItem, Item, ReturnType, Signature, TraitItem,
    Type,
    ext::IdentExt,
    spanned::Spanned,
    visit::{self, Visit},
};

use super::{
    super::Finding,
    attrs::{self, public, test_only},
    paths::{Resolver, Target, forbidden_signature, imports, signature_root},
};

pub(super) fn check(
    item: &Item,
    resolver: Resolver<'_>,
    path: &Path,
    package: &str,
    reachable: bool,
    findings: &mut Vec<Finding>,
) {
    let mut api = Api {
        resolver,
        path,
        package,
        findings,
        parameters: Vec::new(),
    };
    match item {
        Item::Struct(item) if public(&item.vis) => {
            api.type_name(&item.ident, Some(&item.attrs));
            api.generics(&item.generics);
            for field in &item.fields {
                if public(&field.vis) && !test_only(&field.attrs) {
                    api.visit_type(&field.ty);
                }
            }
        }
        Item::Union(item) if public(&item.vis) => {
            api.generics(&item.generics);
            for field in &item.fields.named {
                if public(&field.vis) && !test_only(&field.attrs) {
                    api.visit_type(&field.ty);
                }
            }
        }
        Item::Enum(item) if public(&item.vis) => {
            api.type_name(&item.ident, Some(&item.attrs));
            api.generics(&item.generics);
            for variant in &item.variants {
                if test_only(&variant.attrs) {
                    continue;
                }
                for field in &variant.fields {
                    if !test_only(&field.attrs) {
                        api.visit_type(&field.ty);
                    }
                }
            }
        }
        Item::Type(item) if public(&item.vis) => {
            api.type_name(&item.ident, None);
            api.generics(&item.generics);
            api.visit_type(&item.ty);
        }
        Item::Const(item) if public(&item.vis) => {
            api.generics(&item.generics);
            api.visit_type(&item.ty);
        }
        Item::Static(item) if public(&item.vis) => api.visit_type(&item.ty),
        Item::Fn(item) if public(&item.vis) => api.signature(&item.sig, true),
        Item::Trait(item) if public(&item.vis) => api.trait_signature(item),
        Item::TraitAlias(item) if public(&item.vis) => {
            api.generics(&item.generics);
            for bound in &item.bounds {
                api.visit_type_param_bound(bound);
            }
        }
        Item::Impl(item) => api.impl_signature(item),
        Item::Use(item) if reachable && public(&item.vis) => {
            for import in imports(item) {
                api.external(
                    api.resolver.import(&import),
                    item.use_token.span.start().line,
                );
            }
        }
        Item::ExternCrate(item) if reachable && public(&item.vis) => {
            api.external(
                Target::External(vec![item.ident.unraw().to_string()]),
                item.ident.span().start().line,
            );
        }
        Item::ForeignMod(item) => api.foreign(&item.items),
        _ => {}
    }
}

struct Api<'a> {
    resolver: Resolver<'a>,
    path: &'a Path,
    package: &'a str,
    findings: &'a mut Vec<Finding>,
    parameters: Vec<String>,
}

impl Api<'_> {
    fn foreign(&mut self, items: &[ForeignItem]) {
        for foreign in items {
            match foreign {
                ForeignItem::Fn(item) if public(&item.vis) && !test_only(&item.attrs) => {
                    self.signature(&item.sig, true);
                }
                ForeignItem::Static(item) if public(&item.vis) && !test_only(&item.attrs) => {
                    self.visit_type(&item.ty);
                }
                _ => {}
            }
        }
    }

    fn type_name(&mut self, ident: &syn::Ident, attributes: Option<&[syn::Attribute]>) {
        let name = ident.unraw().to_string();
        if name.ends_with("Config") {
            self.report(
                ident,
                "options-naming",
                format!("{name} ends in Config; use an Options suffix"),
            );
        }
        if let Some(attributes) = attributes
            && (matches!(name.as_str(), "View" | "AppWindow")
                || ["Style", "Patch", "Options", "Spec", "Guard", "Lease"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix)))
            && !attributes
                .iter()
                .any(|attr| attr.path().is_ident("must_use"))
        {
            self.report(
                ident,
                "must-use-type",
                format!("{name} requires #[must_use]"),
            );
        }
    }

    fn signature(&mut self, sig: &Signature, check_types: bool) {
        let reader = matches!(sig.inputs.first(), Some(FnArg::Receiver(receiver))
            if reader_receiver(receiver));
        if sig.ident.unraw().to_string().starts_with("get_")
            && sig.inputs.len() == 1
            && reader
            && matches!(&sig.output, ReturnType::Type(_, ty) if !unit_type(ty))
        {
            self.report(
                &sig.ident,
                "no-get-prefix",
                format!("{} is a reader; omit the get_ prefix", sig.ident),
            );
        }
        if sig.inputs.iter().filter(|arg| matches!(arg, FnArg::Typed(arg)
            if !test_only(&arg.attrs) && matches!(&*arg.ty, Type::Path(ty) if ty.qself.is_none() && ty.path.is_ident("bool"))))
            .nth(1).is_some()
        {
            self.report(&sig.ident, "bool-params", format!("{} takes multiple bare bool parameters; use domain enums or an Options type", sig.ident));
        }
        if check_types {
            let enclosing = self.parameters.len();
            self.bind_generics(&sig.generics);
            self.visit_signature(sig);
            self.parameters.truncate(enclosing);
        }
    }

    fn trait_signature(&mut self, item: &syn::ItemTrait) {
        self.generics(&item.generics);
        for bound in &item.supertraits {
            self.visit_type_param_bound(bound);
        }
        let enclosing = self.parameters.len();
        for member in &item.items {
            if test_only(attrs::trait_item(member)) {
                continue;
            }
            match member {
                TraitItem::Fn(item) => self.signature(&item.sig, true),
                TraitItem::Const(item) => {
                    self.generics(&item.generics);
                    self.visit_type(&item.ty);
                }
                TraitItem::Type(item) => {
                    self.generics(&item.generics);
                    for bound in &item.bounds {
                        self.visit_type_param_bound(bound);
                    }
                    if let Some((_, ty)) = &item.default {
                        self.visit_type(ty);
                    }
                }
                _ => {}
            }
            self.parameters.truncate(enclosing);
        }
    }

    fn impl_signature(&mut self, item: &syn::ItemImpl) {
        self.bind_generics(&item.generics);
        let public_type = match ungrouped(&item.self_ty) {
            Type::Path(path) if path.qself.is_none() => {
                matches!(self.resolver.path(&path.path), Target::Local(true))
            }
            _ => false,
        };
        if let Some((_, path, _)) = &item.trait_ {
            if public_type {
                self.visit_path(path);
                self.visit_type(&item.self_ty);
                self.visit_generics(&item.generics);
            }
            return;
        }
        if public_type {
            self.visit_type(&item.self_ty);
            self.visit_generics(&item.generics);
        }
        let enclosing = self.parameters.len();
        for member in &item.items {
            if test_only(attrs::impl_item(member)) {
                continue;
            }
            match member {
                ImplItem::Fn(item) if public(&item.vis) => self.signature(&item.sig, public_type),
                ImplItem::Const(item) if public_type && public(&item.vis) => {
                    self.generics(&item.generics);
                    self.visit_type(&item.ty);
                }
                _ => {}
            }
            self.parameters.truncate(enclosing);
        }
    }

    fn generics(&mut self, generics: &Generics) {
        self.bind_generics(generics);
        self.visit_generics(generics);
    }

    fn bind_generics(&mut self, generics: &Generics) {
        self.parameters
            .extend(generics.params.iter().filter_map(|param| match param {
                GenericParam::Type(param) => Some(param.ident.unraw().to_string()),
                GenericParam::Const(param) => Some(param.ident.unraw().to_string()),
                GenericParam::Lifetime(_) => None,
            }));
    }

    fn external(&mut self, target: Target, line: usize) {
        let modules = self.resolver.modules;
        let gpu_module = modules.in_gpu_module(self.resolver.module);
        let parts = match target {
            Target::External(parts) => parts,
            // Re-exporting the entire module (including a glob) also exposes wgpu.
            Target::Module(id)
                if matches!(self.package, "oxiview" | "oxiview-app")
                    && modules.in_gpu_module(id)
                    && !gpu_module =>
            {
                vec!["wgpu".into()]
            }
            _ => return,
        };
        if signature_root(&parts)
            .is_some_and(|root| forbidden_signature(root, self.package, gpu_module))
        {
            self.findings.push(Finding::new(
                self.path,
                line,
                "acl-public-signature",
                format!(
                    "public API exposes {}; use an oxiview boundary type",
                    parts.join("::")
                ),
            ));
        }
    }

    fn report(&mut self, ident: &syn::Ident, rule: &'static str, message: String) {
        self.findings.push(Finding::new(
            self.path,
            ident.span().start().line,
            rule,
            message,
        ));
    }
}

impl Visit<'_> for Api<'_> {
    fn visit_path(&mut self, path: &syn::Path) {
        let generic = path.leading_colon.is_none()
            && !self.parameters.is_empty()
            && path
                .segments
                .first()
                .is_some_and(|segment| self.parameters.iter().any(|param| segment.ident == param));
        if !generic {
            self.external(self.resolver.path(path), path.span().start().line);
        }
        visit::visit_path(self, path);
    }

    fn visit_attribute(&mut self, _attribute: &syn::Attribute) {}

    fn visit_fn_arg(&mut self, arg: &FnArg) {
        if !test_only(attrs::fn_arg(arg)) {
            visit::visit_fn_arg(self, arg);
        }
    }

    fn visit_generic_param(&mut self, arg: &GenericParam) {
        if !test_only(attrs::generic_param(arg)) {
            visit::visit_generic_param(self, arg);
        }
    }

    fn visit_pat(&mut self, _pat: &syn::Pat) {}
}

fn reader_receiver(receiver: &syn::Receiver) -> bool {
    receiver.mutability.is_none()
        && matches!(ungrouped(&receiver.ty), Type::Reference(reference)
            if reference.mutability.is_none() && matches!(ungrouped(&reference.elem),
                Type::Path(path) if path.qself.is_none() && path.path.is_ident("Self")))
}

fn unit_type(ty: &Type) -> bool {
    matches!(ungrouped(ty), Type::Tuple(tuple) if tuple.elems.is_empty())
}

fn ungrouped(mut ty: &Type) -> &Type {
    loop {
        ty = match ty {
            Type::Group(group) => &group.elem,
            Type::Paren(paren) => &paren.elem,
            _ => return ty,
        };
    }
}
