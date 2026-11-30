use std::{collections::BTreeSet, fs, io, path::Path};

use super::{fence_marker, inline_links, link_path, relative_link_path};

pub(super) fn check(root: &Path, file: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let Some(filename) = file.file_name().and_then(|name| name.to_str()) else {
        return Ok(());
    };
    let Some(stem) = filename.strip_suffix(".md").and_then(translated_stem) else {
        return Ok(());
    };

    let display = file.strip_prefix(root).unwrap_or(file).display();
    let canonical_filename = format!("{stem}.md");
    let canonical = file.with_file_name(&canonical_filename);
    if !canonical.is_file() {
        failures.push(format!(
            "{display}: missing canonical English source {canonical_filename}"
        ));
        return Ok(());
    }

    let english = fs::read_to_string(canonical)?;
    let translation = fs::read_to_string(file)?;
    let expected = Markdown::inspect(&english, stem, filename);
    let actual = Markdown::inspect(&translation, stem, &canonical_filename);

    if !expected.has_navigation {
        failures.push(format!(
            "{display}: {canonical_filename} is missing a top language navigation link to {filename}"
        ));
    }
    if !actual.has_navigation {
        failures.push(format!(
            "{display}: missing top language navigation link to {canonical_filename}"
        ));
    }

    let expected_levels: Vec<_> = expected
        .headings
        .iter()
        .map(|heading| heading.level)
        .collect();
    let actual_levels: Vec<_> = actual
        .headings
        .iter()
        .map(|heading| heading.level)
        .collect();
    if expected_levels != actual_levels {
        let position = expected_levels
            .iter()
            .zip(&actual_levels)
            .position(|(expected, actual)| expected != actual)
            .unwrap_or(expected_levels.len().min(actual_levels.len()));
        failures.push(format!(
            "{display}: heading levels differ (expected {} headings with levels {expected_levels:?}, actual {} with levels {actual_levels:?}), first mismatch at heading {} (English {}, translation {})",
            expected_levels.len(),
            actual_levels.len(),
            position + 1,
            heading_location(expected.headings.get(position)),
            heading_location(actual.headings.get(position)),
        ));
    }

    if expected.fences != actual.fences {
        failures.push(format!(
            "{display}: fenced code blocks differ (expected {:?}, actual {:?})",
            expected.fences, actual.fences
        ));
    }

    let missing: Vec<_> = expected.links.difference(&actual.links).collect();
    let extra: Vec<_> = actual.links.difference(&expected.links).collect();
    if !missing.is_empty() {
        failures.push(format!("{display}: missing relative links {missing:?}"));
    }
    if !extra.is_empty() {
        failures.push(format!(
            "{display}: unexpected extra relative links {extra:?}"
        ));
    }
    Ok(())
}

fn translated_stem(stem: &str) -> Option<&str> {
    let (canonical, language) = stem.rsplit_once('_')?;
    (!canonical.is_empty()
        && (2..=5).contains(&language.len())
        && language.bytes().all(|byte| byte.is_ascii_uppercase()))
    .then_some(canonical)
}

struct Heading<'a> {
    level: usize,
    line: usize,
    text: &'a str,
}

fn heading_location(heading: Option<&Heading<'_>>) -> String {
    match heading {
        Some(heading) => format!("line {} {:?}", heading.line, heading.text),
        None => "has no heading at this position".into(),
    }
}

#[derive(Default)]
struct Markdown<'a> {
    has_navigation: bool,
    headings: Vec<Heading<'a>>,
    fences: Vec<&'a str>,
    links: BTreeSet<&'a str>,
}

impl<'a> Markdown<'a> {
    fn inspect(source: &'a str, canonical_stem: &str, navigation_target: &str) -> Self {
        let mut markdown = Self::default();
        let mut in_perf = false;
        let mut fence = None;
        let mut nonempty_lines = 0;
        for (index, line) in source.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed == "<!-- oxiview-perf:start -->" {
                in_perf = true;
            }
            if in_perf {
                if trimmed == "<!-- oxiview-perf:end -->" {
                    in_perf = false;
                }
                continue;
            }

            if let Some((marker, count, info)) = fence_marker(trimmed) {
                match fence {
                    None => {
                        fence = Some((marker, count));
                        markdown
                            .fences
                            .push(info.split_whitespace().next().unwrap_or(""));
                    }
                    Some((opening, length))
                        if marker == opening && count >= length && info.is_empty() =>
                    {
                        fence = None;
                    }
                    _ => {}
                }
                continue;
            }
            if fence.is_some() || trimmed.is_empty() {
                continue;
            }
            nonempty_lines += 1;

            let level = trimmed.bytes().take_while(|&byte| byte == b'#').count();
            if (1..=6).contains(&level)
                && trimmed
                    .as_bytes()
                    .get(level)
                    .is_none_or(u8::is_ascii_whitespace)
            {
                markdown.headings.push(Heading {
                    level,
                    line: index + 1,
                    text: trimmed,
                });
            }

            for destination in inline_links(line) {
                let destination = destination.trim();
                if nonempty_lines <= 10 && link_path(destination) == navigation_target {
                    markdown.has_navigation = true;
                }
                let Some(path) = relative_link_path(destination) else {
                    continue;
                };
                let path = path.trim_start_matches("./");
                let is_language_link = path.strip_suffix(".md").is_some_and(|stem| {
                    !stem.contains('/')
                        && (stem == canonical_stem || translated_stem(stem) == Some(canonical_stem))
                });
                if !path.is_empty() && !is_language_link {
                    markdown.links.insert(path);
                }
            }
        }
        markdown
    }
}
