//! Walks Rust ASTs while preserving production, test, and import scopes.

use syn::{
    Block, Expr, ImplItem, Item, Macro, Stmt, TraitItem,
    spanned::Spanned,
    visit::{self, Visit},
};

use crate::deps::Layer;

use super::super::Finding;
use super::{
    RustFile, attrs,
    modules::{Module, Modules, has_sleep_comment},
    paths::{Bindings, Resolver, Target, forbidden_domain, imports},
    signatures, spans,
};

pub(super) fn check_module(
    file: &RustFile<'_>,
    name: &str,
    layer: Option<&Layer>,
    module: &Module<'_>,
    modules: &Modules<'_>,
    findings: &mut Vec<Finding>,
) {
    let mut visitor = Checker {
        file,
        name,
        module,
        modules,
        findings,
        scopes: Vec::new(),
        test_scope: TestScope {
            active: module.test_only,
            sleep_allowed: module.sleep_allowed,
        },
        facade: layer.is_some_and(|layer| layer.role == "facade"),
        pure: layer.is_some_and(|layer| layer.pure_domain),
        background_pool: BackgroundPoolScope::Outside,
        span_domain: spans::domain(name),
    };
    for item in module.items {
        visitor.visit_item(item);
    }
}

struct TestScope {
    active: bool,
    sleep_allowed: bool,
}

struct Checker<'a> {
    file: &'a RustFile<'a>,
    name: &'a str,
    module: &'a Module<'a>,
    modules: &'a Modules<'a>,
    findings: &'a mut Vec<Finding>,
    scopes: Vec<Bindings>,
    test_scope: TestScope,
    facade: bool,
    pure: bool,
    background_pool: BackgroundPoolScope,
    span_domain: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BackgroundPoolScope {
    Outside,
    Implementation,
    Constructor,
}

impl Checker<'_> {
    fn resolver(&self) -> Resolver<'_> {
        Resolver {
            modules: self.modules,
            module: self.module.id,
            scopes: &self.scopes,
            test: self.test_scope.active,
        }
    }

    fn report(&mut self, line: usize, rule: &'static str, message: impl Into<String>) {
        self.findings
            .push(Finding::new(self.file.path, line, rule, message));
    }

    fn in_test_scope(&mut self, attributes: &[syn::Attribute], visit: impl FnOnce(&mut Self)) {
        let previous = self.test_scope.active;
        self.test_scope.active = previous || attrs::test_only(attributes);
        visit(self);
        self.test_scope.active = previous;
    }

    fn in_sleep_scope(
        &mut self,
        attributes: &[syn::Attribute],
        line: usize,
        visit: impl FnOnce(&mut Self),
    ) {
        let previous = self.test_scope.sleep_allowed;
        self.test_scope.sleep_allowed = previous
            || attrs::excuses_sleep(attributes)
            || has_sleep_comment(self.file, attributes, line);
        visit(self);
        self.test_scope.sleep_allowed = previous;
    }

    fn inspect_inline_module(&mut self, module: &syn::ItemMod) {
        let Some((braces, items)) = &module.content else {
            return;
        };
        if self.modules.production_files.contains(&self.module.file)
            && attrs::test_only(&module.attrs)
        {
            let start = module.attrs.first().map_or_else(
                || module.mod_token.span.start().line,
                |attr| attr.pound_token.span.start().line,
            );
            let lines = braces.span.close().end().line - start + 1;
            if lines > 80 {
                self.report(
                    start,
                    "inline-test-length",
                    format!("inline test module has {lines} lines (maximum 80)"),
                );
            }
        }
        // Items in indexed module scopes are visited separately, with their own imports.
        if self
            .module
            .items
            .iter()
            .any(|item| matches!(item, Item::Mod(candidate) if std::ptr::eq(module, candidate)))
        {
            return;
        }
        self.in_sleep_scope(&module.attrs, module.mod_token.span.start().line, |this| {
            let depth = this.scopes.len();
            this.push_bindings(items.iter());
            for item in items {
                this.visit_item(item);
            }
            this.scopes.truncate(depth);
        });
    }

    fn api(&mut self, item: &Item) {
        let resolver = Resolver {
            modules: self.modules,
            module: self.module.id,
            scopes: &self.scopes,
            test: false,
        };
        signatures::check(
            item,
            resolver,
            self.file.path,
            self.name,
            self.module.reachable,
            self.findings,
        );
    }

    fn domain_path(&mut self, target: Target, span: proc_macro2::Span) {
        if let Target::External(parts) = target
            && forbidden_domain(&parts)
            && !(self.background_pool == BackgroundPoolScope::Constructor
                && matches!(
                    parts.as_slice(),
                    [root, module, item, ..]
                        if root == "std" && module == "thread" && item == "Builder"
                ))
        {
            self.report(
                span.start().line,
                "pure-domain",
                format!("{} uses ambient system services", parts.join("::")),
            );
        }
    }

    fn push_bindings<'a>(&mut self, items: impl Iterator<Item = &'a Item>) {
        let mut bindings = Bindings::default();
        for item in items {
            bindings.add(item, attrs::test_only(attrs::item(item)));
        }
        if !bindings.is_empty() {
            self.scopes.push(bindings);
        }
    }
}

impl Visit<'_> for Checker<'_> {
    fn visit_item(&mut self, item: &Item) {
        if self.facade
            && self
                .file
                .path
                .components()
                .nth(2)
                .is_some_and(|part| part.as_os_str() == "src")
            && !matches!(item, Item::Mod(_) | Item::Use(_) | Item::Type(_))
            && !matches!(item, Item::Macro(mac) if mac.ident.is_some() && mac.mac.path.is_ident("macro_rules"))
        {
            self.report(
                item.span().start().line,
                "thin-facade",
                "facade items must be modules, imports, type aliases, or macro_rules! definitions",
            );
        }
        self.in_test_scope(attrs::item(item), |this| {
            if !this.test_scope.active {
                this.api(item);
            }
            match item {
                Item::Mod(module) => this.inspect_inline_module(module),
                Item::Impl(impl_block) => {
                    let previous = this.background_pool;
                    if this.name == "oxiview-reactive"
                        && impl_block.trait_.is_none()
                        && matches!(
                            &*impl_block.self_ty,
                            syn::Type::Path(ty)
                                if ty.qself.is_none() && ty.path.is_ident("BackgroundPool")
                        )
                    {
                        if previous != BackgroundPoolScope::Constructor {
                            this.background_pool = BackgroundPoolScope::Implementation;
                        }
                    } else if previous != BackgroundPoolScope::Constructor {
                        this.background_pool = BackgroundPoolScope::Outside;
                    }
                    visit::visit_item(this, item);
                    this.background_pool = previous;
                }
                Item::Fn(function) if this.test_scope.active && !this.test_scope.sleep_allowed => {
                    this.in_sleep_scope(
                        &function.attrs,
                        function.sig.fn_token.span.start().line,
                        |this| visit::visit_item(this, item),
                    );
                }
                _ => visit::visit_item(this, item),
            }
        });
    }

    fn visit_impl_item(&mut self, item: &ImplItem) {
        self.in_test_scope(attrs::impl_item(item), |this| {
            let previous = this.background_pool;
            if let ImplItem::Fn(function) = item
                && this.background_pool == BackgroundPoolScope::Implementation
                && function.sig.ident == "new"
            {
                this.background_pool = BackgroundPoolScope::Constructor;
            }
            if this.test_scope.active
                && let ImplItem::Fn(function) = item
            {
                this.in_sleep_scope(
                    &function.attrs,
                    function.sig.fn_token.span.start().line,
                    |this| visit::visit_impl_item(this, item),
                );
            } else {
                visit::visit_impl_item(this, item);
            }
            this.background_pool = previous;
        });
    }

    fn visit_trait_item(&mut self, item: &TraitItem) {
        self.in_test_scope(attrs::trait_item(item), |this| {
            if this.test_scope.active
                && let TraitItem::Fn(function) = item
            {
                this.in_sleep_scope(
                    &function.attrs,
                    function.sig.fn_token.span.start().line,
                    |this| visit::visit_trait_item(this, item),
                );
            } else {
                visit::visit_trait_item(this, item);
            }
        });
    }

    fn visit_foreign_item(&mut self, item: &syn::ForeignItem) {
        self.in_test_scope(attrs::foreign_item(item), |this| {
            visit::visit_foreign_item(this, item);
        });
    }

    fn visit_fn_arg(&mut self, arg: &syn::FnArg) {
        self.in_test_scope(attrs::fn_arg(arg), |this| visit::visit_fn_arg(this, arg));
    }

    fn visit_generic_param(&mut self, param: &syn::GenericParam) {
        self.in_test_scope(attrs::generic_param(param), |this| {
            visit::visit_generic_param(this, param);
        });
    }

    fn visit_expr(&mut self, expr: &Expr) {
        self.in_test_scope(attrs::expr(expr), |this| visit::visit_expr(this, expr));
    }

    fn visit_arm(&mut self, arm: &syn::Arm) {
        self.in_test_scope(&arm.attrs, |this| visit::visit_arm(this, arm));
    }

    fn visit_field(&mut self, field: &syn::Field) {
        self.in_test_scope(&field.attrs, |this| visit::visit_field(this, field));
    }

    fn visit_field_value(&mut self, field: &syn::FieldValue) {
        self.in_test_scope(&field.attrs, |this| visit::visit_field_value(this, field));
    }

    fn visit_variant(&mut self, variant: &syn::Variant) {
        self.in_test_scope(&variant.attrs, |this| visit::visit_variant(this, variant));
    }

    fn visit_local(&mut self, local: &syn::Local) {
        self.in_test_scope(&local.attrs, |this| visit::visit_local(this, local));
    }

    fn visit_stmt_macro(&mut self, stmt: &syn::StmtMacro) {
        self.in_test_scope(&stmt.attrs, |this| visit::visit_stmt_macro(this, stmt));
    }

    fn visit_block(&mut self, block: &Block) {
        let depth = self.scopes.len();
        self.push_bindings(block.stmts.iter().filter_map(|stmt| match stmt {
            Stmt::Item(item) => Some(item),
            _ => None,
        }));
        visit::visit_block(self, block);
        self.scopes.truncate(depth);
    }

    fn visit_attribute(&mut self, _attribute: &syn::Attribute) {}

    fn visit_path(&mut self, path: &syn::Path) {
        if !self.test_scope.active && self.pure {
            self.domain_path(self.resolver().path(path), path.span());
        }
        visit::visit_path(self, path);
    }

    fn visit_item_use(&mut self, item: &syn::ItemUse) {
        if !self.test_scope.active && self.pure {
            for import in imports(item) {
                self.domain_path(self.resolver().import(&import), item.use_token.span);
            }
        }
    }

    fn visit_expr_call(&mut self, call: &syn::ExprCall) {
        if self.test_scope.active
            && !self.test_scope.sleep_allowed
            && let Expr::Path(path) = ungrouped_expr(&call.func)
            && path.qself.is_none()
            && let Target::External(parts) = self.resolver().path(&path.path)
            && (parts == ["std", "thread", "sleep"] || parts == ["thread", "sleep"])
        {
            self.report(
                path.path.span().start().line,
                "no-test-sleep",
                "synchronize the test without thread::sleep",
            );
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, mac: &Macro) {
        if !self.test_scope.active
            && let Some(domain) = self.span_domain
            && let Some((span, message)) = spans::invalid_span(mac, domain)
        {
            self.report(span.start().line, "tracing-span", message);
        }
        // Bare macros resolve in the macro namespace, so importing std::env
        // does not turn env!() into a reference to the std::env module.
        if mac.path.leading_colon.is_some() || mac.path.segments.len() > 1 {
            self.visit_path(&mac.path);
        }
        // Common expression macros hide Rust arguments from syn's regular AST.
        if (!self.test_scope.active && self.pure
            || self.test_scope.active && !self.test_scope.sleep_allowed)
            && !mac.path.is_ident("macro_rules")
        {
            use syn::{parse::Parser, punctuated::Punctuated};
            if let Ok(args) =
                Punctuated::<Expr, syn::Token![,]>::parse_terminated.parse2(mac.tokens.clone())
            {
                for expr in &args {
                    self.visit_expr(expr);
                }
            }
        }
    }
}

fn ungrouped_expr(mut expr: &Expr) -> &Expr {
    loop {
        expr = match expr {
            Expr::Group(group) => &group.expr,
            Expr::Paren(paren) => &paren.expr,
            _ => return expr,
        };
    }
}
