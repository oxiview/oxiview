//! Exercises each style diagnostic in isolated, disposable workspaces.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering},
};

#[path = "tests_rust.rs"]
mod rust;

use super::*;

static NEXT: AtomicUsize = AtomicUsize::new(0);

const RULES: &str = r#"
exempt = []
forbidden = []
dev-only = []
cross-targets = ["fixture"]
external = []

[crates.oxiview-core]
context = "ui"
role = "context"
pure-domain = true
allow = []

[crates.oxiview-app]
context = "composition"
role = "composition-root"
allow = []

[crates.oxiview]
context = "facade"
role = "facade"
allow = []
"#;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target/xtask")
            .join(format!(
                "style-fixture-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        let fixture = Self(path);
        fixture.write("xtask/layers.toml", RULES);
        for directory in ["crates", "examples"] {
            fs::create_dir(fixture.0.join(directory)).expect("create fixture source directory");
        }
        fixture
    }

    fn write(&self, relative: &str, source: &str) {
        let file = self.0.join(relative);
        fs::create_dir_all(file.parent().expect("fixture parent"))
            .expect("create fixture directory");
        fs::write(file, source).expect("write fixture source");
    }

    fn rust(&self, path: &str, source: &str) {
        self.write(&format!("crates/oxiview-core/{path}"), source);
    }

    fn run(&self, packages: &[&str]) -> (Status, String) {
        StyleCheck {
            packages: packages.iter().map(|name| (*name).into()).collect(),
        }
        .run(&self.0)
    }

    fn pass(&self) {
        let (status, log) = self.run(&[]);
        assert_eq!(status, Status::Pass, "{log}");
    }

    fn fail(&self, expected: &[(&str, usize)]) -> String {
        let (status, log) = self.run(&[]);
        assert_eq!(status, Status::Fail, "{log}");
        let mut observed = BTreeMap::new();
        for line in log.lines() {
            let rule = line
                .split_once(": [")
                .expect("diagnostic includes rule")
                .1
                .split_once(']')
                .expect("diagnostic closes rule")
                .0;
            *observed.entry(rule).or_insert(0) += 1;
        }
        assert_eq!(observed, expected.iter().copied().collect(), "{log}");
        log
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn oxi_checks_sources_macros_and_exact_lint_positions() {
    let fixture = Fixture::new();
    fixture.write("crates/oxiview-core/tests/view.oxi", "<Node/>\n");
    fixture.write(
        "examples/app/screen.oxi",
        "\u{feff}// Window shell, mounted once.\ncrate /* path */ = ::oxiview;\n<Node/>\n",
    );
    fixture.write("examples/app/src/lib.rs", r#"fn view() { view! { crate = ::oxiview; <Node/> } } const X: &str = "crate = oxiview_core;";"#);
    fixture.write("fuzz/corpus/Bad.oxi", "//! ignored");
    fixture.write("crates/root_fragment.oxi", "<Node/>");
    fixture.pass();

    fixture.write(
        "examples/app/Bad-View.oxi",
        "/// Item docs\nview render_panel() { <Node/> }\n",
    );
    fixture.write(
        "examples/app/internal.oxi",
        "// Panel, mounted once.\ncrate = /* path */ oxiview_core;\nview panel() { crate = ::oxiview_core; <Node/> }\n",
    );
    fixture.write(
        "examples/app/src/lib.rs",
        r#"
fn make() {
    oxiview::view! { crate = ::oxiview_core; <Node/> }
    oxi_view!(crate = oxiview_core; "fragment.oxi");
    wrapper!(oxi_module!(crate = ::oxiview_core; "module.oxi"));
}
"#,
    );
    let log = fixture.fail(&[
        ("oxi-file-name", 1),
        ("oxi-header", 1),
        ("oxi-facade", 5),
        ("oxi-lint", 1),
    ]);
    assert!(log.contains("Bad-View.oxi:2:6: [oxi-lint]"), "{log}");
}

#[test]
fn package_filter_limits_both_source_trees_and_reports_unknown_names() {
    let fixture = Fixture::new();
    fixture.rust("src/lib.rs", "pub struct BadConfig;");
    fixture.write("crates/oxiview-core/tests/Bad.oxi", "<Node/>");
    fixture.write(
        "examples/valid/screen.oxi",
        "// Panel mounted once.\n<Node/>",
    );
    fixture.write("examples/other/Bad.oxi", "<Node/>");
    assert_eq!(fixture.run(&["valid"]).0, Status::Pass);
    let (status, log) = fixture.run(&["valid", "oxiview-core", "valid"]);
    assert_eq!(status, Status::Fail);
    assert!(
        log.contains("crates/oxiview-core/src/lib.rs:1: [module-doc]"),
        "{log}"
    );
    assert!(
        log.contains("crates/oxiview-core/tests/Bad.oxi:1: [oxi-file-name]"),
        "{log}"
    );
    assert!(!log.contains("examples/other"), "{log}");
    for unknown in ["missing", "../crates", "xtask"] {
        let (status, log) = fixture.run(&["oxiview-core", unknown]);
        assert_eq!(status, Status::Error, "{log}");
        assert!(
            log.contains(&format!("Unknown style package {unknown:?}")),
            "{log}"
        );
    }
}
