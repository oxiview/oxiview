//! Round-trip native installer tables and cabinet data without invoking Windows.

use super::*;
use crate::{output::Output, sources};
use ::msi::{Row, Select};
use cab::Cabinet;
use std::{fs, path::PathBuf};

struct Fixture {
    root: PathBuf,
    files: Sources,
    manifest: Manifest,
}

impl Fixture {
    fn new() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("msi-{:016x}", getrandom::u64().unwrap()));
        fs::create_dir_all(&root).unwrap();
        let mut manifest = Manifest {
            desktop_shortcut: true,
            ..Manifest::default()
        };
        let mut files = Sources::new();
        for (name, data) in [
            ("assets/data/中文.txt", "一二三".as_bytes().to_vec()),
            ("example.exe", vec![0x5a; 80 * 1024]),
        ] {
            let path = root.join(format!("input-{}", files.len()));
            fs::write(&path, data).unwrap();
            manifest
                .files
                .push(sources::describe(name, &path, None).unwrap());
            files.insert(name.to_owned(), path);
        }
        Self {
            root,
            files,
            manifest,
        }
    }

    fn package(&self) -> Result<Output, Error> {
        let (staged, file) = Output::create(&self.root, "test.msi")?;
        export(file, &self.files, &self.manifest)?;
        Ok(staged)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn rows(db: &mut Database, name: &str) -> Vec<Row> {
    db.select_rows(Select::table(name)).unwrap().collect()
}

fn properties(db: &mut Database) -> std::collections::BTreeMap<String, String> {
    rows(db, "Property")
        .into_iter()
        .map(|row| {
            (
                row["Property"].as_str().unwrap().to_owned(),
                row["Value"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn embedded_cabinet_matches_every_named_file_and_shortcut() {
    let fixture = Fixture::new();
    let staged = fixture.package().unwrap();
    let mut db = Package::open(staged.open().unwrap()).unwrap();
    assert_eq!(db.summary_info().arch(), Some("x64"));
    assert_eq!(db.summary_info().word_count(), Some(10));
    assert_eq!(db.database_codepage(), CodePage::Windows936);
    assert!(!properties(&mut db).contains_key("ALLUSERS"));
    assert!(!db.has_table("CustomAction"));
    assert!(rows(&mut db, "Signature").is_empty());
    assert_eq!(rows(&mut db, "Shortcut").len(), 2);
    let inventory = rows(&mut db, "File");
    assert_eq!(inventory.len(), 2);
    assert_eq!(
        rows(&mut db, "Media")[0]["Cabinet"],
        Value::from("#payload.cab")
    );
    let mut cabinet = Cabinet::new(db.read_stream("payload.cab").unwrap()).unwrap();
    for (file, (path, source)) in inventory.iter().zip(&fixture.files) {
        let name = file["FileName"]
            .as_str()
            .unwrap()
            .split_once('|')
            .unwrap()
            .1;
        assert!(path.ends_with(name));
        let mut content = vec![];
        cabinet
            .read_file(file["File"].as_str().unwrap())
            .unwrap()
            .read_to_end(&mut content)
            .unwrap();
        assert_eq!(content, fs::read(source).unwrap());
    }
}

#[test]
fn upgrades_change_product_and_package_but_preserve_component_identity() {
    let mut fixture = Fixture::new();
    fixture.manifest.revision = 65535;
    let old = fixture.package().unwrap();
    let mut a = Package::open(old.open().unwrap()).unwrap();
    fixture.manifest.revision += 1;
    let new = fixture.package().unwrap();
    let mut b = Package::open(new.open().unwrap()).unwrap();
    let props_a = properties(&mut a);
    let props_b = properties(&mut b);
    assert_ne!(a.summary_info().uuid(), b.summary_info().uuid());
    assert_eq!(props_a["ProductVersion"], "0.0.65535");
    assert_eq!(props_b["ProductVersion"], "0.1.0");
    assert_eq!(props_a["UpgradeCode"], props_b["UpgradeCode"]);
    assert_ne!(props_a["ProductCode"], props_b["ProductCode"]);
    assert_eq!(
        rows(&mut a, "Component")[0]["ComponentId"],
        rows(&mut b, "Component")[0]["ComponentId"]
    );
    let upgrades = rows(&mut b, "Upgrade");
    assert!(
        upgrades
            .iter()
            .any(|r| r["VersionMin"] == Value::from("0.1.0") && r["Attributes"] == Value::Int(258))
    );
    assert!(
        upgrades
            .iter()
            .any(|r| r["VersionMax"] == Value::from("0.1.0") && r["Attributes"] == Value::Int(0))
    );
    let actions = rows(&mut b, "InstallExecuteSequence");
    for name in [
        "InstallFiles",
        "RemoveFiles",
        "RemoveExistingProducts",
        "RemoveRegistryValues",
        "RemoveShortcuts",
        "RegisterProduct",
    ] {
        assert!(actions.iter().any(|r| r["Action"] == Value::from(name)));
    }
}

#[test]
fn machine_and_other_channels_have_independent_families() {
    let mut fixture = Fixture::new();
    let family = Product::new(&fixture.manifest).unwrap().guid("upgrade");
    fixture.manifest.scope = "machine".into();
    fixture.manifest.start_menu = false;
    fixture.manifest.desktop_shortcut = false;
    let machine = fixture.package().unwrap();
    let mut db = Package::open(machine.open().unwrap()).unwrap();
    let props = properties(&mut db);
    assert_ne!(
        Value::from(family),
        Value::from(props["UpgradeCode"].as_str())
    );
    assert_eq!(props["ALLUSERS"], "1");
    assert_eq!(db.summary_info().word_count(), Some(2));
    assert!(!db.has_table("Shortcut"));
    assert_eq!(rows(&mut db, "Registry")[0]["Root"], Value::Int(2));
    assert!(
        rows(&mut db, "RegLocator")
            .iter()
            .all(|r| r["Root"] == Value::Int(2))
    );
    assert!(
        rows(&mut db, "Directory")
            .iter()
            .any(|row| row["Directory"] == Value::from("ProgramFiles64Folder"))
    );
    fixture.manifest.scope = "user".into();
    fixture.manifest.channel = "beta".into();
    assert_ne!(
        family,
        Product::new(&fixture.manifest).unwrap().guid("upgrade")
    );
}

#[test]
fn rejects_lossy_names_unrepresentable_revisions_and_modified_input() {
    let mut fixture = Fixture::new();
    fixture.manifest.revision = u64::from(u32::MAX) + 1;
    assert!(fixture.package().is_err());
    fixture.manifest.revision = 1;
    fixture.manifest.name = "Example 🚀".to_owned();
    assert!(fixture.package().is_err());
    fixture.manifest.name = "Example".to_owned();
    fs::write(&fixture.files["example.exe"], vec![1; 80 * 1024]).unwrap();
    assert!(fixture.package().is_err());
}
