//! Loads Rust sources once and applies the crate and module rules.

#[path = "rust_attrs.rs"]
mod attrs;
#[path = "rust_modules.rs"]
mod modules;
#[path = "rust_paths.rs"]
mod paths;
#[path = "rust_signatures.rs"]
mod signatures;
#[path = "rust_spans.rs"]
mod spans;
#[path = "rust_visitor.rs"]
mod visitor;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use syn::File;

use crate::deps::Layer;

use super::{Finding, comments, extension, read};

struct RustFile<'a> {
    path: &'a Path,
    source: String,
    ast: File,
    test_only: bool,
    excuses: HashSet<usize>,
}

pub(super) fn check_crate(
    root: &Path,
    package: &Path,
    name: &str,
    layer: Option<&Layer>,
    paths: &[PathBuf],
    findings: &mut Vec<Finding>,
) -> Result<(), String> {
    let src = package.join("src");
    let tests = package.join("tests");
    let sources: Vec<_> = paths
        .iter()
        .filter(|path| extension(path, "rs"))
        .map(|path| read(root, path).map(|source| (path, source)))
        .collect::<Result<_, _>>()?;
    let check_sleep = sources
        .iter()
        .any(|(_, source)| contains_ident(source, "sleep"));
    let facade = layer.is_some_and(|layer| layer.role == "facade");
    let mut files = Vec::new();
    for (path, source) in sources {
        let excuses = comments::check(path, &source, findings);
        if !path.starts_with(&src) && !path.starts_with(&tests) {
            continue;
        }
        if path.starts_with(&src) && path.ends_with("mod.rs") {
            findings.push(Finding::new(
                path,
                1,
                "no-mod-rs",
                "use a sibling module file instead of mod.rs",
            ));
        }
        let test_path = path_test(path, &src);
        if test_path && !check_sleep && !facade && !contains_ident(&source, "mod") {
            continue;
        }
        let ast = syn::parse_file(&source).map_err(|error| {
            format!(
                "{}:{}: cannot parse Rust source: {error}",
                path.display(),
                error.span().start().line
            )
        })?;
        let test_only = test_path
            || attrs::test_only(&ast.attrs)
            || source.starts_with("//! Explicit unit-test-only");
        files.push(RustFile {
            path,
            ast,
            source,
            test_only,
            excuses,
        });
    }

    let modules = modules::Modules::build(&src, &files);
    for (index, file) in files.iter().enumerate() {
        if modules.production_files.contains(&index) {
            check_production_file(file, findings);
        }
    }
    for module in &modules.nodes {
        if !module.test_only
            || check_sleep
            || facade
            || modules.production_files.contains(&module.file)
        {
            visitor::check_module(&files[module.file], name, layer, module, &modules, findings);
        }
    }
    Ok(())
}

fn contains_ident(source: &str, word: &str) -> bool {
    source.match_indices(word).any(|(offset, _)| {
        let ident = |ch: char| ch.is_alphanumeric() || ch == '_';
        !source[..offset].chars().next_back().is_some_and(ident)
            && !source[offset + word.len()..]
                .chars()
                .next()
                .is_some_and(ident)
    })
}

fn path_test(path: &Path, src: &Path) -> bool {
    let Ok(path) = path.strip_prefix(src) else {
        return true;
    };
    path.components().any(|part| part.as_os_str() == "tests")
        || path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == "tests.rs" || name.ends_with("_tests.rs"))
}

fn check_production_file(file: &RustFile<'_>, findings: &mut Vec<Finding>) {
    let lines = file.source.lines().count();
    if lines > 800 {
        findings.push(Finding::new(
            file.path,
            801,
            "file-length",
            format!("production source has {lines} lines (maximum 800)"),
        ));
    }
    if !file
        .ast
        .attrs
        .iter()
        .any(|attr| attrs::value(attr, "doc").is_some_and(|doc| !doc.trim().is_empty()))
    {
        findings.push(Finding::new(
            file.path,
            1,
            "module-doc",
            "add a non-empty module doc header",
        ));
    }
}
