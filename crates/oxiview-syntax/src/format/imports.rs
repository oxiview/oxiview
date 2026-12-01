//! Groups attribute-free imports by visibility and path, preserving opaque use items.

use super::{
    layout::{Decoration, INDENT, WIDTH, comment_ranges, fits, newline, snippet},
    module::{Part, Section, visibility},
};
use crate::source::Text;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
use syn::{ItemUse, UseTree};

#[derive(Default)]
pub(super) struct Imports {
    visibilities: BTreeMap<String, VisibilityGroup>,
}

impl Imports {
    pub(super) fn add(
        &mut self,
        text: &Text<'_>,
        item: &ItemUse,
        range: Range<usize>,
        mut trivia: Decoration,
    ) {
        let visibility = self.visibilities.entry(visibility(&item.vis)).or_default();
        if !item.attrs.is_empty() || has_empty_group(&item.tree) {
            let part = Part::new(Section::Imports, snippet(text, range, 0), trivia);
            if item.attrs.is_empty() {
                visibility.opaque.push(part);
            } else {
                visibility.attributed.push(part);
            }
            return;
        }
        let group = if item.leading_colon.is_some() {
            &mut visibility.absolute
        } else {
            &mut visibility.relative
        };
        let mut roots = BTreeMap::new();
        add_root(&item.tree, &mut roots);
        // A grouped import can fan out into several statements. Its attached
        // comments follow the first canonical root of that import.
        if let Some((root, _)) = roots.first_key_value() {
            let root_trivia = group.trivia.entry(root.clone()).or_default();
            root_trivia.leading.append(&mut trivia.leading);
            root_trivia.leading.extend(comment_ranges(text, range));
            root_trivia.leading.append(&mut trivia.suffix);
        }
        for (name, branch) in roots {
            group.branches.entry(name).or_default().merge(branch);
        }
    }

    pub(super) fn into_parts(self) -> Vec<Part> {
        let mut parts = Vec::new();
        for (vis, group) in self.visibilities {
            let prefix = if vis.is_empty() {
                "use ".into()
            } else {
                format!("{vis} use ")
            };
            parts.extend(group.absolute.into_parts(&format!("{prefix}::")));
            parts.extend(group.relative.into_parts(&prefix));
            parts.extend(group.opaque);
            parts.extend(group.attributed);
        }
        parts
    }
}

#[derive(Default)]
struct VisibilityGroup {
    absolute: ImportGroup,
    relative: ImportGroup,
    opaque: Vec<Part>,
    attributed: Vec<Part>,
}

#[derive(Default)]
struct ImportGroup {
    branches: BTreeMap<String, Branch>,
    trivia: BTreeMap<String, Decoration>,
}

impl ImportGroup {
    fn into_parts(mut self, prefix: &str) -> impl Iterator<Item = Part> {
        let prefix = prefix.to_owned();
        self.branches.into_iter().map(move |(name, branch)| {
            let rendered = branch.render(name.clone(), 0, prefix.chars().count(), 1);
            Part::new(
                Section::Imports,
                format!("{prefix}{rendered};"),
                self.trivia.remove(&name).unwrap_or_default(),
            )
        })
    }
}

#[derive(Default)]
struct Branch {
    bindings: BTreeSet<Option<String>>,
    children: BTreeMap<String, Self>,
}

impl Branch {
    fn merge(&mut self, other: Self) {
        self.bindings.extend(other.bindings);
        for (name, child) in other.children {
            self.children.entry(name).or_default().merge(child);
        }
    }

    fn render(
        &self,
        mut name: String,
        indent: usize,
        column: usize,
        suffix_width: usize,
    ) -> String {
        if self.children.is_empty()
            && self.bindings.len() == 1
            && let Some(binding) = self.bindings.first()
        {
            push_alias(&mut name, binding.as_deref());
            return name;
        }
        name.push_str("::");
        let column = column + name.chars().count();
        if self.bindings.is_empty()
            && self.children.len() == 1
            && let Some((child_name, child)) = self.children.first_key_value()
        {
            name.push_str(&child.render(child_name.clone(), indent, column, suffix_width));
            return name;
        }

        if column + suffix_width < WIDTH {
            let mut inline = String::new();
            self.push_group(&mut inline, None);
            if fits(&inline, column + suffix_width, WIDTH) {
                name.push_str(&inline);
                return name;
            }
        }
        self.push_group(&mut name, Some(indent));
        name
    }

    fn push_group(&self, output: &mut String, indent: Option<usize>) {
        output.push('{');
        let mut first = true;
        for binding in &self.bindings {
            group_separator(output, indent, &mut first);
            output.push_str("self");
            push_alias(output, binding.as_deref());
        }
        for (name, child) in &self.children {
            group_separator(output, indent, &mut first);
            if let Some(indent) = indent {
                let child_indent = indent + INDENT;
                output.push_str(&child.render(name.clone(), child_indent, child_indent, 1));
            } else {
                child.push_flat_path(output, name);
            }
        }
        if let Some(indent) = indent {
            output.push(',');
            newline(output, indent);
        }
        output.push('}');
    }

    fn push_flat_path(&self, output: &mut String, name: &str) {
        output.push_str(name);
        if self.children.is_empty()
            && self.bindings.len() == 1
            && let Some(binding) = self.bindings.first()
        {
            push_alias(output, binding.as_deref());
            return;
        }
        output.push_str("::");
        if self.bindings.is_empty()
            && self.children.len() == 1
            && let Some((child_name, child)) = self.children.first_key_value()
        {
            child.push_flat_path(output, child_name);
        } else {
            self.push_group(output, None);
        }
    }
}

fn group_separator(output: &mut String, indent: Option<usize>, first: &mut bool) {
    if !*first {
        output.push(',');
    }
    if let Some(indent) = indent {
        newline(output, indent + INDENT);
    } else if !*first {
        output.push(' ');
    }
    *first = false;
}

fn add_root(tree: &UseTree, roots: &mut BTreeMap<String, Branch>) {
    match tree {
        UseTree::Group(group) => {
            for entry in &group.items {
                add_root(entry, roots);
            }
        }
        UseTree::Path(path) => {
            add_nested(&path.tree, roots.entry(path.ident.to_string()).or_default());
        }
        UseTree::Name(name) => {
            roots
                .entry(name.ident.to_string())
                .or_default()
                .bindings
                .insert(None);
        }
        UseTree::Rename(rename) => {
            roots
                .entry(rename.ident.to_string())
                .or_default()
                .bindings
                .insert(Some(rename.rename.to_string()));
        }
        UseTree::Glob(_) => {
            roots.entry("*".into()).or_default().bindings.insert(None);
        }
    }
}

fn add_nested(tree: &UseTree, parent: &mut Branch) {
    match tree {
        UseTree::Group(group) => {
            for entry in &group.items {
                add_nested(entry, parent);
            }
        }
        UseTree::Name(name) if name.ident == "self" => {
            parent.bindings.insert(None);
        }
        UseTree::Rename(rename) if rename.ident == "self" => {
            parent.bindings.insert(Some(rename.rename.to_string()));
        }
        _ => add_root(tree, &mut parent.children),
    }
}

fn has_empty_group(tree: &UseTree) -> bool {
    match tree {
        UseTree::Path(path) => has_empty_group(&path.tree),
        UseTree::Group(group) => group.items.is_empty() || group.items.iter().any(has_empty_group),
        _ => false,
    }
}

fn push_alias(name: &mut String, alias: Option<&str>) {
    if let Some(alias) = alias {
        name.push_str(" as ");
        name.push_str(alias);
    }
}
