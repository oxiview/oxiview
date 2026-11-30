//! Renders the parsed .oxi grammar with comments and embedded Rust from the source.

mod imports;
mod layout;
mod module;
mod tree;

use crate::{
    Problem, Source,
    source::{Document, Text},
};
use layout::INDENT;

/// Formats .oxi source in memory using the selected compiler grammar.
///
/// Successful output uses canonical item and markup layout and can be formatted again
/// without changing it.
///
/// # Errors
///
/// Returns a syntax diagnostic if `source` fails to parse. Its range is a sliceable
/// UTF-8 byte range in the original `source`.
pub fn format_oxi(source: &str, kind: Source) -> Result<String, Problem> {
    let text = Text::new(source);
    let document = text.parse(kind)?;
    let formatter = Formatter { text: &text };
    let start = source.len() - source.strip_prefix('\u{feff}').unwrap_or(source).len();
    let mut output = match document {
        Document::Module(module) => formatter.module(module, start),
        Document::Fragment(view) => formatter.view(&view, &[], start..source.len(), 0),
    };
    if !source.is_empty() {
        output.push('\n');
    }
    Ok(output)
}

struct Formatter<'a> {
    text: &'a Text<'a>,
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;
