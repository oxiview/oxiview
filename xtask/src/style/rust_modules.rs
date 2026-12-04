//! Maps external and inline Rust modules to files and lexical scopes.

use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

use syn::{Item, ext::IdentExt};

use super::{
    RustFile, attrs,
    paths::{Bindings, Resolver, Target, imports},
};

pub(super) struct Module<'a> {
    pub file: usize,
    pub items: &'a [Item],
    pub parent: Option<usize>,
    pub root: usize,
    pub test_only: bool,
    pub reachable: bool,
    pub sleep_allowed: bool,
    pub children: HashMap<String, Vec<usize>>,
    public_children: Vec<usize>,
    pub bindings: Bindings,
    pub id: usize,
}

pub(super) struct Modules<'a> {
    pub nodes: Vec<Module<'a>>,
    pub production_files: HashSet<usize>,
}

impl<'a> Modules<'a> {
    pub(super) fn build(src: &Path, files: &'a [RustFile<'_>]) -> Self {
        let mut builder = Builder {
            files,
            by_path: files
                .iter()
                .enumerate()
                .map(|(id, file)| (file.path, id))
                .collect(),
            result: Self {
                nodes: Vec::new(),
                production_files: HashSet::new(),
            },
            seen: HashSet::new(),
            active: HashSet::new(),
        };
        // Cargo entry points precede orphaned source files. Shallower orphans
        // precede their children so test-only declarations can still own them.
        let mut roots: Vec<_> = (0..files.len()).collect();
        roots.sort_by_key(|&id| {
            let path = files[id].path;
            let entry = path == src.join("lib.rs") || path == src.join("main.rs");
            (!entry, path.components().count(), path)
        });
        for file in roots {
            if !builder.seen.contains(&file) {
                let path = files[file].path;
                let owns_dir = path == src.join("lib.rs")
                    || path.ends_with("main.rs")
                    || path.parent().is_some_and(|parent| {
                        parent == src.join("bin") || parent == src.with_file_name("tests")
                    });
                builder.file(
                    file,
                    Placement {
                        parent: None,
                        reachable: true,
                        test_only: false,
                        sleep_allowed: false,
                    },
                    owns_dir,
                );
            }
        }
        builder.result.follow_reexports();
        builder.result
    }

    pub(super) fn in_gpu_module(&self, mut id: usize) -> bool {
        while let Some(parent) = self.nodes[id].parent {
            if parent == self.nodes[id].root {
                return self.nodes[parent]
                    .children
                    .get("gpu")
                    .is_some_and(|children| children.contains(&id));
            }
            id = parent;
        }
        false
    }

    fn follow_reexports(&mut self) {
        let mut visited = HashSet::new();
        let mut next: Vec<_> = self
            .nodes
            .iter()
            .filter(|node| node.reachable && !node.test_only)
            .map(|node| node.id)
            .collect();
        while let Some(id) = next.pop() {
            if !visited.insert(id) || self.nodes[id].test_only {
                continue;
            }
            self.nodes[id].reachable = true;
            let module = &self.nodes[id];
            next.extend(&module.public_children);
            let resolver = Resolver {
                modules: self,
                module: id,
                scopes: &[],
                test: false,
            };
            for item in module.items {
                if let Item::Use(item) = item
                    && attrs::public(&item.vis)
                    && !attrs::test_only(&item.attrs)
                {
                    for import in imports(item) {
                        if let Target::Module(target) = resolver.import(&import) {
                            next.push(target);
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Placement {
    parent: Option<usize>,
    reachable: bool,
    test_only: bool,
    sleep_allowed: bool,
}

struct Builder<'a> {
    files: &'a [RustFile<'a>],
    by_path: HashMap<&'a Path, usize>,
    result: Modules<'a>,
    seen: HashSet<usize>,
    active: HashSet<usize>,
}

impl<'a> Builder<'a> {
    #[expect(
        clippy::expect_used,
        reason = "collected Rust source paths have a parent directory and file stem"
    )]
    fn file(&mut self, file: usize, mut placement: Placement, owns_dir: bool) -> Option<usize> {
        if !self.active.insert(file) {
            return None;
        }
        self.seen.insert(file);
        let source = &self.files[file];
        placement.test_only |= source.test_only;
        if !placement.test_only {
            self.result.production_files.insert(file);
        }
        let parent_dir = source.path.parent().expect("relative file has a parent");
        let search_dir = if owns_dir || source.path.ends_with("mod.rs") {
            parent_dir.into()
        } else {
            parent_dir.join(source.path.file_stem().expect("Rust source has a stem"))
        };
        let id = self.module(&source.ast.items, file, placement, &search_dir, parent_dir);
        self.active.remove(&file);
        Some(id)
    }

    fn module(
        &mut self,
        items: &'a [Item],
        file: usize,
        placement: Placement,
        search_dir: &Path,
        path_dir: &Path,
    ) -> usize {
        let Placement {
            parent,
            reachable,
            test_only,
            sleep_allowed,
        } = placement;
        let id = self.result.nodes.len();
        let root = parent.map_or(id, |parent| self.result.nodes[parent].root);
        let bindings = items
            .iter()
            .fold(Bindings::default(), |mut bindings, item| {
                bindings.add(item, attrs::test_only(attrs::item(item)));
                bindings
            });
        self.result.nodes.push(Module {
            file,
            items,
            parent,
            root,
            test_only,
            reachable,
            sleep_allowed,
            children: HashMap::new(),
            public_children: Vec::new(),
            bindings,
            id,
        });
        for item in items {
            let Item::Mod(module) = item else { continue };
            let name = module.ident.unraw().to_string();
            let reachable = reachable && attrs::public(&module.vis);
            let test_only = test_only || attrs::test_only(&module.attrs);
            let sleep_allowed = sleep_allowed
                || attrs::excuses_sleep(&module.attrs)
                || has_sleep_comment(
                    &self.files[file],
                    &module.attrs,
                    module.mod_token.span.start().line,
                );
            let child_placement = Placement {
                parent: Some(id),
                reachable,
                test_only,
                sleep_allowed,
            };
            let explicit_path = module
                .attrs
                .iter()
                .find_map(|attr| attrs::value(attr, "path"));
            let child = match &module.content {
                Some((_, content)) => {
                    let subdir = search_dir.join(explicit_path.as_deref().unwrap_or(&name));
                    Some(self.module(content, file, child_placement, &subdir, &subdir))
                }
                None => self
                    .external(&name, search_dir, path_dir, explicit_path.as_deref())
                    .and_then(|file| self.file(file, child_placement, explicit_path.is_some())),
            };
            if let Some(child) = child {
                if attrs::public(&module.vis) {
                    self.result.nodes[id].public_children.push(child);
                }
                self.result.nodes[id]
                    .children
                    .entry(name)
                    .or_default()
                    .push(child);
            }
        }
        id
    }

    fn external(
        &self,
        name: &str,
        search_dir: &Path,
        path_dir: &Path,
        explicit_path: Option<&str>,
    ) -> Option<usize> {
        if let Some(path) = explicit_path {
            return self
                .by_path
                .get(normalize(&path_dir.join(path)).as_path())
                .copied();
        }
        let sibling = search_dir.join(format!("{name}.rs"));
        let legacy = search_dir.join(name).join("mod.rs");
        self.by_path
            .get(sibling.as_path())
            .or_else(|| self.by_path.get(legacy.as_path()))
            .copied()
    }
}

pub(super) fn has_sleep_comment(
    file: &RustFile<'_>,
    attrs: &[syn::Attribute],
    line: usize,
) -> bool {
    let start = attrs
        .first()
        .map_or(line, |attr| attr.pound_token.span.start().line);
    file.excuses
        .iter()
        .any(|&comment| (start.saturating_sub(1)..line).contains(&comment))
}

fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                result.pop();
            }
            part => result.push(part.as_os_str()),
        }
    }
    result
}
