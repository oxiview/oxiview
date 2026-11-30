//! Isolated workspaces exercise dependency rules and upstream patch inventories.

use super::*;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

const PATCH_RULES: &str = r#"
exempt = []
forbidden = []
dev-only = []
cross-targets = ["test-target"]
external = []
[crates]

[[patches]]
package = "example"
path = "vendor/example"
upstream-version = "1.2.3-rc.1+build"
upstream-archive-sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
licenses = ["LICENSE"]
checksums = "vendor/example/.upstream-checksums.toml"
modified = ["src/local.rs"]
"#;
const PATCH_ENTRIES: &str = "example = { path = 'vendor/example' }\n";
const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const LICENSE_CHECKSUM: &str =
    "'LICENSE' = 'e5dcffe836b6ec8a58e492419b550e65fb8cbdc308503979e5dacb33ac7ea3b7'\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new(crates: &[(&str, &str)]) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repository root");
        let directory = root.join("target/xtask").join(format!(
            "deps-fixture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&directory).expect("create temporary directory");
        let fixture = Self(directory);
        let members: Vec<_> = crates.iter().map(|(name, _)| *name).collect();
        fs::write(
            fixture.0.join("Cargo.toml"),
            format!(
                "[workspace]\nresolver = \"3\"\nmembers = {members:?}\nexclude = [\"external\"]\n"
            ),
        )
        .expect("write isolated workspace");
        for (name, dependencies) in crates {
            fixture.package(name, name, dependencies);
        }
        fixture
    }

    fn package(&self, path: &str, name: &str, dependencies: &str) {
        let directory = self.0.join(path);
        fs::create_dir_all(directory.join("src")).expect("create fixture crate");
        fs::write(directory.join("src/lib.rs"), "//! Test placeholder.\n")
            .expect("write fixture source");
        fs::write(directory.join("Cargo.toml"), format!("[package]\nname = {name:?}\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n{dependencies}\n")).expect("write fixture manifest");
    }

    fn errors(&self) -> Vec<String> {
        let rules = read_rules(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("repository root"),
        )
        .expect("read rules");
        violations(
            &metadata(&self.0).expect("read real Cargo metadata"),
            &rules,
        )
    }

    fn with_patch() -> Self {
        let fixture = Self::new(&[]);
        fs::create_dir(fixture.0.join("xtask")).expect("create fixture xtask directory");
        fs::write(fixture.0.join("xtask/layers.toml"), PATCH_RULES).expect("write patch rules");
        fixture.patch_entries(PATCH_ENTRIES);
        let vendor = fixture.0.join("vendor/example");
        fs::create_dir_all(vendor.join("src")).expect("create vendor directory");
        fs::write(vendor.join("LICENSE"), "MIT").expect("write license");
        fs::write(vendor.join("src/upstream.rs"), "abc").expect("write upstream file");
        fs::write(vendor.join("src/local.rs"), "local").expect("write patched file");
        fixture.write_checksums(&format!(
            "{LICENSE_CHECKSUM}'src/upstream.rs' = '{ABC_SHA256}'\n"
        ));
        fixture
    }

    fn patch_entries(&self, entries: &str) {
        let manifest = self.0.join("Cargo.toml");
        fs::write(
            manifest,
            format!("[workspace]\nresolver = '3'\nmembers = []\n[patch.crates-io]\n{entries}"),
        )
        .expect("write Cargo patches");
    }

    fn write_checksums(&self, entries: &str) {
        fs::write(
            self.0.join("vendor/example/.upstream-checksums.toml"),
            format!("[files]\n{entries}"),
        )
        .expect("write checksum manifest");
    }

    fn patch_errors(&self) -> Vec<String> {
        patch_violations(&self.0, &read_rules(&self.0).expect("read patch rules"))
            .expect("check patch inventory")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cross_targets_and_host_only_parse_from_workspace_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repository root");
    let rules = read_rules(root).expect("workspace rules");
    assert_eq!(
        rules.cross_targets,
        ["x86_64-unknown-linux-musl", "x86_64-pc-windows-msvc"]
    );
    assert!(rules.crates["oxiview-platform-macos"].host_only);
    assert!(!rules.crates["oxiview-text"].host_only);
}

#[test]
fn cross_targets_must_include_at_least_one_nonblank_triple() {
    let fixture = Fixture::new(&[]);
    fs::create_dir(fixture.0.join("xtask")).expect("create fixture xtask directory");
    for targets in ["[]", "['']", "['valid-target', '  ']"] {
        fs::write(fixture.0.join("xtask/layers.toml"), format!(
            "exempt = []\nforbidden = []\ndev-only = []\nexternal = []\ncross-targets = {targets}\n[crates]\n"
        )).expect("write fixture rules");
        let error = read_rules(&fixture.0).err().expect("invalid target list");
        assert!(
            error.contains("cross-targets must contain at least one triple and no blank entries")
        );
    }
}

#[test]
fn compliant_dependencies_pass() {
    let fixture = Fixture::new(&[
        ("oxiview-base", ""),
        (
            "oxiview-scene",
            "[dependencies]\noxiview-base = { path = '../oxiview-base' }",
        ),
        (
            "oxiview-render-cpu",
            "[dependencies]\noxiview-scene = { path = '../oxiview-scene' }",
        ),
        (
            "oxiview-testing",
            "[dependencies]\noxiview-scene = { path = '../oxiview-scene' }",
        ),
        (
            "oxiview-app",
            "[dependencies]\noxiview-scene = { path = '../oxiview-scene' }\noxiview-render-cpu = { path = '../oxiview-render-cpu' }\n[dev-dependencies]\noxiview-testing = { path = '../oxiview-testing' }",
        ),
    ]);
    assert_eq!(fixture.errors(), Vec::<String>::new());
}

#[test]
fn lower_layer_cannot_depend_on_upper_layer() {
    let fixture = Fixture::new(&[
        (
            "oxiview-base",
            "[dependencies]\nupper = { package = 'oxiview-core', path = '../oxiview-core', optional = true }",
        ),
        ("oxiview-core", ""),
    ]);
    let errors = fixture.errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("oxiview-base -> oxiview-core (normal"));
    assert!(errors[0].contains("allow"));
}

#[test]
fn adapter_cannot_depend_on_another_adapter() {
    let fixture = Fixture::new(&[
        (
            "oxiview-render-cpu",
            "[build-dependencies]\noxiview-render-wgpu = { path = '../oxiview-render-wgpu' }",
        ),
        ("oxiview-render-wgpu", ""),
    ]);
    let errors = fixture.errors();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("oxiview-render-cpu -> oxiview-render-wgpu (build"));
}

#[test]
fn objc2_is_restricted_even_when_renamed_and_target_specific() {
    for name in ["objc2", "objc2-app-kit"] {
        let fixture = Fixture::new(&[(
            "oxiview-base",
            &format!(
                "[target.'cfg(target_os = \"macos\")'.dependencies]\nbinding = {{ package = '{name}', path = '../external', optional = true }}"
            ),
        )]);
        fixture.package("external", name, "[workspace]");
        let errors = fixture.errors();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("external"));
        assert!(errors[0].contains(name));
    }
}

#[test]
fn renderer_rejects_appkit_and_accepts_metal_bindings() {
    for (name, allowed) in [("objc2-metal", true), ("objc2-app-kit", false)] {
        let fixture = Fixture::new(&[(
            "oxiview-render-wgpu",
            &format!("[dependencies]\nbinding = {{ package = '{name}', path = '../external' }}"),
        )]);
        fixture.package("external", name, "[workspace]");
        let errors = fixture.errors();
        if allowed {
            assert!(errors.is_empty(), "{errors:?}");
        } else {
            assert_eq!(errors.len(), 1);
            assert!(errors[0].contains(name));
        }
    }
}

#[test]
fn unregistered_workspace_member_is_rejected() {
    let fixture = Fixture::new(&[("oxiview-unknown", "")]);
    assert!(fixture.errors()[0].contains("not registered in layers.toml"));
}

#[test]
fn testing_is_only_a_dev_dependency() {
    for kind in ["dependencies", "build-dependencies"] {
        let fixture = Fixture::new(&[
            (
                "oxiview-base",
                &format!("[{kind}]\noxiview-testing = {{ path = '../oxiview-testing' }}"),
            ),
            ("oxiview-testing", ""),
        ]);
        assert!(fixture.errors()[0].contains("dev-only"));
    }
}

#[test]
fn dev_dependencies_still_obey_direction() {
    let fixture = Fixture::new(&[
        (
            "oxiview-core",
            "[dev-dependencies]\noxiview-platform-headless = { path = '../oxiview-platform-headless' }",
        ),
        ("oxiview-platform-headless", ""),
    ]);
    assert!(fixture.errors()[0].contains("(dev"));
}

#[test]
fn no_crate_can_depend_on_xtask() {
    let fixture = Fixture::new(&[
        (
            "oxiview-base",
            "[dev-dependencies]\nxtask = { path = '../xtask' }",
        ),
        ("xtask", ""),
    ]);
    assert!(fixture.errors()[0].contains("forbidden"));
}

#[test]
fn external_constraints_cover_each_context() {
    for (name, owner) in [
        ("taffy", "oxiview-layout"),
        ("parley", "oxiview-text"),
        ("fontique", "oxiview-text"),
        ("swash", "oxiview-text"),
        ("skrifa", "oxiview-text"),
        ("harfrust", "oxiview-text"),
        ("vello", "oxiview-render-wgpu"),
        ("wgpu", "oxiview-app"),
        ("objc2", "oxiview-platform-macos"),
    ] {
        for (consumer, expected) in [(owner, 0), ("oxiview-base", 1)] {
            let fixture = Fixture::new(&[(
                consumer,
                &format!("[dependencies]\n{name} = {{ path = '../external' }}"),
            )]);
            fixture.package("external", name, "[workspace]");
            assert_eq!(fixture.errors().len(), expected, "{consumer} -> {name}");
        }
    }
}

#[test]
fn database_fetch_failure_is_an_environment_error() {
    assert_eq!(deny_status(false, false, Some(1)), Status::Error);
    assert_eq!(deny_status(false, true, Some(1)), Status::Fail);
    assert_eq!(deny_status(false, true, None), Status::Error);
    assert_eq!(deny_status(true, true, Some(0)), Status::Pass);
}

#[test]
fn sha256_matches_nist_vectors() {
    assert_eq!(
        patches::sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(patches::sha256(b"abc"), ABC_SHA256);
    assert_eq!(
        patches::sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn repository_patch_inventory_matches() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repository root");
    let rules = read_rules(root).expect("read repository rules");
    let errors = patch_violations(root, &rules).expect("check repository patch inventory");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn patch_renames_match_the_real_package_name() {
    let fixture = Fixture::with_patch();
    fixture.patch_entries("renamed = { package = 'example', path = 'vendor/example' }");
    assert!(fixture.patch_errors().is_empty());
}

#[test]
fn unregistered_and_nonlocal_patches_are_rejected() {
    let fixture = Fixture::with_patch();
    fixture.patch_entries(&format!(
        "{PATCH_ENTRIES}unknown = {{ path = 'vendor/unknown' }}\n\
         remote = {{ git = 'https://example.invalid/remote' }}\n\
         registry = {{ registry = 'other', version = '1' }}\n"
    ));
    let errors = fixture.patch_errors();
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert!(errors[0].contains("registry: expected a local path"));
    assert!(errors[1].contains("remote: expected a local path"));
    assert!(errors[2].contains("unknown: unregistered patch"));
}

#[test]
fn registered_patch_requires_an_exact_cargo_entry() {
    let fixture = Fixture::with_patch();
    fixture.patch_entries("example = { path = './vendor/example' }");
    let errors = fixture.patch_errors();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].contains("missing from [patch.crates-io]"));
    assert!(errors[1].contains("unregistered patch"));
    fs::write(fixture.0.join("Cargo.toml"), "[workspace]\nmembers = []\n")
        .expect("remove Cargo patch table");
    let errors = fixture.patch_errors();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("missing from [patch.crates-io]"));
}

#[test]
fn license_must_exist_and_be_nonempty() {
    let fixture = Fixture::with_patch();
    let license = fixture.0.join("vendor/example/LICENSE");
    fs::remove_file(&license).expect("remove license");
    assert!(
        fixture
            .patch_errors()
            .iter()
            .any(|error| error.contains("LICENSE: missing license file"))
    );
    fs::write(&license, "").expect("write empty license");
    assert!(
        fixture
            .patch_errors()
            .iter()
            .any(|error| error.contains("LICENSE: empty license file"))
    );
}

#[test]
fn upstream_file_must_exist_and_match_its_checksum() {
    let fixture = Fixture::with_patch();
    let upstream = fixture.0.join("vendor/example/src/upstream.rs");
    fs::write(&upstream, "changed").expect("tamper with upstream file");
    assert!(fixture.patch_errors()[0].contains("upstream.rs: SHA-256 mismatch"));
    fs::remove_file(&upstream).expect("remove upstream file");
    assert!(fixture.patch_errors()[0].contains("upstream.rs: missing checksummed upstream file"));
}

#[test]
fn modified_file_must_exist() {
    let fixture = Fixture::with_patch();
    fs::remove_file(fixture.0.join("vendor/example/src/local.rs")).expect("remove modified file");
    assert!(fixture.patch_errors()[0].contains("local.rs: missing modified vendor file"));
}

#[test]
fn unlisted_file_is_rejected() {
    let fixture = Fixture::with_patch();
    fs::write(fixture.0.join("vendor/example/src/extra.rs"), "").expect("write extra file");
    assert!(
        fixture
            .patch_errors()
            .iter()
            .any(|error| error.contains("extra.rs: unauthorized vendor file"))
    );
}

#[test]
fn modified_and_checksummed_paths_must_be_disjoint() {
    let fixture = Fixture::with_patch();
    fixture.write_checksums(&format!(
        "{LICENSE_CHECKSUM}'src/upstream.rs' = '{ABC_SHA256}'\n'src/local.rs' = '25bf8e1a2393f1108d37029b3df5593236c755742ec93465bbafa9b290bddcf6'\n"
    ));
    assert!(
        fixture
            .patch_errors()
            .iter()
            .any(|error| error.contains("local.rs: listed in both modified and checksums"))
    );
}

#[test]
fn checksum_paths_and_digests_are_validated() {
    let fixture = Fixture::with_patch();
    let rules = read_rules(&fixture.0).expect("read patch rules");
    for entry in [
        format!("'../other' = '{ABC_SHA256}'"),
        format!("'src/upstream.rs' = '{}'", ABC_SHA256.to_uppercase()),
        "'src/upstream.rs' = 'abc'".into(),
    ] {
        fixture.write_checksums(&entry);
        let error = patch_violations(&fixture.0, &rules).expect_err("invalid checksum entry");
        assert!(error.contains("invalid path or SHA-256 digest"), "{error}");
    }
}

#[test]
fn malformed_patch_rules_are_rejected() {
    let fixture = Fixture::with_patch();
    for (valid, invalid, field) in [
        (
            r#"package = "example""#,
            r#"package = "bad name""#,
            "package",
        ),
        (
            r#"path = "vendor/example""#,
            r#"path = "../example""#,
            "path",
        ),
        ("1.2.3-rc.1+build", "1.2.3+", "upstream-version"),
        ("0123456789abcdef", "z", "upstream-archive-sha256"),
        (r#"["LICENSE"]"#, "[]", "licenses"),
        (
            "vendor/example/.upstream-checksums.toml",
            "/tmp/checksums.toml",
            "checksums",
        ),
        (r#"["src/local.rs"]"#, r#"["b", "a"]"#, "modified"),
        (r#"["src/local.rs"]"#, r#"["a", "a"]"#, "modified"),
        (r#"["src/local.rs"]"#, r#"["../a"]"#, "modified"),
        (r#"["src/local.rs"]"#, r#"[".. /a"]"#, "modified"),
    ] {
        fs::write(
            fixture.0.join("xtask/layers.toml"),
            PATCH_RULES.replace(valid, invalid),
        )
        .expect("write malformed rules");
        let error = read_rules(&fixture.0).err().expect("reject malformed rule");
        assert!(error.contains(&format!("invalid {field}")), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn vendor_symlinks_are_rejected() {
    let fixture = Fixture::with_patch();
    let vendor = fixture.0.join("vendor/example");
    std::os::unix::fs::symlink(vendor.join("LICENSE"), vendor.join("src/link"))
        .expect("symlink to license");
    let errors = fixture.patch_errors();
    assert!(
        errors
            .iter()
            .any(|error| error.contains("symlinks and special files"))
    );

    let manifest = vendor.join(".upstream-checksums.toml");
    let moved = fixture.0.join("moved.toml");
    fs::rename(&manifest, &moved).expect("move checksum manifest");
    std::os::unix::fs::symlink(moved, manifest).expect("symlink to checksum manifest");
    let rules = read_rules(&fixture.0).expect("read patch rules");
    let error = patch_violations(&fixture.0, &rules).expect_err("reject symlinked manifest");
    assert!(error.contains("symlinks are not allowed"), "{error}");
}
