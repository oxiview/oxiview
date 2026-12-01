//! Checks .oxi sources and example macro paths through the shared syntax linter.

use std::path::{Path, PathBuf};

use oxiview_syntax::{Source, lint_oxi};
use proc_macro2::{Span, TokenStream, TokenTree};
use syn::{
    Macro,
    visit::{self, Visit},
};

use super::{Finding, comments::comment_end, extension, read, snake_case};

pub(super) fn check_files(
    root: &Path,
    files: &[PathBuf],
    example: bool,
    findings: &mut Vec<Finding>,
) -> Result<(), String> {
    for path in files {
        if extension(path, "oxi") {
            check_oxi(path, &read(root, path)?, example, findings);
        } else if example {
            let source = read(root, path)?;
            if !source.contains("oxiview_core")
                || !source.contains("view") && !source.contains("oxi_module")
            {
                continue;
            }
            let file =
                syn::parse_file(&source).map_err(|error| format!("{}: {error}", path.display()))?;
            ExampleMacros { path, findings }.visit_file(&file);
        }
    }
    Ok(())
}

fn check_oxi(path: &Path, source: &str, example: bool, findings: &mut Vec<Finding>) {
    if !path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(snake_case)
    {
        findings.push(Finding::new(
            path,
            1,
            "oxi-file-name",
            "use a lowercase snake_case file stem",
        ));
    }
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    if example
        && !text
            .lines()
            .next()
            .and_then(|line| line.trim_start().strip_prefix("//"))
            .is_some_and(|comment| !comment.starts_with(['/', '!']) && !comment.trim().is_empty())
    {
        findings.push(Finding::new(
            path,
            1,
            "oxi-header",
            "start with a // comment describing the UI region and mount lifetime",
        ));
    }

    let head = skip_trivia(text);
    let body = match directive(head) {
        Some((internal, rest)) => {
            if example && internal {
                let offset = source.len() - head.len();
                let line = source[..offset]
                    .bytes()
                    .filter(|&byte| byte == b'\n')
                    .count()
                    + 1;
                facade(path, line, findings);
            }
            skip_trivia(rest)
        }
        None => head,
    };
    if example
        && body.contains("oxiview_core")
        && let Ok(tokens) = text.parse::<TokenStream>()
    {
        // Named views may override the file directive inside their bodies.
        for token in tokens {
            if let TokenTree::Group(group) = token
                && group.delimiter() == proc_macro2::Delimiter::Brace
                && let Some(span) = internal_directive(group.stream())
            {
                facade(path, span.start().line, findings);
            }
        }
    }
    let kind = if body.starts_with(['<', '{']) {
        Source::Fragment
    } else {
        Source::Module
    };
    for problem in lint_oxi(source, kind) {
        findings.push(Finding::at_offset(
            path,
            source,
            problem.range.start,
            "oxi-lint",
            problem.message,
        ));
    }
}

fn skip_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        let Some(end) = comment_end(text.as_bytes()) else {
            return text;
        };
        text = &text[end..];
    }
}

fn directive(head: &str) -> Option<(bool, &str)> {
    let mut rest = skip_trivia(skip_trivia(head.strip_prefix("crate")?).strip_prefix('=')?);
    let mut parts = Vec::new();
    if let Some(tail) = rest.strip_prefix("::") {
        rest = skip_trivia(tail);
    }
    loop {
        let end = rest
            .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            .unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        parts.push(&rest[..end]);
        rest = skip_trivia(&rest[end..]);
        if let Some(tail) = rest.strip_prefix(';') {
            return Some((parts.first() == Some(&"oxiview_core"), tail));
        }
        rest = skip_trivia(rest.strip_prefix("::")?);
    }
}

fn facade(path: &Path, line: usize, findings: &mut Vec<Finding>) {
    findings.push(Finding::new(
        path,
        line,
        "oxi-facade",
        "use the oxiview facade or the application's default macro path",
    ));
}

struct ExampleMacros<'a> {
    path: &'a Path,
    findings: &'a mut Vec<Finding>,
}

impl Visit<'_> for ExampleMacros<'_> {
    fn visit_macro(&mut self, mac: &Macro) {
        if mac
            .path
            .segments
            .last()
            .is_some_and(|segment| is_markup_macro(&segment.ident.to_string()))
        {
            self.check_directive(mac.tokens.clone());
        }
        self.walk_tokens(mac.tokens.clone());
        visit::visit_macro(self, mac);
    }
}

impl ExampleMacros<'_> {
    fn check_directive(&mut self, tokens: TokenStream) {
        if let Some(span) = internal_directive(tokens) {
            facade(self.path, span.start().line, self.findings);
        }
    }

    fn walk_tokens(&mut self, tokens: TokenStream) {
        let mut macro_name = false;
        let mut bang = false;
        for token in tokens {
            match token {
                TokenTree::Group(group) => {
                    let body = group.stream();
                    if bang {
                        self.check_directive(body.clone());
                    }
                    self.walk_tokens(body);
                    macro_name = false;
                    bang = false;
                }
                TokenTree::Ident(ident) => {
                    macro_name = is_markup_macro(&ident.to_string());
                    bang = false;
                }
                TokenTree::Punct(punct) => {
                    bang = macro_name && punct.as_char() == '!';
                    macro_name = false;
                }
                TokenTree::Literal(_) => {
                    macro_name = false;
                    bang = false;
                }
            }
        }
    }
}

fn is_markup_macro(name: &str) -> bool {
    matches!(name, "view" | "oxi_view" | "oxi_module")
}

fn internal_directive(tokens: TokenStream) -> Option<Span> {
    let mut tokens = tokens.into_iter();
    let TokenTree::Ident(keyword) = tokens.next()? else {
        return None;
    };
    if keyword != "crate" || !punctuation(tokens.next()?, '=') {
        return None;
    }
    let mut root = tokens.next()?;
    if punctuation(root.clone(), ':') {
        if !punctuation(tokens.next()?, ':') {
            return None;
        }
        root = tokens.next()?;
    }
    if !matches!(root, TokenTree::Ident(ident) if ident == "oxiview_core") {
        return None;
    }
    loop {
        match tokens.next()? {
            TokenTree::Punct(punct) if punct.as_char() == ';' => return Some(keyword.span()),
            TokenTree::Punct(punct)
                if punct.as_char() == ':'
                    && punctuation(tokens.next()?, ':')
                    && matches!(tokens.next()?, TokenTree::Ident(_)) => {}
            _ => return None,
        }
    }
}

fn punctuation(token: TokenTree, expected: char) -> bool {
    matches!(token, TokenTree::Punct(punct) if punct.as_char() == expected)
}
