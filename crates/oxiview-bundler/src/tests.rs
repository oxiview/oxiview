//! A synthetic x64 image stands in for each template. No binary executes.

use super::*;
use oxiview_installer_core::MAINTENANCE_PATH;
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
};

const PROJECT: &str = r##"
[app]
id = "org.oxiview.window-lab"
name = "Window Lab"
publisher = "Example Studio"
binary = "window-lab"
version = "1.2.0-alpha.4"
revision = 104
channel = "stable"

[windows]
resources = ["assets/**"]
desktop_shortcut = true
[windows.installer]
locales = ["zh-CN", "en-US"]
license = "terms.txt"
accent = "#4455ff"
"##;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!(
                "oxiview-bundler-{:016x}",
                getrandom::u64().unwrap()
            ));
        fs::create_dir_all(dir.join("assets")).unwrap();
        fs::write(dir.join("assets/中文.txt"), "一二三").unwrap();
        fs::write(dir.join("assets/icon.png"), [9u8; 32]).unwrap();
        fs::write(dir.join("terms.txt"), "Example terms").unwrap();
        fs::write(dir.join("oxiview.toml"), PROJECT).unwrap();
        fs::write(dir.join("demo.exe"), pe("")).unwrap();
        Self(dir)
    }
    fn request(&self, policy: Trust) -> Build {
        let tag = format!("OXIVIEW-TRUST-V1:{}\0", policy.marker());
        let stub = self.0.join("stub.exe");
        let helper = self.0.join("maintenance.exe");
        fs::write(&stub, pe(&tag)).unwrap();
        fs::write(&helper, pe(&tag)).unwrap();
        Build {
            config: self.0.join("oxiview.toml"),
            binary: Some(self.0.join("demo.exe")),
            manifest_path: None,
            tools_manifest: None,
            msix_publisher: None,
            target: "x86_64-pc-windows-msvc".into(),
            stub: Some(stub),
            maintenance: Some(helper),
            output: self.0.join("dist"),
            format: vec![Format::Setup, Format::Zip],
            dev_unsigned: policy == Trust::Development,
            signing_key: (policy != Trust::Development).then(|| self.0.join("signer")),
            release: true,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pe(marker: &str) -> Vec<u8> {
    let mut bytes = vec![0; 1024];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    let header = &mut bytes[64..];
    header[..4].copy_from_slice(b"PE\0\0");
    header[4..6].copy_from_slice(&0x8664u16.to_le_bytes());
    header[6] = 1;
    header[20] = 240;
    header[22] = 2;
    header[24..26].copy_from_slice(&0x20bu16.to_le_bytes());
    header[132] = 16;
    header[264 + 16..264 + 20].copy_from_slice(&512u32.to_le_bytes());
    header[264 + 20..264 + 24].copy_from_slice(&512u32.to_le_bytes());
    bytes[512..512 + marker.len()].copy_from_slice(marker.as_bytes());
    bytes
}

#[test]
fn signed_setup_checks_receipt_and_reuses_portable_zip() {
    let dir = Fixture::new();
    let seed = dir.0.join("signer");
    let pin = Trust::parse(&keys::generate(&seed).unwrap()).unwrap();
    assert!(keys::generate(&seed).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(seed.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    let request = dir.request(pin);
    let output = request.output.clone();
    let files = build::assemble(request).unwrap();
    assert_eq!(files.len(), 5);
    let setup = fs::read(output.join("window-lab-1.2.0-alpha.4-x64-Setup.exe")).unwrap();
    let portable = fs::read(output.join("window-lab-1.2.0-alpha.4-x64-Portable.zip")).unwrap();
    assert!(setup.windows(portable.len()).any(|w| w == portable));
    assert!(Bundle::open(Cursor::new(&setup), Trust::Development).is_err());
    let mut bundle = Bundle::open(Cursor::new(&setup), pin).unwrap();
    bundle.verify().unwrap();
    let m = bundle.manifest().clone();
    assert_eq!(m.license.as_deref(), Some("Example terms"));
    assert_eq!(m.maintenance.path, MAINTENANCE_PATH);
    assert!(m.desktop_shortcut);
    assert_eq!(m.locales, ["zh-CN", "en-US"]);
    assert_eq!(m.revision, 104);
    assert_eq!(m.files.len(), 3);
    let mut zip = zip::ZipArchive::new(Cursor::new(&portable)).unwrap();
    let mut actual = Vec::new();
    zip.by_name("window-lab.exe")
        .unwrap()
        .read_to_end(&mut actual)
        .unwrap();
    assert_eq!(actual, pe(""));
    assert!(zip.by_name(MAINTENANCE_PATH).is_err());
    assert!(build::assemble(dir.request(pin)).is_err());
}

#[test]
fn pe_security_table_does_not_shift_payload_bounds() {
    let dir = Fixture::new();
    let files = build::assemble(dir.request(Trust::Development)).unwrap();
    let mut bytes = fs::read(&files[0]).unwrap();
    let cert_offset = bytes.len() as u32;
    bytes[64 + 168..64 + 172].copy_from_slice(&cert_offset.to_le_bytes());
    bytes[64 + 172..64 + 176].copy_from_slice(&16u32.to_le_bytes());
    bytes.extend([16, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    Bundle::open(Cursor::new(&bytes), Trust::Development)
        .unwrap()
        .verify()
        .unwrap();
    bytes[64 + 172] = 32;
    assert!(Bundle::open(Cursor::new(bytes), Trust::Development).is_err());
}

#[test]
fn build_identity_mismatch_fails_before_writing() {
    let dir = Fixture::new();
    let mut request = dir.request(Trust::Development);
    let signer = dir.0.join("signer");
    let _ = keys::generate(&signer).unwrap();
    request.signing_key = Some(signer);
    request.dev_unsigned = false;
    assert!(build::assemble(request).is_err());
    assert!(
        dir.0
            .join("dist")
            .read_dir()
            .map_or(true, |mut files| files.next().is_none())
    );
}

#[test]
fn build_private_key_in_resource_tree_refuses_disclosure() {
    let dir = Fixture::new();
    let signer = dir.0.join("signer");
    let public = keys::generate(&signer).unwrap();
    fs::hard_link(signer, dir.0.join("assets/public.txt")).unwrap();
    let request = dir.request(Trust::parse(&public).unwrap());
    assert!(build::assemble(request).is_err());
    assert!(
        dir.0
            .join("dist")
            .read_dir()
            .map_or(true, |mut files| files.next().is_none())
    );
}

#[test]
fn build_unknown_fields_and_unsafe_names_are_rejected() {
    for bad in [
        PROJECT.to_owned() + "malicious_hook='run'\n",
        PROJECT.replace("assets/**", "../**"),
        PROJECT.replace("1.2.0-alpha.4", "../other"),
        PROJECT.replace("assets/**", "assets/**\", \"assets/icon.png"),
    ] {
        let dir = Fixture::new();
        let req = dir.request(Trust::Development);
        fs::write(&req.config, bad).unwrap();
        assert!(build::assemble(req).is_err());
        assert!(
            dir.0
                .join("dist")
                .read_dir()
                .map_or(true, |mut files| files.next().is_none())
        );
    }
}

#[test]
fn portable_build_omits_both_templates() {
    let dir = Fixture::new();
    let mut request = dir.request(Trust::Development);
    request.stub = None;
    request.maintenance = None;
    request.format = vec![Format::Zip];
    request.dev_unsigned = false;
    let paths = build::assemble(request).unwrap();
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0].extension().unwrap(), "zip");
}

#[cfg(unix)]
#[test]
fn resource_symlink_rejects_even_an_in_tree_target() {
    let dir = Fixture::new();
    std::os::unix::fs::symlink("icon.png", dir.0.join("assets/link")).unwrap();
    assert!(build::assemble(dir.request(Trust::Development)).is_err());
}
