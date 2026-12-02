//! Resolves explicitly associated theme catalogs at each Rust inclusion site.

use super::Workspace;
use oxiview_syntax::{Problem, release_span_cache, unknown_theme_roles};
use std::{
    borrow::Cow,
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

impl Workspace {
    pub(crate) fn theme_problems(&self, view: &Path) -> Vec<Problem> {
        let Some(doc) = self.files.get(view).map(|entry| &entry.doc) else {
            return Vec::new();
        };
        let Some(kind) = doc.grammar else {
            return Vec::new();
        };
        let catalogs: BTreeSet<_> = self
            .sites
            .get(view)
            .into_iter()
            .flatten()
            .filter_map(|site| site.theme.as_deref())
            .collect();
        let mut problems = Vec::new();
        for path in catalogs {
            if let Some(roles) = self.theme_roles(path) {
                let label = path
                    .strip_prefix(self.package(view))
                    .unwrap_or(path)
                    .display();
                for mut problem in unknown_theme_roles(&doc.text, kind, &roles) {
                    problem.message = format!("{} ({label})", problem.message);
                    problems.push(problem);
                }
                release_span_cache();
            }
        }
        problems
    }

    fn theme_roles(&self, path: &Path) -> Option<BTreeSet<String>> {
        let text = match self.files.get(path) {
            Some(entry) => Cow::Borrowed(entry.doc.text.as_str()),
            None => Cow::Owned(fs::read_to_string(path).ok()?),
        };
        let table = text.parse::<toml::Table>().ok()?;
        match table.get("rules") {
            Some(rules) => Some(rules.as_table()?.keys().cloned().collect()),
            None => Some(BTreeSet::new()),
        }
    }

    /// An edit to a host or its catalog can change diagnostics in another open buffer.
    pub(crate) fn themed_views(&self, changed: Option<&Path>) -> BTreeSet<PathBuf> {
        self.sites
            .iter()
            .filter(|(path, sites)| {
                self.files
                    .get(*path)
                    .is_some_and(|entry| entry.version.is_some())
                    && sites.iter().any(|site| {
                        site.theme.as_deref().is_some_and(|theme| {
                            changed.is_none_or(|path| path == theme || path == site.host)
                        })
                    })
            })
            .map(|(path, _)| path.clone())
            .collect()
    }
}
