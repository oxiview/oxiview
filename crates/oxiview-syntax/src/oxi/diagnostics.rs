//! Recovers external literal locations when rustc assigns every parsed token the macro call site.

use super::Source;
use crate::{
    source::{LexemeKind, Text},
    view::roles,
};
use proc_macro2::Span;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt::Write,
};

pub(super) fn file_error(
    source: &str,
    kind: Source,
    roles: Option<&BTreeSet<String>>,
    path: &str,
    invocation: Span,
    errors: syn::Error,
) -> syn::Error {
    let mut offsets = literal_offsets(source, kind, roles);
    let messages = errors
        .into_iter()
        .map(|error| {
            let message = error.to_string();
            if let Some(prefix) = offsets
                .get_mut(&message)
                .and_then(VecDeque::pop_front)
                .and_then(|at| source.get(..at))
            {
                let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
                let column = prefix
                    .rsplit('\n')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .count()
                    + 1;
                format!("{path}:{line}:{column}: {message}")
            } else {
                format!("{path}: {message}")
            }
        })
        .collect::<Vec<_>>();
    syn::Error::new(invocation, messages.join("\n"))
}

fn literal_offsets(
    source: &str,
    kind: Source,
    roles: Option<&BTreeSet<String>>,
) -> BTreeMap<String, VecDeque<usize>> {
    // Rust tokenization preserves custom literal suffixes and the grammar uses
    // the decoded value. Marking only this diagnostic replay disambiguates even
    // identical literals without changing emitted Rust or relying on global span modes.
    let text = Text::new(source);
    let mut marked = String::new();
    let mut previous = 0;
    for literal in text
        .lexemes(0..source.len())
        .filter(|l| l.kind == LexemeKind::Literal)
    {
        if text.slice(literal.range.clone()).starts_with(['"', 'r']) {
            marked.push_str(text.slice(previous..literal.range.end));
            let _ = write!(marked, "_oxi{}_", literal.range.start);
            previous = literal.range.end;
        }
    }
    marked.push_str(text.slice(previous..source.len()));
    let mut offsets = BTreeMap::<String, VecDeque<usize>>::new();
    if let Ok(document) = Text::new(&marked).parse(kind) {
        document.visit_views(|v| {
            roles::visit(&v.root, roles, &mut |_, literal, error| {
                if let Some(at) = literal
                    .suffix()
                    .strip_prefix("_oxi")
                    .and_then(|s| s.split_once('_'))
                    .and_then(|(digits, _)| digits.parse().ok())
                {
                    offsets.entry(error.to_string()).or_default().push_back(at);
                }
            });
        });
    }
    offsets
}
