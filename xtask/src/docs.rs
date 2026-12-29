//! Check convention entry points, Markdown relative links, translation parity, and agent governance.

use std::{fs, io, path::Path};

use crate::{check::Check, report::Status};

mod agent_governance;
mod translation;
mod website;

pub(crate) struct DocsCheck;

impl Check for DocsCheck {
    fn name(&self) -> &str {
        "docs"
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let mut failures = Vec::new();
        for (link, target) in [
            ("CLAUDE.md", "AGENTS.md"),
            ("GEMINI.md", "AGENTS.md"),
            (".claude/skills", ".agents/skills"),
        ] {
            if !valid_symlink(root, link, target) {
                failures.push(format!(
                    "{link}: must be a relative symlink resolving to {target}"
                ));
            }
        }
        if let Err(error) = check_file(root, &root.join("AGENTS.md"), &mut failures)
            .and_then(|()| {
                check_directory(root, &root.join("docs"), MarkdownScope::Docs, &mut failures)
            })
            .and_then(|()| check_skills(root, &mut failures))
            .and_then(|()| check_workspace_markdown(root, &mut failures))
            .and_then(|()| website::check(root, &mut failures))
            .and_then(|()| agent_governance::check(root, &mut failures))
        {
            failures.push(format!("Cannot read documentation: {error}"));
            return (Status::Error, failures.join("\n"));
        }
        if root.join("docs/performance").is_dir()
            && let Err(error) = crate::perf_report::check(root)
        {
            failures.push(error);
        }
        if failures.is_empty() {
            (
                Status::Pass,
                "Documentation relative links, website release notes, translation parity, skill frontmatter, review rule citations, hook wiring, and convention symlinks passed.\n".into(),
            )
        } else {
            (Status::Fail, failures.join("\n"))
        }
    }
}

fn valid_symlink(root: &Path, link: &str, target: &str) -> bool {
    let link = root.join(link);
    fs::symlink_metadata(&link).is_ok_and(|metadata| metadata.file_type().is_symlink())
        && fs::read_link(&link).is_ok_and(|target| target.is_relative())
        && fs::canonicalize(link)
            .ok()
            .zip(fs::canonicalize(root.join(target)).ok())
            .is_some_and(|(actual, expected)| actual == expected)
}

fn check_skills(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let directory = root.join(".agents/skills");
    if !directory.is_dir() {
        failures.push(".agents/skills: canonical skills directory is missing".into());
        return Ok(());
    }
    for entry in sorted_entries(&directory)? {
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let skill_dir = entry.path();
        let file = skill_dir.join("SKILL.md");
        if !file.is_file() {
            failures.push(format!("{}: missing SKILL.md", skill_dir.display()));
            continue;
        }
        let source = fs::read_to_string(&file)?;
        if let Err(error) = skill_frontmatter(&source, &entry.file_name().to_string_lossy()) {
            failures.push(format!(
                "{}: {error}",
                file.strip_prefix(root).unwrap_or(&file).display()
            ));
        }
        check_skill_markdown(root, &skill_dir, failures)?;
    }
    Ok(())
}

fn check_skill_markdown(
    root: &Path,
    directory: &Path,
    failures: &mut Vec<String>,
) -> io::Result<()> {
    for entry in sorted_entries(directory)? {
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            check_skill_markdown(root, &path, failures)?;
        } else if path.extension().is_some_and(|extension| extension == "md") {
            check_file(root, &path, failures)?;
        }
    }
    Ok(())
}

/// Repository skills use YAML's single-line unquoted subset, avoiding a full YAML parser.
/// Reject nesting, quotes, block strings, and aliases explicitly instead of guessing field semantics.
fn skill_frontmatter(source: &str, directory: &str) -> Result<(), String> {
    let mut lines = source.lines();
    if lines.next() != Some("---") {
        return Err("frontmatter must start with ---".into());
    }
    let mut name = None;
    let mut description = None;
    let mut disable_model_invocation = None;
    let mut closed = false;
    for line in lines {
        if line == "---" {
            closed = true;
            break;
        }
        let Some((key, value)) = line.split_once(": ") else {
            return Err(
                "frontmatter supports only single-line key: value pairs for name, description, and optional disable-model-invocation".into(),
            );
        };
        let value = value.trim();
        if key == "disable-model-invocation" {
            if !matches!(value, "true" | "false") {
                return Err(
                    "frontmatter disable-model-invocation must be unquoted true or false".into(),
                );
            }
            if disable_model_invocation.replace(value == "true").is_some() {
                return Err("Duplicate frontmatter field: disable-model-invocation".into());
            }
            continue;
        }
        let slot = match key {
            "name" => &mut name,
            "description" => &mut description,
            _ => {
                return Err(format!(
                    "frontmatter allows only name, description, and optional disable-model-invocation; found {key}"
                ));
            }
        };
        if value.is_empty()
            || value.starts_with([
                '\'', '"', '|', '>', '&', '*', '!', '{', '[', '#', '@', '`', '%', ',', ']', '}',
            ])
            || value.contains(": ")
            || value.contains(" #")
            || matches!(
                value,
                "null"
                    | "Null"
                    | "NULL"
                    | "~"
                    | "true"
                    | "false"
                    | "True"
                    | "False"
                    | "TRUE"
                    | "FALSE"
            )
            || value.parse::<f64>().is_ok()
        {
            return Err(format!(
                "frontmatter {key} must be a nonempty single-line unquoted string"
            ));
        }
        if slot.replace(value).is_some() {
            return Err(format!("Duplicate frontmatter field: {key}"));
        }
    }
    if !closed || name != Some(directory) || description.is_none() {
        return Err("frontmatter must be closed, contain name and description, and have a name matching the directory".into());
    }
    Ok(())
}

fn sorted_entries(directory: &Path) -> io::Result<Vec<fs::DirEntry>> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    Ok(entries)
}

fn check_workspace_markdown(root: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    for entry in sorted_entries(root)? {
        let path = entry.path();
        let kind = entry.file_type()?;
        let name = entry.file_name();
        if kind.is_file() && path.extension().is_some_and(|extension| extension == "md") {
            if name != "AGENTS.md" {
                check_file(root, &path, failures)?;
            }
            translation::check(root, &path, failures)?;
        } else if kind.is_dir()
            && ["crates", "examples", "editors", "fuzz", "website"]
                .iter()
                .any(|directory| name == *directory)
        {
            check_directory(root, &path, MarkdownScope::Workspace, failures)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MarkdownScope {
    Docs,
    Workspace,
}

fn check_directory(
    root: &Path,
    directory: &Path,
    scope: MarkdownScope,
    failures: &mut Vec<String>,
) -> io::Result<()> {
    for entry in sorted_entries(directory)? {
        let path = entry.path();
        let kind = entry.file_type()?;
        let name = entry.file_name();
        if kind.is_dir() {
            if directory == root.join("website")
                && (name == "dist"
                    || name == "node_modules"
                    || name.as_encoded_bytes().starts_with(b".stage-"))
            {
                continue;
            }
            if scope == MarkdownScope::Docs || (name != "target" && name != "vendor") {
                check_directory(root, &path, scope, failures)?;
            }
        } else if path.extension().is_some_and(|extension| extension == "md") {
            // Keep checking Markdown file symlinks in docs/ as well.
            if scope == MarkdownScope::Docs
                || (kind.is_file() && name.as_encoded_bytes().starts_with(b"README"))
            {
                check_file(root, &path, failures)?;
            }
            if kind.is_file() {
                translation::check(root, &path, failures)?;
            }
        }
    }
    Ok(())
}

#[expect(
    clippy::expect_used,
    reason = "the documentation walker supplies repository-relative file paths"
)]
fn check_file(root: &Path, file: &Path, failures: &mut Vec<String>) -> io::Result<()> {
    let source = fs::read_to_string(file)?;
    let parent = file.parent().expect("document has a parent directory");
    let display = file.strip_prefix(root).unwrap_or(file).display();
    let mut fence = None;
    for (line_number, line) in source.lines().enumerate() {
        if let Some((marker, count, _)) = fence_marker(line) {
            match fence {
                None => fence = Some((marker, count)),
                Some((opening, length)) if marker == opening && count >= length => fence = None,
                _ => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        for destination in inline_links(line) {
            let destination = destination.trim();
            if let Some(path) = relative_link_path(destination)
                && !parent.join(path).exists()
            {
                failures.push(format!(
                    "{display}:{}: broken link {destination}",
                    line_number + 1
                ));
            }
        }
    }
    Ok(())
}

fn fence_marker(line: &str) -> Option<(u8, usize, &str)> {
    let trimmed = line.trim_start();
    let marker = *trimmed.as_bytes().first()?;
    if !matches!(marker, b'`' | b'~') {
        return None;
    }
    let count = trimmed.bytes().take_while(|&byte| byte == marker).count();
    (count >= 3).then(|| (marker, count, &trimmed[count..]))
}

fn relative_link_path(destination: &str) -> Option<&str> {
    if destination.starts_with(['#', '/']) || destination.contains(':') {
        return None;
    }
    let path = link_path(destination);
    (!path.is_empty()).then_some(path)
}

fn link_path(destination: &str) -> &str {
    destination.split(['#', '?']).next().unwrap_or("")
}

/// Parse single-line inline links, skipping code spans and supporting balanced parentheses, angle brackets, and optional titles.
/// Do not parse reference links or HTML; validate target existence, not anchors.
fn inline_links(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut links = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == b'`' {
            let start = index;
            while index < bytes.len() && bytes[index] == b'`' {
                index += 1;
            }
            let delimiter = &line[start..index];
            if let Some(end) = line[index..].find(delimiter) {
                index += end + delimiter.len();
            }
            continue;
        }
        if bytes[index] != b'[' {
            index += 1;
            continue;
        }
        let Some(label_end) = line[index + 1..].find("](") else {
            index += 1;
            continue;
        };
        index += label_end + 3;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let angled = bytes.get(index) == Some(&b'<');
        if angled {
            index += 1;
        }
        let start = index;
        let mut depth = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            if angled {
                if byte == b'>' {
                    break;
                }
            } else {
                if (byte == b')' && depth == 0) || byte.is_ascii_whitespace() {
                    break;
                }
                if byte == b'(' {
                    depth += 1;
                } else if byte == b')' {
                    depth -= 1;
                }
            }
            index += 1;
        }
        if index < bytes.len() {
            links.push(&line[start..index]);
        }
    }
    links
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

    pub(crate) struct Fixture(pub(crate) PathBuf);

    impl Fixture {
        pub(crate) fn new() -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../target/xtask")
                .join(format!(
                    "docs-fixture-{}-{}",
                    std::process::id(),
                    NEXT_ID.fetch_add(1, Ordering::Relaxed)
                ));
            fs::create_dir_all(root.join("docs/nested")).expect("create fixture");
            fs::write(
                root.join("AGENTS.md"),
                "[Conventions](docs/nested/rules.md)\n",
            )
            .expect("write entry point");
            fs::write(
                root.join("docs/nested/rules.md"),
                "[Entry](../../AGENTS.md#rules)\n",
            )
            .expect("write documentation");
            fs::create_dir_all(root.join(".agents/skills/verify")).expect("create skill");
            fs::create_dir(root.join(".claude")).expect("create tool directory");
            fs::write(
                root.join(".agents/skills/verify/SKILL.md"),
                "---\nname: verify\ndescription: Use for verification.\n---\nBody\n",
            )
            .expect("write skill");
            let fixture = Self(root);
            fixture.skill_link("../.agents/skills");
            fixture
        }

        fn skill_link(&self, target: &str) {
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, self.0.join(".claude/skills"))
                .expect("create skill symlink");
            #[cfg(windows)]
            std::os::windows::fs::symlink_dir(target, self.0.join(".claude/skills"))
                .expect("creating skill symlinks requires developer mode");
        }

        fn link(&self, target: &str) {
            for name in ["CLAUDE.md", "GEMINI.md"] {
                #[cfg(unix)]
                std::os::unix::fs::symlink(target, self.0.join(name)).expect("create symlink");
                #[cfg(windows)]
                std::os::windows::fs::symlink_file(target, self.0.join(name)).expect(
                    "creating symlinks requires Windows developer mode or appropriate permissions",
                );
            }
        }

        fn write_markdown(&self, path: &str, source: &str) {
            let file = self.0.join(path);
            fs::create_dir_all(file.parent().expect("document parent")).expect("create directory");
            fs::write(file, source).expect("write Markdown fixture");
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn valid_links_and_symlink_pass() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        fs::write(fixture.0.join("docs/example.md"), "[Remote](https://example.invalid/no) [Anchor](#nonexistent)\n`[Code](missing.md)`\n```md\n[Code block](missing.md)\n```\n[title](../AGENTS.md \"Entry\")\n").expect("write link example");
        assert_eq!(DocsCheck.run(&fixture.0).0, Status::Pass);
    }

    #[test]
    fn broken_link_reports_file_line_and_destination() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        fs::write(
            fixture.0.join("docs/nested/rules.md"),
            "title\n[Broken](missing.md#title)\n",
        )
        .expect("write broken link");
        let (status, log) = DocsCheck.run(&fixture.0);
        assert_eq!(status, Status::Fail);
        assert!(log.contains("docs/nested/rules.md:2"));
        assert!(log.contains("missing.md#title"));
    }

    #[test]
    fn missing_regular_wrong_and_dangling_symlinks_fail() {
        let fixture = Fixture::new();
        assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
        fixture.link("AGENTS.md");
        assert_eq!(DocsCheck.run(&fixture.0).0, Status::Pass);
        for name in ["CLAUDE.md", "GEMINI.md"] {
            fs::remove_file(fixture.0.join(name)).expect("remove symlink");
            assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
            fs::write(fixture.0.join(name), "regular file").expect("write regular file");
            assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
            fs::remove_file(fixture.0.join(name)).expect("remove regular file");
            for target in ["docs/nested/rules.md", "missing.md"] {
                #[cfg(unix)]
                std::os::unix::fs::symlink(target, fixture.0.join(name)).expect("create symlink");
                #[cfg(windows)]
                std::os::windows::fs::symlink_file(target, fixture.0.join(name))
                    .expect("create symlink");
                assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
                fs::remove_file(fixture.0.join(name)).expect("remove incorrect symlink");
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink("AGENTS.md", fixture.0.join(name)).expect("restore symlink");
            #[cfg(windows)]
            std::os::windows::fs::symlink_file("AGENTS.md", fixture.0.join(name))
                .expect("restore symlink");
        }
    }

    #[test]
    fn skill_frontmatter_rejects_invalid_fields_and_names() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        let file = fixture.0.join(".agents/skills/verify/SKILL.md");
        for valid in ["true", "false"] {
            fs::write(
                &file,
                format!("---\nname: verify\ndescription: Verification\ndisable-model-invocation: {valid}\n---\n"),
            )
            .expect("write valid optional boolean");
            assert_eq!(DocsCheck.run(&fixture.0).0, Status::Pass);
        }
        for source in [
            "name: verify\ndescription: Verification",
            "---\nname: verify\ndescription: Verification\n",
            "---\nname: other\ndescription: Verification\n---",
            "---\nname: verify\n---",
            "---\nname: verify\ndescription: \n---",
            "---\nname: verify\nname: verify\ndescription: Verification\n---",
            "---\nname: verify\ndescription: Verification\nextra: true\n---",
            "---\nname: verify\ndescription: Verification\nmetadata:\n  extra: true\n---",
            "---\nname: verify\ndescription: true\n---",
            "---\nname: verify\ndescription: Verification\ndisable-model-invocation: yes\n---",
            "---\nname: verify\ndescription: Verification\ndisable-model-invocation: \"true\"\n---",
            "---\nname: verify\ndescription: Verification\ndisable-model-invocation: true\ndisable-model-invocation: false\n---",
        ] {
            fs::write(&file, source).expect("write invalid skill");
            let (status, log) = DocsCheck.run(&fixture.0);
            assert_eq!(status, Status::Fail, "{source}");
            assert!(log.contains(".agents/skills/verify/SKILL.md"));
        }
    }

    #[test]
    fn skill_links_and_missing_source_are_checked() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        let file = fixture.0.join(".agents/skills/verify/SKILL.md");
        fixture.write_markdown(
            ".agents/skills/verify/references/guide.md",
            "# Reference\n[Broken](missing-ref.md)\n",
        );
        let (status, log) = DocsCheck.run(&fixture.0);
        assert_eq!(status, Status::Fail);
        assert!(log.contains(".agents/skills/verify/references/guide.md:2"));
        fs::remove_dir_all(fixture.0.join(".agents/skills/verify/references"))
            .expect("remove nested skill docs");
        fs::write(
            &file,
            "---\nname: verify\ndescription: Verification\n---\n[Error](missing.md)",
        )
        .expect("write broken link");
        assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
        fs::remove_file(file).expect("remove skill");
        assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
    }

    #[test]
    fn skill_symlink_rejects_missing_regular_wrong_dangling_and_absolute() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        let link = fixture.0.join(".claude/skills");
        // Remove directory symlinks with remove_dir on Windows.
        let remove_link = || {
            #[cfg(unix)]
            fs::remove_file(&link).expect("remove directory symlink");
            #[cfg(windows)]
            fs::remove_dir(&link).expect("remove directory symlink");
        };
        remove_link();
        assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
        fs::create_dir(&link).expect("create regular directory");
        assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
        fs::remove_dir(&link).expect("remove regular directory");
        for target in [
            "../docs",
            "../missing",
            fixture.0.join(".agents/skills").to_str().expect("path"),
        ] {
            fixture.skill_link(target);
            assert_eq!(DocsCheck.run(&fixture.0).0, Status::Fail);
            remove_link();
        }
    }

    #[test]
    fn parses_parentheses_and_angled_destinations() {
        assert_eq!(
            inline_links("[A](a(b).md) [B](<some file.md> \"title\")"),
            vec!["a(b).md", "some file.md"]
        );
    }

    const ENGLISH_README: &str = r"# Workspace

[中文](README_ZH.md?view=1#top)

<!-- oxiview-perf:start -->
## Performance
| Metric | Result |
| --- | --- |
| [Layout](AGENTS.md) | 1 ms |
```text
benchmark output
```
<!-- oxiview-perf:end -->

## Build
```sh example
# Example command
echo '[Example](ignored.md)'
```

###
[Rules](docs/nested/rules.md#layout) [Rules again](docs/nested/rules.md)
[Website](https://example.invalid/) [English](README.md)
";

    const TRANSLATED_README: &str = r"# 工作区

[English](README.md#top?view=1)

  <!-- oxiview-perf:start -->
| 指标 | 结果 |
| --- | --- |
| 布局 | 2 毫秒 |
  <!-- oxiview-perf:end -->

## 构建
~~~~sh title=示例
### Ignored heading
~~~
[Ignored link](ignored.md)
~~~~

###
####### Ignored heading
##Ignored
[规则](./docs/nested/rules.md?view=1#build)
[本页](#构建) [绝对路径](/out-of-scope) [中文版](./README_ZH.md)
";

    fn translated_readme(english: &str, translation: &str) -> (Status, String) {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        fixture.write_markdown("README.md", english);
        fixture.write_markdown("README_ZH.md", translation);
        DocsCheck.run(&fixture.0)
    }

    #[test]
    fn localized_readme_passes_with_different_generated_content() {
        let (status, log) = translated_readme(ENGLISH_README, TRANSLATED_README);
        assert_eq!(status, Status::Pass, "{log}");
    }

    #[test]
    fn both_readmes_require_top_language_navigation() {
        let english_without_switch = ENGLISH_README.replace("[中文](README_ZH.md?view=1#top)", "");
        let (status, log) = translated_readme(&english_without_switch, TRANSLATED_README);
        assert_eq!(status, Status::Fail);
        assert_eq!(
            log,
            "README_ZH.md: README.md is missing a top language navigation link to README_ZH.md"
        );

        let translation_without_switch =
            TRANSLATED_README.replace("[English](README.md#top?view=1)", "");
        let (status, log) = translated_readme(ENGLISH_README, &translation_without_switch);
        assert_eq!(status, Status::Fail);
        assert_eq!(
            log,
            "README_ZH.md: missing top language navigation link to README.md"
        );
    }

    #[test]
    fn top_navigation_counts_nonempty_lines_outside_code_and_generated_content() {
        let english = "# Workspace\n[中文](README_ZH.md)\n```text\n```\n";
        let translation = "# 工作区\n```text\n[English](README.md)\n\
            ```text inside the block\n[English](README.md)\n```\n\
            <!-- oxiview-perf:start -->\n[English](README.md)\n<!-- oxiview-perf:end -->\n";
        for (filler_lines, expected_status) in [(8, Status::Pass), (9, Status::Fail)] {
            let translation = format!(
                "{translation}{}[English](README.md)\n",
                "一行说明\n\n".repeat(filler_lines)
            );
            let (status, log) = translated_readme(english, &translation);
            assert_eq!(status, expected_status, "{log}");
            if status == Status::Fail {
                assert_eq!(
                    log,
                    "README_ZH.md: missing top language navigation link to README.md"
                );
            }
        }
    }

    #[test]
    fn heading_drift_reports_counts_levels_and_first_mismatch() {
        for (translation, expected_levels, first_mismatch) in [
            (
                TRANSLATED_README.replace("## 构建", "### 构建"),
                "actual 3 with levels [1, 3, 3]",
                "first mismatch at heading 2 (English line 15 \"## Build\", translation line 11 \"### 构建\")",
            ),
            (
                TRANSLATED_README.replace("\n###\n", "\n"),
                "actual 2 with levels [1, 2]",
                "first mismatch at heading 3",
            ),
        ] {
            let (status, log) = translated_readme(ENGLISH_README, &translation);
            assert_eq!(status, Status::Fail);
            assert!(
                log.starts_with("README_ZH.md: heading levels differ"),
                "{log}"
            );
            assert!(
                log.contains("expected 3 headings with levels [1, 2, 3]"),
                "{log}"
            );
            assert!(log.contains(expected_levels), "{log}");
            assert!(log.contains(first_mismatch), "{log}");
        }
    }

    #[test]
    fn fenced_code_drift_reports_info_strings_and_count() {
        for (translation, expected_actual) in [
            (
                TRANSLATED_README.replace("~~~~sh", "~~~~rust"),
                "[\"rust\"]",
            ),
            (format!("{TRANSLATED_README}\n```\n```\n"), "[\"sh\", \"\"]"),
        ] {
            let (status, log) = translated_readme(ENGLISH_README, &translation);
            assert_eq!(status, Status::Fail);
            assert_eq!(
                log,
                format!(
                    "README_ZH.md: fenced code blocks differ (expected [\"sh\"], actual {expected_actual})"
                )
            );
        }
    }

    #[test]
    fn relative_link_drift_reports_missing_and_extra_targets() {
        let rules = "[规则](./docs/nested/rules.md?view=1#build)";
        for (links, expected) in [
            (
                "",
                "README_ZH.md: missing relative links [\"docs/nested/rules.md\"]",
            ),
            (
                "[入口](AGENTS.md)",
                "README_ZH.md: missing relative links [\"docs/nested/rules.md\"]\n\
                 README_ZH.md: unexpected extra relative links [\"AGENTS.md\"]",
            ),
            (
                "[规则](docs/nested/rules.md) [入口](AGENTS.md)",
                "README_ZH.md: unexpected extra relative links [\"AGENTS.md\"]",
            ),
        ] {
            let (status, log) =
                translated_readme(ENGLISH_README, &TRANSLATED_README.replace(rules, links));
            assert_eq!(status, Status::Fail);
            assert_eq!(log, expected);
        }
    }

    #[test]
    fn orphan_translations_require_canonical_siblings_in_every_scope() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        let orphans = [
            ("README_ZH.md", "README.md"),
            ("docs/nested/setup_guide_ABCDE.md", "setup_guide.md"),
            ("crates/demo/notes_DE.md", "notes.md"),
            ("examples/demo/notes_FR.md", "notes.md"),
            ("editors/demo/notes_IT.md", "notes.md"),
            ("fuzz/notes_JA.md", "notes.md"),
        ];
        for (path, _) in orphans {
            fixture.write_markdown(path, "# Translation");
        }
        for path in [
            "_ZH.md",
            "guide_A.md",
            "guide_zh.md",
            "guide_ÄB.md",
            "guide_ABCDEF.md",
        ] {
            fixture.write_markdown(path, "# Untagged document");
        }
        let (status, log) = DocsCheck.run(&fixture.0);
        assert_eq!(status, Status::Fail);
        assert_eq!(log.lines().count(), orphans.len(), "{log}");
        for (path, canonical) in orphans {
            assert!(
                log.lines()
                    .any(|line| line
                        == format!("{path}: missing canonical English source {canonical}")),
                "{log}"
            );
        }
    }

    #[test]
    fn translation_parity_checks_non_readme_pairs_and_extra_languages() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        fixture.write_markdown(
            "editors/demo/user_guide.md",
            "# Guide\n[中文](user_guide_ZH.md) [Deutsch](user_guide_DE.md)",
        );
        fixture.write_markdown(
            "editors/demo/user_guide_DE.md",
            "# Anleitung\n[English](user_guide.md) [中文](./user_guide_ZH.md#top)",
        );
        fixture.write_markdown(
            "editors/demo/user_guide_ZH.md",
            "# 指南\n[English](user_guide.md)",
        );
        let (status, log) = DocsCheck.run(&fixture.0);
        assert_eq!(status, Status::Pass, "{log}");

        fixture.write_markdown(
            "editors/demo/user_guide_ZH.md",
            "# 指南\n[English](user_guide.md)\n## 安装",
        );
        let (status, log) = DocsCheck.run(&fixture.0);
        assert_eq!(status, Status::Fail);
        assert!(
            log.starts_with("editors/demo/user_guide_ZH.md: heading levels differ"),
            "{log}"
        );
    }

    #[test]
    fn workspace_links_are_checked_in_sorted_order_and_skip_excluded_paths() {
        let fixture = Fixture::new();
        fixture.link("AGENTS.md");
        let checked = [
            "ABOUT.md",
            "README.md",
            "crates/demo/README-extra.md",
            "editors/demo/README.md",
            "examples/demo/README.md",
            "fuzz/README.md",
            "website/README.md",
            "website/assets/fonts/README.md",
        ];
        let broken = "# Example\n[Broken](missing.md#section)";
        for path in [
            "crates/demo/notes.md",
            "examples/target/README_ZH.md",
            "examples/vendor/demo/README_ZH.md",
            "vendor/demo/README_ZH.md",
            "website/dist/README_ZH.md",
            "website/node_modules/pkg/README.md",
            "website/.stage-1234/README.md",
        ]
        .into_iter()
        .chain(checked.into_iter().rev())
        {
            fixture.write_markdown(path, broken);
        }
        #[cfg(unix)]
        {
            let symlink = std::os::unix::fs::symlink;
            symlink("vendor/demo/README_ZH.md", fixture.0.join("LINK_ZH.md")).expect("link file");
            symlink("../vendor", fixture.0.join("examples/linked-dir")).expect("link directory");
            symlink(
                "../vendor/demo/README_ZH.md",
                fixture.0.join("examples/README_ZH.md"),
            )
            .expect("link README");
        }

        let (status, log) = DocsCheck.run(&fixture.0);
        assert_eq!(status, Status::Fail);
        let expected = checked.map(|path| format!("{path}:2: broken link missing.md#section"));
        assert_eq!(log, expected.join("\n"));
    }
}
