//! Map the validated inventory to a single MSI feature. Each application file
//! is an independent component with a stable key path and one CAB member.

use super::{Column as C, Database, Error, Manifest, Null, Product, Rows, table};
use crate::invalid;
use oxiview_installer_core::validate_path;
use std::collections::BTreeMap;

pub(super) fn write(db: &mut Database, product: &Product, m: &Manifest) -> Result<(), Error> {
    let mut layout = Layout::new(product, m);
    for (offset, file) in m.files.iter().enumerate() {
        let index = i32::try_from(offset + 1).map_err(|_| invalid("too many MSI files"))?;
        layout.add(product, m, &file.path, file.size, index)?;
    }
    layout.write(db)?;
    feature(db, m.files.len())
}

struct Layout {
    paths: BTreeMap<String, String>,
    directories: Rows,
    components: Rows,
    registry: Rows,
    files: Rows,
    features: Rows,
    shortcuts: Rows,
}

impl Layout {
    fn new(product: &Product, m: &Manifest) -> Self {
        let base = if product.machine {
            "ProgramFiles64Folder"
        } else {
            "LocalAppDataFolder"
        };
        let mut directories = vec![
            row!("TARGETDIR", Null, "SourceDir"),
            row!(base, "TARGETDIR", "."),
            row!("oxiRoot", base, "OXI~0001|oxiview.msi"),
            row!("oxiProduct", "oxiRoot", format!("ID~00001|{}", m.id)),
            row!(
                "oxiInstall",
                "oxiProduct",
                format!("CH~00001|{}", m.channel)
            ),
        ];
        if m.start_menu {
            directories.push(row!("ProgramMenuFolder", "TARGETDIR", "."));
        }
        if m.desktop_shortcut {
            directories.push(row!("DesktopFolder", "TARGETDIR", "."));
        }
        Self {
            paths: BTreeMap::new(),
            directories,
            components: vec![],
            registry: vec![],
            files: vec![],
            features: vec![],
            shortcuts: vec![],
        }
    }

    fn directory(&mut self, path: &str) -> String {
        let mut parent = "oxiInstall".to_owned();
        let mut prefix = String::new();
        for segment in path.split('/').filter(|s| !s.is_empty()) {
            prefix.push('/');
            prefix.push_str(segment);
            let index = self.paths.len() + 1;
            let id = self.paths.entry(prefix.clone()).or_insert_with(|| {
                let key = format!("dir{index:05}");
                self.directories.push(row!(
                    key.as_str(),
                    parent.as_str(),
                    format!("D~{index:05}|{segment}")
                ));
                key
            });
            parent.clone_from(id);
        }
        parent
    }

    fn add(
        &mut self,
        p: &Product,
        m: &Manifest,
        path: &str,
        size: u64,
        index: i32,
    ) -> Result<(), Error> {
        if path.contains(['[', ']']) || path.split('/').any(|s| s.starts_with(' ')) {
            return Err(invalid("ambiguous MSI filename"));
        }
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let directory = self.directory(folder);
        // Keep below the MSI writer's 16-bit string pool limit, including
        // GUIDs, names, private properties, registry rows and short aliases.
        if self.paths.len() + m.files.len() > 4096 {
            return Err(invalid(
                "MSI supports at most 4096 files and directories combined",
            ));
        }
        let file = format!("F{index:05}");
        let component = format!("C{index:05}");
        let registry = format!("R{index:05}");
        let guid = p.guid(&format!("component/{}", path.to_uppercase()));
        let entry = path == m.entrypoint;
        let size = i32::try_from(size).map_err(|_| invalid("MSI file too large"))?;
        self.files.push(row!(
            file.as_str(),
            component.as_str(),
            format!("F~{index:05}.BIN|{name}"),
            size,
            Null,
            Null,
            16384 | 512,
            index
        ));
        // Profile resources must be keyed by HKCU (ICE38). Machine files
        // under Program Files use the actual file as the repair key path.
        let (attributes, key) = if p.machine {
            (256, file.as_str())
        } else {
            (260, registry.as_str())
        };
        self.components.push(row!(
            component.as_str(),
            guid,
            directory.as_str(),
            attributes,
            Null,
            key
        ));
        self.features.push(row!("Main", component.as_str()));
        if entry || !p.machine {
            let key = format!(r"Software\oxiview\MSI\{}\{}", m.id, m.channel);
            let name = if entry {
                "InstallLocation".to_owned()
            } else {
                guid.to_string()
            };
            let value = if entry {
                "[oxiInstall]".to_owned()
            } else {
                format!("[#{file}]")
            };
            self.registry.push(row!(
                registry,
                if p.machine { 2 } else { 1 },
                key,
                name,
                value,
                component.as_str()
            ));
        }
        if entry && (m.start_menu || m.desktop_shortcut) {
            self.links(p, m, &component, &file, &directory)?;
        }
        Ok(())
    }

    fn links(
        &mut self,
        p: &Product,
        m: &Manifest,
        component: &str,
        file: &str,
        dir: &str,
    ) -> Result<(), Error> {
        let suffix = p.guid("shortcut").simple().to_string();
        let title = format!("{} {}", p.display, &suffix[..10]);
        validate_path(&title)?;
        if title.contains('/') {
            return Err(invalid("invalid MSI shortcut name"));
        }
        let name = format!("S~{}|{title}", &suffix[..6]);
        for (enabled, key, location) in [
            (m.start_menu, "MenuLink", "ProgramMenuFolder"),
            (m.desktop_shortcut, "DesktopLink", "DesktopFolder"),
        ] {
            if enabled {
                self.shortcuts.push(row!(
                    key,
                    location,
                    name.as_str(),
                    component,
                    format!("[#{file}]"),
                    Null,
                    Null,
                    Null,
                    Null,
                    Null,
                    1,
                    dir
                ));
            }
        }
        Ok(())
    }

    fn write(self, db: &mut Database) -> Result<(), Error> {
        table(
            db,
            "Directory",
            vec![
                C::build("Directory").primary_key().string(72),
                C::build("Directory_Parent").nullable().string(72),
                C::build("DefaultDir").localizable().string(255),
            ],
            self.directories,
        )?;
        table(
            db,
            "Component",
            vec![
                C::build("Component").primary_key().string(72),
                C::build("ComponentId").nullable().string(38),
                C::build("Directory_").string(72),
                C::build("Attributes").int16(),
                C::build("Condition").nullable().string(255),
                C::build("KeyPath").nullable().string(72),
            ],
            self.components,
        )?;
        table(
            db,
            "Registry",
            vec![
                C::build("Registry").primary_key().string(72),
                C::build("Root").int16(),
                C::build("Key").localizable().string(255),
                C::build("Name").nullable().localizable().string(255),
                C::build("Value").nullable().localizable().string(0),
                C::build("Component_").string(72),
            ],
            self.registry,
        )?;
        table(
            db,
            "File",
            vec![
                C::build("File").primary_key().string(72),
                C::build("Component_").string(72),
                C::build("FileName").localizable().string(255),
                C::build("FileSize").int32(),
                C::build("Version").nullable().string(72),
                C::build("Language").nullable().string(20),
                C::build("Attributes").nullable().int16(),
                C::build("Sequence").int16(),
            ],
            self.files,
        )?;
        table(
            db,
            "FeatureComponents",
            vec![
                C::build("Feature_").primary_key().string(38),
                C::build("Component_").primary_key().string(72),
            ],
            self.features,
        )?;
        if !self.shortcuts.is_empty() {
            shortcuts(db, self.shortcuts)?;
        }
        Ok(())
    }
}

fn feature(db: &mut Database, count: usize) -> Result<(), Error> {
    table(
        db,
        "Feature",
        vec![
            C::build("Feature").primary_key().string(38),
            C::build("Feature_Parent").nullable().string(38),
            C::build("Title").nullable().localizable().string(64),
            C::build("Description").nullable().localizable().string(255),
            C::build("Display").nullable().int16(),
            C::build("Level").int16(),
            C::build("Directory_").nullable().string(72),
            C::build("Attributes").int16(),
        ],
        vec![row!(
            "Main",
            Null,
            "Application",
            Null,
            1,
            1,
            "oxiInstall",
            0
        )],
    )?;
    let last = i32::try_from(count).map_err(|_| invalid("too many MSI files"))?;
    table(
        db,
        "Media",
        vec![
            C::build("DiskId").primary_key().int16(),
            C::build("LastSequence").int16(),
            C::build("DiskPrompt").nullable().localizable().string(64),
            C::build("Cabinet").nullable().string(255),
            C::build("VolumeLabel").nullable().string(32),
            C::build("Source").nullable().string(72),
        ],
        vec![row!(1, last, Null, "#payload.cab", Null, Null)],
    )
}

fn shortcuts(db: &mut Database, rows: Rows) -> Result<(), Error> {
    table(
        db,
        "Shortcut",
        vec![
            C::build("Shortcut").primary_key().string(72),
            C::build("Directory_").string(72),
            C::build("Name").localizable().string(128),
            C::build("Component_").string(72),
            C::build("Target").string(72),
            C::build("Arguments").nullable().string(255),
            C::build("Description").nullable().localizable().string(255),
            C::build("Hotkey").nullable().int16(),
            C::build("Icon_").nullable().string(72),
            C::build("IconIndex").nullable().int16(),
            C::build("ShowCmd").nullable().int16(),
            C::build("WkDir").nullable().string(72),
        ],
        rows,
    )
}
