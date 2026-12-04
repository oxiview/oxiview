//! Covers the structural, signature, architecture, and Rust source rules.

use super::*;

#[test]
fn structural_rules_respect_caps_and_external_test_modules() {
    let fixture = Fixture::new();
    let lib = "//! Module header.\n#[cfg(all(test, unix))]\nmod system;\n\
               #[cfg(test)]\n#[path = \"unit/extra.rs\"] mod selected;\n";
    fixture.rust("src/lib.rs", &format!("{lib}{}", "\n".repeat(795)));
    fixture.rust(
        "src/system.rs",
        &format!("mod nested;\n{}", "\n".repeat(800)),
    );
    fixture.rust("src/system/nested.rs", "pub struct TestConfig;");
    fixture.rust("src/unit/extra.rs", "pub struct TestConfig;");
    fixture.rust("src/only.rs", "#![cfg(test)]\npub struct TestOptions;");
    fixture.rust(
        "src/marked.rs",
        "//! Explicit unit-test-only.\npub struct TestConfig;",
    );
    fixture.rust("src/tests/custom.rs", "pub struct TestConfig;");
    fixture.rust("src/isolated_tests.rs", "pub struct TestConfig;");
    fixture.rust(
        "src/inline.rs",
        &format!(
            "/*! Module header. */\n#[cfg(all(unix, test))]\nmod test {{\n{}}}\n",
            "\n".repeat(77)
        ),
    );
    fixture.pass();

    fixture.rust("src/lib.rs", &format!("{lib}{}", "\n".repeat(796)));
    fixture.rust(
        "src/inline.rs",
        &format!(
            "//! Header.\n#[cfg(test)]\n#[cfg(unix)]\nmod test {{\n{}}}\n",
            "\n".repeat(77)
        ),
    );
    fixture.rust("src/empty.rs", "//!   \n");
    fixture.rust("src/tests/legacy/mod.rs", "");
    let log = fixture.fail(&[
        ("file-length", 1),
        ("inline-test-length", 1),
        ("module-doc", 1),
        ("no-mod-rs", 1),
    ]);
    assert!(log.contains("inline.rs:2: [inline-test-length]"), "{log}");
    assert!(log.contains("lib.rs:801: [file-length]"), "{log}");
}

#[test]
fn facade_accepts_wrappers_and_rejects_definitions_in_nested_modules() {
    let fixture = Fixture::new();
    let header =
        "//! Facade header.\npub use other::Thing;\npub type Alias = Thing;\nmod empty {}\n";
    fixture.write(
        "crates/oxiview/src/lib.rs",
        &format!("{header}macro_rules! demo {{ () => {{ $crate::Thing }} }}"),
    );
    fixture.pass();
    fixture.write("crates/oxiview/src/lib.rs", &format!(
        "{header}pub mod parts {{\nfn body() {{}}\nmacro_call!();\nmod deep {{ static VALUE: () = (); }}\n}}\n"
    ));
    fixture.write("crates/oxiview/src/extra.rs", "//! Header.\nstruct Local;");
    fixture.fail(&[("thin-facade", 4)]);
}

#[test]
fn public_names_methods_and_value_contracts_are_checked() {
    let fixture = Fixture::new();
    let clean = r#"
//! Module header.
#[must_use = "keep this value"] pub struct PanelOptions;
pub(crate) enum PrivateConfig {}
type OtherConfig = ();
pub type NamedStyle = ();
pub struct Reader;
impl Reader {
    pub fn get_unit(&self) -> (()) {}
    pub fn get_args(&self, _: bool) -> u8 { 0 }
    pub fn get_mut(&mut self) -> u8 { 0 }
    fn get_private(&self) -> u8 { 0 }
    pub fn allowed(_: Option<bool>, _: bool, _: &bool) {}
}
impl OtherTrait for Reader { fn get_external(&self) -> u8 { 0 } }
#[cfg(all(test, unix))] pub struct TestConfig;
#[cfg(test)] pub fn toggles(_: bool, _: bool) {}
"#;
    fixture.rust("src/lib.rs", clean);
    fixture.pass();

    fixture.rust(
        "src/lib.rs",
        &format!(
            "{clean}\n{}",
            r#"
pub struct StructConfig;
pub enum EnumConfig {}
pub type AliasConfig = ();
pub struct View;
pub enum AppWindow {}
pub struct PanelStyle;
pub enum PanelPatch {}
pub struct RunOptions;
pub struct MotionSpec;
pub struct ScopeGuard;
pub struct ResourceLease;
pub fn choose(_: bool, _: bool) {}
impl Reader {
    pub fn get_value(&self) -> u8 { 0 }
    pub fn set(_: bool, _: bool, _: bool) {}
}
pub trait Access {
    fn get_state(&self) -> u8;
    fn set_state(&self, _: bool, _: bool);
}
#[cfg(any(test, unix))] pub struct PlatformConfig;
"#
        ),
    );
    fixture.fail(&[
        ("options-naming", 4),
        ("must-use-type", 8),
        ("no-get-prefix", 2),
        ("bool-params", 3),
    ]);
}

#[test]
fn acl_resolves_aliases_and_checks_each_public_signature_surface() {
    let fixture = Fixture::new();
    let lib = r#"
//! Public API.
mod inner;
use oxiview_base::{Affine, Point};
use kurbo as internal;
pub use inner::Owned;
pub fn local(_: Point) -> Affine { internal::internal_fn() }
pub fn shadow<internal>(_: internal) {}
#[cfg(test)] pub fn mocked(_: ::kurbo::Point) {}
pub(crate) fn restricted(_: ::kurbo::Point) {}
"#;
    let inner = r#"
//! Private provider.
use kurbo::BezPath;
pub struct Owned { private: BezPath }
pub struct Point;
pub type LocalPoint = Point;
impl Owned { fn hidden(_: BezPath) {} }
"#;
    fixture.rust("src/lib.rs", lib);
    fixture.rust("src/inner.rs", inner);
    fixture.write(
        "crates/oxiview-app/src/lib.rs",
        "//! Wgpu bridge.\npub mod gpu { pub use wgpu::Device; }",
    );
    fixture.write(
        "crates/oxiview-render-wgpu/src/lib.rs",
        "//! Wgpu bridge.\npub fn gpu() -> wgpu::Device {}",
    );
    fixture.pass();

    fixture.rust(
        "src/lib.rs",
        &format!(
            "{lib}\n{}",
            r#"
pub use ::objc2_app_kit::NSWindow;
pub use self::internal as reexport;
pub use inner::Imported;
pub type PublicAlias = wgpu::Device;
pub const PUBLIC_CONST: ::swash::FontRef = make();
pub static PUBLIC_STATIC: image::ImageBuffer = make();
pub trait Reader: ::peniko::Read {
    type Buffer: parley::Read;
    const COLOR: peniko::Color;
    fn parse<T: glifo::Read>(&self, arg: Option<internal::Point>) -> url::Url;
}
pub struct Parts { pub path: internal::BezPath }
pub enum Case { V(::taffy::Node), N { x: ::png::Reader } }
pub fn bounded<T>() where T: internal::Shape {}
pub mod outer {
    use super::internal as geometry;
    pub fn exposed() -> geometry::Point {}
}
"#
        ),
    );
    fixture.rust(
        "src/inner.rs",
        &format!(
            "{inner}\n{}",
            r#"
pub use ::fontique::FamilyId as Imported;
pub fn make() -> BezPath {}
impl Owned {
    pub const DEFAULT: ::half::f16 = make();
    pub fn leak(&self) -> BezPath {}
}
impl ::kurbo::Shape for Owned {}
impl Owned { pub fn cfg(&self, #[cfg(test)] arg: ::image::ImageBuffer) {} }
"#
        ),
    );
    let log = fixture.fail(&[("acl-public-signature", 21)]);
    assert!(
        log.contains("inner.rs:11: [acl-public-signature] public API exposes kurbo::BezPath"),
        "{log}"
    );
    assert!(!log.contains("wgpu/src/"), "{log}");
}

#[test]
fn acl_follows_reexports_of_local_modules_and_globs() {
    let fixture = Fixture::new();
    fixture.rust(
        "src/lib.rs",
        r#"
//! API surface.
mod provider {
    pub mod exposed {
        pub use ::kurbo::Point;
    }
    pub mod group {
        pub use ::image::ImageBuffer;
    }
    mod unreachable {
        pub use ::url::Url;
    }
}
"#,
    );
    fixture.pass();
    let lib = fs::read_to_string(fixture.0.join("crates/oxiview-core/src/lib.rs"))
        .expect("read fixture source");
    fixture.rust(
        "src/lib.rs",
        &format!("{lib}\npub use provider::exposed;\npub use provider::group::*;"),
    );
    let log = fixture.fail(&[("acl-public-signature", 2)]);
    assert!(!log.contains("url::Url"), "{log}");
}

#[test]
fn pure_domain_checks_imports_and_nested_paths_but_excludes_tests() {
    let fixture = Fixture::new();
    let clean = r#"
//! Pure domain.
use std::{thread::{self, ThreadId}, time::Duration};
use std::time as clock;
const X: &str = env!("HOME");
const Y: Option<&str> = option_env!("HOME");
thread_local! { static X: usize = 0; }
fn work() -> clock::Duration {
    let _: thread::Result<()> = Ok(());
    thread::panicking();
    #[cfg(test)]
    { std::thread::spawn(|| {}); }
    #[cfg(all(test, feature = "fixture"))]
    let _irrelevant = std::fs::read("test");
    Duration::ZERO
}
#[cfg(test)] use std::fs;
#[cfg(test)] fn allowed() { std::process::exit(0); }
#[cfg(test)] impl Time { fn allowed() { std::time::Instant::now(); } }
mod local { pub struct fs; }
fn local() -> local::fs { local::fs }
"#;
    fixture.rust("src/lib.rs", clean);
    fixture.write("crates/oxiview-app/src/lib.rs", "//! Shell.\nuse std::fs;");
    fixture.pass();

    fixture.rust(
        "src/lib.rs",
        &format!(
            "{clean}\n{}",
            r#"
use ::std::{fs as files, net, process, env, time::{SystemTime, Instant}, thread::{Builder, spawn}};
fn intrusive() {
    let _ = files::read("input");
    let _ = clock::Instant::now();
    let _ = ::std::time::SystemTime::now();
    let _ = vec![std::env::var("X")];
    use ::std::thread as os;
    os::spawn(|| {});
    #[cfg(any(test, feature = "fixture"))]
    { std::thread::Builder::new(); }
}
"#
        ),
    );
    let log = fixture.fail(&[("pure-domain", 14)]);
    assert!(log.contains("std::time::Instant::now"), "{log}");
    assert!(log.contains("std::thread::Builder::new"), "{log}");
}

#[test]
fn comment_tokens_ignore_literals_and_require_milestones() {
    let fixture = Fixture::new();
    let source = r###"
//! Header.
const PLAIN: &str = "quoted \" // TODO:";
const RAW: &str = r#"x\" /* FIXME */"#;
const RAW_BYTES: &[u8] = br#" // TODO "#;
const RAW_C: &CStr = cr#" // FIXME "#;
const SLASH: char = '/';
const APOSTROPHE: char = '\'';
const UNICODE: char = '💡';
fn lifetime<'tag>() {} // names like TODO_COUNT and PrefixFIXME
/* TODO(M12): tracked. /* FIXME(M9): nested tracked. */ */
"###;
    fixture.rust("src/lib.rs", source);
    fixture.pass();
    fixture.rust(
        "src/lib.rs",
        &format!("{source}\n// TODO: untracked\n/* nested /*\nFIXME(later)\n*/ end */\n"),
    );
    fixture.rust("build.rs", "// FIXME: build script\n");
    fixture.rust("tests/probe.rs", "// TODO: integration test\n");
    let log = fixture.fail(&[("todo-milestone", 4)]);
    assert!(log.contains("build.rs:1: [todo-milestone]"), "{log}");
    assert!(log.contains("lib.rs:15: [todo-milestone]"), "{log}");
}

#[test]
fn tracing_checks_domain_and_operation_after_macro_options() {
    let fixture = Fixture::new();
    let clean = r#"
//! Header.
fn trace() {
    tracing::info_span!("ui.frame");
    warn_span!(target: "different.target", parent: Some(parent), "ui.dispatch2");
    span!(parent: &parent, Level::INFO, "ui.paint_update");
    #[cfg(test)]
    { debug_span!("ignored"); }
}
"#;
    fixture.rust("src/lib.rs", clean);
    fixture.pass();
    fixture.rust(
        "src/lib.rs",
        &format!(
            "{clean}\n{}",
            r#"
fn bad() {
    tracing::debug_span!("layout.frame");
    tracing::error_span!(target: "ui.good", "ui.Bad");
    tracing::span!(tracing::Level::TRACE, "ui.");
    trace_span!("ui.nested.operation");
}
"#
        ),
    );
    fixture.fail(&[("tracing-span", 4)]);
}

#[test]
fn test_sleep_tracks_imports_and_scoped_waivers() {
    let fixture = Fixture::new();
    let clean = r#"
//! Header.
use std::thread as os;
use std::thread::sleep as nap;
fn shell() { os::sleep(delay); }
#[cfg(test)]
mod tests {
    use super::{os, nap};
    use timers::sleep;
    #[expect(clippy::disallowed_methods, reason = "Watcher polls OS delivery")]
    fn allowed() { os::sleep(delay); }
    // style: allow-test-sleep (Watcher polls OS delivery)
    #[test]
    fn comment() { nap(delay); }
    fn another_library() { sleep(delay); }
}
#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "Watcher polls OS delivery")]
mod watcher;
"#;
    fixture.rust("src/lib.rs", clean);
    fixture.rust(
        "src/watcher.rs",
        "use std::thread::sleep; fn excused() { sleep(delay); }",
    );
    fixture.rust("tests/watcher/nested.rs", "// style: allow-test-sleep (Watcher waits for OS delivery)\nfn allowed() { std::thread::sleep(delay); }");
    fixture.pass();

    fixture.rust(
        "src/lib.rs",
        &format!(
            "{clean}\n{}",
            r#"
#[cfg(all(test, unix))]
fn direct() { (thread::sleep)(delay); thread::sleep(delay); }
#[cfg(test)]
fn alias() { nap(delay); }
#[cfg(test)]
fn empty() {
    #[expect(clippy::disallowed_methods, reason = "  ")]
    fn nested() { ::std::thread::sleep(delay); }
}
"#
        ),
    );
    fixture.rust(
        "tests/watcher/nested.rs",
        "use std::thread::{self, sleep}; fn raw() { thread::sleep(a);\n sleep(b); }",
    );
    fixture.fail(&[("no-test-sleep", 6)]);
}

#[test]
fn facade_wgpu_exports_require_top_level_gpu_module() {
    let fixture = Fixture::new();
    let lib = "crates/oxiview/src/lib.rs";
    fixture.write(lib, "//! Facade.\npub mod gpu;\n");
    fixture.write(
        "crates/oxiview/src/gpu.rs",
        "//! Device access.\npub use wgpu; pub mod nested; pub type Alias = Option<wgpu::Device>;",
    );
    fixture.write(
        "crates/oxiview/src/gpu/nested.rs",
        "//! Textures.\npub use wgpu::Texture;",
    );
    fixture.pass();
    fixture.write(lib, "//! Facade.\npub mod gpu; pub use wgpu::Device; pub mod window { pub mod gpu { pub use wgpu::Queue; } } pub use gpu::*; pub use gpu::Alias as Leaked;");
    fixture.write(
        "crates/oxiview-app/src/lib.rs",
        "//! Application.\npub use wgpu::Device;",
    );
    fixture.fail(&[("acl-public-signature", 5)]);
}
