//! Resolves scoped imports for the architecture and test call checks.

use std::collections::{HashMap, HashSet};

use syn::{
    Item, ItemUse, Path, UseTree,
    ext::IdentExt,
    visit::{self, Visit},
};

use super::{attrs, modules::Modules};

#[derive(Clone)]
pub(super) struct SourcePath {
    parts: Vec<String>,
    absolute: bool,
}

impl SourcePath {
    pub(super) fn from_syn(path: &Path) -> Self {
        Self {
            parts: path
                .segments
                .iter()
                .map(|segment| segment.ident.unraw().to_string())
                .collect(),
            absolute: path.leading_colon.is_some(),
        }
    }
}

pub(super) struct Import {
    path: SourcePath,
    name: Option<String>,
}

pub(super) fn imports(item: &ItemUse) -> Vec<Import> {
    let mut result = Vec::new();
    let mut prefix = SourcePath {
        parts: Vec::new(),
        absolute: item.leading_colon.is_some(),
    };
    use_leaves(&item.tree, &mut prefix, &mut result);
    result
}

fn use_leaves(tree: &UseTree, prefix: &mut SourcePath, result: &mut Vec<Import>) {
    match tree {
        UseTree::Path(path) => {
            prefix.parts.push(path.ident.unraw().to_string());
            use_leaves(&path.tree, prefix, result);
            prefix.parts.pop();
        }
        UseTree::Group(group) => {
            for tree in &group.items {
                use_leaves(tree, prefix, result);
            }
        }
        UseTree::Name(name) => {
            let mut path = prefix.clone();
            if name.ident != "self" {
                path.parts.push(name.ident.unraw().to_string());
            }
            let name = path.parts.last().cloned();
            result.push(Import { path, name });
        }
        UseTree::Rename(rename) => {
            let mut path = prefix.clone();
            if rename.ident != "self" {
                path.parts.push(rename.ident.unraw().to_string());
            }
            result.push(Import {
                path,
                name: Some(rename.rename.unraw().to_string()),
            });
        }
        UseTree::Glob(_) => result.push(Import {
            path: prefix.clone(),
            name: None,
        }),
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    names: HashMap<String, Vec<Binding>>,
    globs: Vec<(SourcePath, bool)>,
}

struct Binding {
    target: BindingTarget,
    test_only: bool,
}

enum BindingTarget {
    Import(SourcePath),
    Local(bool),
    Alias {
        public: bool,
        paths: Vec<SourcePath>,
    },
}

#[derive(Default)]
struct AliasPaths(Vec<SourcePath>);

impl Visit<'_> for AliasPaths {
    fn visit_path(&mut self, path: &Path) {
        self.0.push(SourcePath::from_syn(path));
        visit::visit_path(self, path);
    }
}

impl Bindings {
    pub(super) fn add(&mut self, item: &Item, test_only: bool) {
        let (name, public_type) = match item {
            Item::Use(item) => {
                for import in imports(item) {
                    if let Some(name) = import.name {
                        self.insert(name, BindingTarget::Import(import.path), test_only);
                    } else {
                        self.globs.push((import.path, test_only));
                    }
                }
                return;
            }
            Item::ExternCrate(item) => {
                let root = item.ident.unraw().to_string();
                let name = item
                    .rename
                    .as_ref()
                    .map_or_else(|| root.clone(), |(_, ident)| ident.unraw().to_string());
                self.insert(
                    name,
                    BindingTarget::Import(SourcePath {
                        parts: vec![root],
                        absolute: true,
                    }),
                    test_only,
                );
                return;
            }
            Item::Struct(item) => (&item.ident, attrs::public(&item.vis)),
            Item::Enum(item) => (&item.ident, attrs::public(&item.vis)),
            Item::Union(item) => (&item.ident, attrs::public(&item.vis)),
            Item::Type(item) => {
                let mut paths = AliasPaths::default();
                paths.visit_type(&item.ty);
                self.insert(
                    item.ident.unraw().to_string(),
                    BindingTarget::Alias {
                        public: attrs::public(&item.vis),
                        paths: paths.0,
                    },
                    test_only,
                );
                return;
            }
            Item::Trait(item) => (&item.ident, false),
            Item::Fn(item) => (&item.sig.ident, false),
            Item::Const(item) => (&item.ident, false),
            Item::Static(item) => (&item.ident, false),
            _ => return,
        };
        self.insert(
            name.unraw().to_string(),
            BindingTarget::Local(public_type),
            test_only,
        );
    }

    fn insert(&mut self, name: String, target: BindingTarget, test_only: bool) {
        if name != "_" {
            self.names
                .entry(name)
                .or_default()
                .push(Binding { target, test_only });
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty() && self.globs.is_empty()
    }
}

pub(super) enum Target {
    External(Vec<String>),
    Local(bool),
    Module(usize),
    Unknown,
}

pub(super) struct Resolver<'a> {
    pub modules: &'a Modules<'a>,
    pub module: usize,
    pub scopes: &'a [Bindings],
    pub test: bool,
}

impl Resolver<'_> {
    pub(super) fn path(&self, path: &Path) -> Target {
        self.resolve(&SourcePath::from_syn(path), false, &mut HashSet::new())
    }

    pub(super) fn import(&self, import: &Import) -> Target {
        self.resolve(&import.path, true, &mut HashSet::new())
    }

    fn resolve(
        &self,
        path: &SourcePath,
        importing: bool,
        active: &mut HashSet<*const Binding>,
    ) -> Target {
        if path.absolute {
            return Target::External(path.parts.clone());
        }
        let Some((first, rest)) = path.parts.split_first() else {
            return Target::Unknown;
        };
        let module = &self.modules.nodes[self.module];
        let root = match first.as_str() {
            "crate" => Target::Module(module.root),
            "self" => Target::Module(self.module),
            "super" => module.parent.map_or(Target::Unknown, Target::Module),
            _ => {
                let target = self
                    .scopes
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(index, bindings)| {
                        self.lookup(self.module, bindings, &self.scopes[..=index], first, active)
                    })
                    .or_else(|| self.member(self.module, first, active));
                match target {
                    Some(target) => target,
                    None if importing || !rest.is_empty() => Target::External(vec![first.clone()]),
                    None => Target::Unknown,
                }
            }
        };
        self.extend(root, rest, active)
    }

    fn member(
        &self,
        id: usize,
        name: &str,
        active: &mut HashSet<*const Binding>,
    ) -> Option<Target> {
        let module = &self.modules.nodes[id];
        if let Some(child) = module.children.get(name).and_then(|children| {
            children
                .iter()
                .find(|&&child| self.test || !self.modules.nodes[child].test_only)
        }) {
            return Some(Target::Module(*child));
        }
        self.lookup(id, &module.bindings, &[], name, active)
    }

    fn lookup(
        &self,
        module: usize,
        bindings: &Bindings,
        scopes: &[Bindings],
        name: &str,
        active: &mut HashSet<*const Binding>,
    ) -> Option<Target> {
        let resolver = Resolver {
            module,
            scopes,
            modules: self.modules,
            test: self.test,
        };
        if let Some(candidates) = bindings.names.get(name) {
            for binding in candidates.iter().rev() {
                if (binding.test_only && !self.test) || !active.insert(binding) {
                    continue;
                }
                let target = match &binding.target {
                    BindingTarget::Import(path) => resolver.resolve(path, true, active),
                    BindingTarget::Local(public) => Target::Local(*public),
                    BindingTarget::Alias { public, paths } => {
                        // A type alias can carry a raw device (including inside generics)
                        // across the opt-in namespace under a different spelling.
                        if self.modules.in_gpu_module(module) {
                            paths.iter().map(|path| resolver.resolve(path, false, active))
                                .find(|target| matches!(target, Target::External(parts) if signature_root(parts) == Some("wgpu")))
                                .unwrap_or(Target::Local(*public))
                        } else {
                            Target::Local(*public)
                        }
                    }
                };
                active.remove(&(binding as *const Binding));
                return Some(target);
            }
        }
        for (path, test_only) in &bindings.globs {
            if (*test_only && !self.test) || active.len() > 64 {
                continue;
            }
            // A glob can re-export another module's glob. The same lookup
            // cannot establish a binding when revisited along that chain.
            let marker = std::ptr::from_ref(path).cast::<Binding>();
            if !active.insert(marker) {
                continue;
            }
            let target = match resolver.resolve(path, true, active) {
                Target::Module(id) => self.member(id, name, active),
                Target::External(mut parts)
                    if std_glob_member(&parts, name)
                        || self.modules.in_gpu_module(module)
                            && signature_root(&parts) == Some("wgpu") =>
                {
                    parts.push(name.into());
                    Some(Target::External(parts))
                }
                _ => None,
            };
            active.remove(&marker);
            if target.is_some() {
                return target;
            }
        }
        None
    }

    fn extend(
        &self,
        target: Target,
        rest: &[String],
        active: &mut HashSet<*const Binding>,
    ) -> Target {
        let Some((part, tail)) = rest.split_first() else {
            return target;
        };
        match target {
            Target::External(mut parts) => {
                parts.extend_from_slice(rest);
                Target::External(parts)
            }
            Target::Module(id) => {
                let target = if part == "super" {
                    self.modules.nodes[id]
                        .parent
                        .map_or(Target::Unknown, Target::Module)
                } else {
                    self.member(id, part, active).unwrap_or(Target::Unknown)
                };
                self.extend(target, tail, active)
            }
            _ => Target::Unknown,
        }
    }
}

fn std_glob_member(parts: &[String], name: &str) -> bool {
    match parts.split_first() {
        Some((root, tail)) if root == "std" => match tail {
            [] => matches!(name, "fs" | "net" | "env" | "process" | "time" | "thread"),
            [module] if module == "time" => matches!(name, "Instant" | "SystemTime"),
            [module] if module == "thread" => matches!(name, "spawn" | "Builder" | "sleep"),
            _ => false,
        },
        _ => false,
    }
}

pub(super) fn forbidden_domain(parts: &[String]) -> bool {
    matches!(parts, [root, module, tail @ ..] if root == "std" && match module.as_str() {
        "fs" | "net" | "process" | "env" => true,
        "time" => tail.first().is_some_and(|part| matches!(part.as_str(), "Instant" | "SystemTime")),
        "thread" => tail.first().is_some_and(|part| matches!(part.as_str(), "spawn" | "Builder")),
        _ => false,
    })
}

pub(super) fn signature_root(parts: &[String]) -> Option<&str> {
    match parts {
        [package, module, tail @ ..]
            if package == "oxiview_app"
                && module == "gpu"
                && tail.first().is_none_or(|item| item == "wgpu") =>
        {
            Some("wgpu")
        }
        [root, ..] => Some(root),
        [] => None,
    }
}

pub(super) fn forbidden_signature(root: &str, package: &str, gpu_module: bool) -> bool {
    match root {
        "wgpu" => {
            !(package == "oxiview-render-wgpu"
                || gpu_module && matches!(package, "oxiview" | "oxiview-app"))
        }
        "kurbo" | "peniko" | "taffy" | "parley" | "fontique" | "swash" | "skrifa" | "harfrust"
        | "icu_segmenter" | "glifo" | "guillotiere" | "half" | "vello" | "vello_gpu"
        | "vello_cpu" | "vello_common" | "fearless_simd" | "objc2" | "objc2_foundation"
        | "objc2_app_kit" | "objc2_metal" | "objc2_quartz_core" | "block2" | "notify"
        | "notify_types" | "lsp_server" | "url" | "png" | "image" | "pulldown_cmark" | "resvg"
        | "fermaid" | "ratex_layout" | "ratex_parser" | "ratex_types" | "ratex_katex_fonts"
        | "unicode_bidi" | "unicode_linebreak" => true,
        _ => false,
    }
}
