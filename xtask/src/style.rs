//! Read-only workspace style checks with source-positioned diagnostics.

mod comments;
mod oxi;
mod rust;

#[cfg(test)]
mod tests;

use std::{
    collections::BTreeSet,
    fmt::{self, Write as _},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use crate::{
    check::Check,
    deps::{Layer, read_rules},
    report::Status,
};

pub(crate) struct StyleCheck {
    pub packages: Vec<String>,
}

impl Check for StyleCheck {
    fn name(&self) -> &str {
        "style"
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let result = self.scan(root);
        oxiview_syntax::release_span_cache();
        match result {
            Ok(mut findings) => {
                findings.sort_unstable_by(|left, right| left.sort_key().cmp(&right.sort_key()));
                let mut log = String::new();
                for finding in &findings {
                    let _ = writeln!(log, "{finding}");
                }
                if findings.is_empty() {
                    (Status::Pass, "Style checks passed.\n".into())
                } else {
                    (Status::Fail, log)
                }
            }
            Err(error) => (Status::Error, format!("{error}\n")),
        }
    }
}

impl StyleCheck {
    fn scan(&self, root: &Path) -> Result<Vec<Finding>, String> {
        let rules = read_rules(root)?;
        let crates = package_dirs(root, "crates")?;
        let examples = package_dirs(root, "examples")?;
        let tools = if root.join("tools").is_dir() {
            package_dirs(root, "tools")?
        } else {
            BTreeSet::new()
        };
        let site = root.join("website/runtime/Cargo.toml").is_file();
        for name in &self.packages {
            if site && name == "oxiview-site" {
                continue;
            }
            if !crates.contains(name) && !examples.contains(name) && !tools.contains(name) {
                return Err(format!(
                    "Unknown style package {name:?}; expected a package under crates/, tools/, examples/ or website/"
                ));
            }
        }

        let mut jobs = Vec::new();
        for (parent, names) in [
            ("crates", &crates),
            ("examples", &examples),
            ("tools", &tools),
        ] {
            for name in names {
                if self.packages.is_empty() || self.packages.contains(name) {
                    jobs.push(Package {
                        dir: Path::new(parent).join(name),
                        name,
                        layer: rules.crates.get(name),
                        example: parent == "examples",
                    });
                }
            }
        }
        if site
            && (self.packages.is_empty() || self.packages.iter().any(|name| name == "oxiview-site"))
        {
            jobs.push(Package {
                dir: PathBuf::from("website/runtime"),
                name: "oxiview-site",
                layer: rules.crates.get("oxiview-site"),
                example: false,
            });
        }
        let mut findings = check_packages(root, &jobs)?;
        if self.packages.is_empty() {
            check_root_sources(root, &mut findings)?;
        }
        Ok(findings)
    }
}

struct Package<'a> {
    dir: PathBuf,
    name: &'a str,
    layer: Option<&'a Layer>,
    example: bool,
}

impl Package<'_> {
    fn check(&self, root: &Path, findings: &mut Vec<Finding>) -> Result<(), String> {
        let files = walk(root, &self.dir)?;
        if !self.example {
            rust::check_crate(root, &self.dir, self.name, self.layer, &files, findings)?;
        }
        oxi::check_files(
            root,
            &files,
            self.example || self.dir.starts_with("tools"),
            findings,
        )
    }
}

fn check_packages(root: &Path, jobs: &[Package<'_>]) -> Result<Vec<Finding>, String> {
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(jobs.len());
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..workers {
            handles.push(scope.spawn(|| {
                let mut findings = Vec::new();
                let mut errors = Vec::new();
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(error) = job.check(root, &mut findings) {
                        errors.push(error);
                    }
                    // Standalone syn spans are thread-local and each job has
                    // dropped its syntax trees before this cache is cleared.
                    oxiview_syntax::release_span_cache();
                }
                (findings, errors)
            }));
        }
        let mut findings = Vec::new();
        let mut errors = Vec::new();
        for handle in handles {
            let (worker_findings, worker_errors) = handle
                .join()
                .map_err(|_| "A style worker panicked".to_owned())?;
            findings.extend(worker_findings);
            errors.extend(worker_errors);
        }
        errors.into_iter().min().map_or(Ok(findings), Err)
    })
}

fn check_root_sources(root: &Path, findings: &mut Vec<Finding>) -> Result<(), String> {
    for dir in ["crates", "examples"] {
        let parent = Path::new(dir);
        let mut files = Vec::new();
        for entry in entries(root, parent)? {
            let entry = entry.map_err(|error| format!("{dir}: {error}"))?;
            let path = parent.join(entry.file_name());
            if entry
                .file_type()
                .map_err(|error| format!("{}: {error}", path.display()))?
                .is_file()
            {
                if dir == "crates" && extension(&path, "rs") {
                    comments::check(&path, &read(root, &path)?, findings);
                }
                files.push(path);
            }
        }
        oxi::check_files(root, &files, dir == "examples", findings)?;
    }
    Ok(())
}

struct Finding {
    path: PathBuf,
    line: usize,
    rule: &'static str,
    column: Option<usize>,
    message: String,
}

impl Finding {
    fn sort_key(&self) -> (&std::ffi::OsStr, usize, &'static str, Option<usize>, &str) {
        (
            self.path.as_os_str(),
            self.line,
            self.rule,
            self.column,
            &self.message,
        )
    }

    fn new(path: &Path, line: usize, rule: &'static str, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            line,
            column: None,
            rule,
            message: message.into(),
        }
    }

    fn at_offset(
        path: &Path,
        source: &str,
        offset: usize,
        rule: &'static str,
        message: String,
    ) -> Self {
        let prefix = &source[..offset];
        let line = prefix.bytes().filter(|&byte| byte == b'\n').count() + 1;
        let column = prefix
            .rsplit('\n')
            .next()
            .map_or(1, |last| last.chars().count() + 1);
        Self {
            column: Some(column),
            ..Self::new(path, line, rule, message)
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "{}:{}", self.path.display(), self.line)?;
        if let Some(column) = self.column {
            write!(output, ":{column}")?;
        }
        write!(output, ": [{}] {}", self.rule, self.message)
    }
}

fn package_dirs(root: &Path, dir: &str) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for entry in entries(root, Path::new(dir))? {
        let entry = entry.map_err(|error| format!("{dir}: {error}"))?;
        if entry
            .file_type()
            .map_err(|error| format!("{dir}: {error}"))?
            .is_dir()
            && !ignored(&entry.file_name())
            && let Ok(name) = entry.file_name().into_string()
        {
            names.insert(name);
        }
    }
    Ok(names)
}

fn walk(root: &Path, dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    collect(root, dir, &mut files)?;
    files.sort_unstable();
    Ok(files)
}

fn collect(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in entries(root, dir)? {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        let name = entry.file_name();
        let path = dir.join(&name);
        let kind = entry
            .file_type()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if kind.is_dir() && !ignored(&name) {
            collect(root, &path, files)?;
        } else if kind.is_file() && (extension(&path, "rs") || extension(&path, "oxi")) {
            files.push(path);
        }
    }
    Ok(())
}

fn entries(root: &Path, dir: &Path) -> Result<fs::ReadDir, String> {
    fs::read_dir(root.join(dir)).map_err(|error| format!("{}: {error}", dir.display()))
}

fn ignored(name: &std::ffi::OsStr) -> bool {
    name == "target" || name.as_encoded_bytes().starts_with(b".")
}

fn extension(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|found| found == ext)
}

fn read(root: &Path, path: &Path) -> Result<String, String> {
    fs::read_to_string(root.join(path)).map_err(|error| format!("{}: {error}", path.display()))
}

fn snake_case(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}
