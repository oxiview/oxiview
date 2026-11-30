//! Formats workspace Rust and .oxi sources and reports formatting drift together.

use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

use oxiview_syntax::{Source, format_oxi, release_span_cache};

use crate::{
    check::{Check, cargo_command},
    report::Status,
};

pub(crate) struct FmtCheck {
    pub check: bool,
}

impl Check for FmtCheck {
    fn name(&self) -> &str {
        "fmt"
    }

    fn run(&self, root: &Path) -> (Status, String) {
        let mut cargo = cargo_command(root);
        cargo.args(["fmt", "--all"]);
        if self.check {
            cargo.arg("--check");
        }
        let (mut status, mut log) = match cargo.output() {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                let mut log = format!("{stdout}{stderr}");
                let status = match output.status.code() {
                    Some(0) => Status::Pass,
                    Some(_) => Status::Fail,
                    None => Status::Error,
                };
                if status != Status::Pass {
                    let _ = writeln!(log, "\nProcess status: {}", output.status);
                }
                (status, log)
            }
            Err(error) => (
                Status::Error,
                format!("Cannot execute cargo fmt: {error}\n"),
            ),
        };
        self.format_oxi_sources(root, &mut status, &mut log);
        (status, log)
    }
}

impl FmtCheck {
    fn format_oxi_sources(&self, root: &Path, status: &mut Status, log: &mut String) {
        let mut sources = Vec::new();
        for dir in ["crates", "examples"] {
            if let Err(error) = collect_sources(root, Path::new(dir), &mut sources) {
                *status = Status::Error;
                let _ = writeln!(log, "Cannot scan {dir}: {error}");
            }
        }
        sources.sort();
        for path in sources {
            match self.format_file(root, &path, log) {
                Ok(Status::Fail) if *status == Status::Pass => *status = Status::Fail,
                Ok(_) => {}
                Err(error) => {
                    *status = Status::Error;
                    let _ = writeln!(log, "{}: {error}", path.display());
                }
            }
        }
        release_span_cache();
    }

    fn format_file(&self, root: &Path, path: &Path, log: &mut String) -> io::Result<Status> {
        let full_path = root.join(path);
        let original = fs::read_to_string(&full_path)?;
        let display = path.display();
        let formatted = match format_oxi(&original, inferred_mode(&original)) {
            Ok(formatted) => formatted,
            Err(problem) => {
                let before = &original[..problem.range.start];
                let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
                let line_prefix = before.rsplit_once('\n').map_or(before, |(_, last)| last);
                let column = line_prefix.chars().count() + 1;
                let _ = writeln!(log, "{display}:{line}:{column}: {}", problem.message);
                return Ok(Status::Fail);
            }
        };
        if formatted != original {
            if self.check {
                let _ = writeln!(log, "Would reformat {display}");
                return Ok(Status::Fail);
            }
            fs::write(full_path, formatted)?;
            let _ = writeln!(log, "Formatted {display}");
        }
        Ok(Status::Pass)
    }
}

fn collect_sources(root: &Path, dir: &Path, sources: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(dir))? {
        let entry = entry?;
        let name = entry.file_name();
        let path = dir.join(&name);
        let kind = entry.file_type()?;
        if kind.is_dir() && name != "target" && !name.as_encoded_bytes().starts_with(b".") {
            collect_sources(root, &path, sources)?;
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "oxi") {
            sources.push(path);
        }
    }
    Ok(())
}

fn inferred_mode(text: &str) -> Source {
    let text = skip_trivia(text.trim_start_matches('\u{feff}'));
    let body = after_crate_directive(text).map_or(text, skip_trivia);
    if body.starts_with(['<', '{']) {
        Source::Fragment
    } else {
        Source::Module
    }
}

fn after_crate_directive(text: &str) -> Option<&str> {
    let mut rest = skip_trivia(text.strip_prefix("crate")?).strip_prefix('=')?;
    // Only the path and comments can precede the directive's semicolon.
    while let Some(index) = rest.find([';', '/']) {
        let tail = &rest[index..];
        if let Some(body) = tail.strip_prefix(';') {
            return Some(body);
        }
        rest = skip_trivia(tail);
        if rest.len() == tail.len() {
            break;
        }
    }
    None
}

fn skip_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        if let Some(comment) = text.strip_prefix("//") {
            text = comment.split_once('\n').map_or("", |(_, rest)| rest);
        } else if let Some(comment) = text.strip_prefix("/*") {
            let mut depth = 1;
            text = comment;
            while depth > 0 {
                let Some(index) = text.find(['/', '*']) else {
                    return "";
                };
                text = &text[index..];
                if text.starts_with("/*") {
                    depth += 1;
                    text = &text[2..];
                } else if text.starts_with("*/") {
                    depth -= 1;
                    text = &text[2..];
                } else {
                    text = &text[1..];
                }
            }
        } else {
            return text;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../target/xtask")
                .join(format!("fmt-{}-{name}", std::process::id()));
            fs::create_dir_all(root.join("crates")).expect("create fixture crates");
            fs::create_dir_all(root.join("examples")).expect("create fixture examples");
            Self(root)
        }

        fn write(&self, path: &str, contents: &str) -> PathBuf {
            let file = self.0.join(path);
            fs::create_dir_all(file.parent().expect("fixture parent")).expect("create directory");
            fs::write(&file, contents).expect("write fixture source");
            file
        }

        fn run(&self, check: bool) -> (Status, String) {
            let (mut status, mut log) = (Status::Pass, String::new());
            FmtCheck { check }.format_oxi_sources(&self.0, &mut status, &mut log);
            (status, log)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn inference_after_trivia_and_crate_directive_uses_the_body() {
        use Source::{Fragment, Module};
        let prefix = "\u{feff} // 🐍\ncrate /* outer /* nested */ */ = ::oxiview /* ; */; // hi\n";
        let module = "pub view demo() { <Node/> }";
        for (body, mode) in [
            ("<Node/>", Fragment),
            ("{value}", Fragment),
            (module, Module),
        ] {
            for head in ["", "crate = ::oxiview; ", prefix] {
                assert_eq!(inferred_mode(&format!("{head}{body}")), mode);
            }
        }
    }

    #[test]
    fn formatting_check_then_write_reports_drift_and_formats_only_sources() {
        let fixture = Fixture::new("drift");
        let source = fixture.write("examples/app/view.oxi", "<Node />");
        for dir in ["crates/.hidden", "examples/target", "fuzz"] {
            fixture.write(&format!("{dir}/bad.oxi"), "<");
        }
        let relative = PathBuf::from_iter(["examples", "app", "view.oxi"]);
        let path = relative.display();
        let read_source = || fs::read_to_string(&source).expect("read source");
        let drift = format!("Would reformat {path}\n");
        assert_eq!(fixture.run(true), (Status::Fail, drift));
        assert_eq!(read_source(), "<Node />");
        let written = format!("Formatted {path}\n");
        assert_eq!(fixture.run(false), (Status::Pass, written));
        assert_eq!(read_source(), "<Node/>\n");
        assert_eq!(fixture.run(true), (Status::Pass, String::new()));
    }

    #[test]
    fn formatting_invalid_source_reports_position_and_preserves_text() {
        let fixture = Fixture::new("syntax");
        let invalid = "<Node>\n</Wrong>";
        let source = fixture.write("crates/bad.oxi", invalid);
        let relative = Path::new("crates").join("bad.oxi");
        let log = format!(
            "{}:2:3: closing tag does not match Node\n",
            relative.display()
        );
        assert_eq!(fixture.run(false), (Status::Fail, log));
        assert_eq!(fs::read_to_string(source).expect("read source"), invalid);
    }
}
