//! Read the ZIP back to verify MSIX footprint files against actual offsets,
//! payload bytes and generated resources without a Windows SDK.

use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};
use zip::ZipArchive;

struct Fixture {
    dir: PathBuf,
    sources: Sources,
    app: Manifest,
}

impl Fixture {
    fn new() -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("oxiview-msix-{:016x}", getrandom::u64().unwrap()));
        fs::create_dir_all(&dir).unwrap();
        let mut sources = Sources::new();
        let mut app = Manifest {
            name: "Tea & Coffee".into(),
            locales: vec!["zh-CN".into(), "en-US".into()],
            ..Manifest::default()
        };
        for (name, bytes) in [
            ("assets/中文 & tea.txt", vec![12; 65539]),
            ("empty", vec![]),
            ("example.exe", b"MZ".to_vec()),
        ] {
            let source = dir.join(sources.len().to_string());
            fs::write(&source, bytes).unwrap();
            app.files
                .push(crate::sources::describe(name, &source, None).unwrap());
            sources.insert(name.into(), source);
        }
        Self { dir, sources, app }
    }

    fn package(&self) -> Result<Vec<u8>, Error> {
        let path = self.dir.join("product.msix");
        export(
            File::create(&path)?,
            &self.sources,
            &self.app,
            "CN=Tea & Coffee, O=Example",
        )?;
        Ok(fs::read(path)?)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn read_xml(zip: &mut ZipArchive<std::io::Cursor<Vec<u8>>>, name: &str) -> String {
    let mut xml = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

#[test]
fn archive_unicode_payload_matches_block_map_and_part_uris() {
    let fixture = Fixture::new();
    let bytes = fixture.package().unwrap();
    assert_eq!(bytes, fixture.package().unwrap());
    let mut zip = ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let map = read_xml(&mut zip, "AppxBlockMap.xml");
    let types = read_xml(&mut zip, "[Content_Types].xml");
    assert_eq!(zip.len(), 9);
    assert_eq!(map.matches("<File ").count(), 7);
    assert_eq!(types.matches("<Override ").count(), 8);
    assert!(types.contains("application/vnd.ms-appx.blockmap+xml"));
    assert!(!map.contains("AppxBlockMap.xml"));
    assert!(!map.contains("[Content_Types].xml"));
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        assert_eq!(file.compression(), CompressionMethod::Stored);
        let entry = file.name().unwrap().into_owned();
        if entry == "[Content_Types].xml" {
            continue;
        }
        assert!(types.contains(&format!(r#"PartName="/{entry}""#)));
        if entry == "AppxBlockMap.xml" {
            continue;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        let header = file.data_start().unwrap() - file.header_start();
        let name = match entry.as_ref() {
            "assets/%E4%B8%AD%E6%96%87%20%26%20tea.txt" => {
                assert_eq!(data, vec![12; 65539]);
                r"assets\中文 &amp; tea.txt".to_owned()
            }
            path => path.replace('/', "\\"),
        };
        let blocks: String = data
            .chunks(65536)
            .map(|chunk| {
                format!(
                    r#"<Block Hash="{}"/>"#,
                    STANDARD.encode(Sha256::digest(chunk))
                )
            })
            .collect();
        let expected = format!(
            r#"<File Name="{name}" Size="{}" LfhSize="{header}">{blocks}</File>"#,
            data.len()
        );
        assert!(map.contains(&expected), "{expected}");
    }
}

#[test]
fn manifest_classic_app_uses_escaped_labels_and_real_png_resources() {
    let fixture = Fixture::new();
    let mut zip = ZipArchive::new(std::io::Cursor::new(fixture.package().unwrap())).unwrap();
    let xml = read_xml(&mut zip, "AppxManifest.xml");
    assert!(xml.contains(r#"ProcessorArchitecture="x64""#));
    assert!(xml.contains(r#"Executable="example.exe" EntryPoint="Windows.FullTrustApplication""#));
    assert!(xml.contains(r#"<rescap:Capability Name="runFullTrust"/>"#));
    assert!(xml.contains(r#"Publisher="CN=Tea &amp; Coffee, O=Example""#));
    assert!(xml.contains(r#"DisplayName="Tea &amp; Coffee""#));
    assert!(xml.contains(r#"<Resource Language="zh-CN"/><Resource Language="en-US"/>"#));
    for (name, size) in [
        ("StoreLogo", 50),
        ("Square44x44Logo", 44),
        ("Square150x150Logo", 150),
    ] {
        assert!(xml.contains(&format!(r"OxiAssets\{name}.png")));
        let mut bytes = Vec::new();
        zip.by_name(&format!("OxiAssets/{name}.png"))
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        assert_eq!(reader.info().size(), (size, size));
    }
}

#[test]
fn versions_revision_carry_preserves_identity_and_prevents_wrap() {
    let mut app = Manifest::default();
    let mut identity = String::new();
    for (revision, expected) in [
        (1, "1.0.1.0"),
        (65535, "1.0.65535.0"),
        (65536, "1.1.0.0"),
        (1 << 32, "2.0.0.0"),
        ((65535 << 32) - 1, "65535.65535.65535.0"),
    ] {
        app.revision = revision;
        let xml = metadata::manifest(&app, "CN=Studio").unwrap();
        let id = xml
            .split(r#"<Identity Name=""#)
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert_eq!(id.len(), 44);
        assert!(id.starts_with("Oxi."));
        assert!(xml.contains(&format!(r#"Version="{expected}""#)));
        if identity.is_empty() {
            identity = id.to_owned();
        }
        assert_eq!(identity, id);
    }
    app.channel = "preview".into();
    assert!(
        !metadata::manifest(&app, "CN=Studio")
            .unwrap()
            .contains(&identity)
    );
    app.revision = 65535 << 32;
    assert!(metadata::manifest(&app, "CN=Studio").is_err());
}

#[test]
fn export_invalid_footprints_subject_or_mutated_source_fails() {
    for path in [
        "AppXManifest.xml",
        "AppxSignature.p7x",
        "OxiAssets/other",
        "VFS/system.dll",
        "AppxMetadata/x",
        "folder/xn--name",
        "[Content_Types].xml",
    ] {
        assert!(metadata::validate_name(path).is_err(), "{path}");
    }
    let fixture = Fixture::new();
    for publisher in ["", "Studio", "CN=", "CN=Studio\n"] {
        assert!(metadata::manifest(&fixture.app, publisher).is_err());
    }
    for changed in ["EX", "X", "MZ extra"] {
        fs::write(&fixture.sources["example.exe"], changed).unwrap();
        assert!(fixture.package().is_err());
    }
}
