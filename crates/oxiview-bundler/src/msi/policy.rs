//! Declare native MSI registration, upgrade and rollback behavior. Execute
//! the same applicability checks during a silent installation as in the UI.

use super::{Column as C, Database, Error, Manifest, Null, Product, Rows, table};
use crate::invalid;
use sha2::{Digest, Sha256};

pub(super) fn write(db: &mut Database, product: &Product, m: &Manifest) -> Result<(), Error> {
    // Windows Installer prepares a Signature query for every AppSearch
    // locator. A raw registry value needs the schema with zero matching rows.
    table(
        db,
        "Signature",
        vec![
            C::build("Signature").primary_key().string(72),
            C::build("FileName").string(255),
            C::build("MinVersion").nullable().string(20),
            C::build("MaxVersion").nullable().string(20),
            C::build("MinSize").nullable().int32(),
            C::build("MaxSize").nullable().int32(),
            C::build("MinDate").nullable().int32(),
            C::build("MaxDate").nullable().int32(),
            C::build("Languages").nullable().string(255),
        ],
        vec![],
    )?;
    properties(db, product, m)?;
    upgrades(db, product)?;
    conditions(db, product, m)?;
    sequences(db, m.start_menu || m.desktop_shortcut)
}

fn properties(db: &mut Database, p: &Product, m: &Manifest) -> Result<(), Error> {
    // ProductCode is immutable for a release. A different payload reusing
    // that revision must trip the same-or-newer gate, not maintenance mode.
    let release = serde_json::to_vec(&(
        &p.version,
        &p.display,
        &m.version,
        &m.publisher,
        &m.files,
        &m.entrypoint,
        m.start_menu,
        m.desktop_shortcut,
    ))
    .map_err(|_| invalid("MSI identity encoding failed"))?;
    let code = p.guid(&format!("product/{:x}", Sha256::digest(release)));
    let mut rows = vec![
        row!("ProductCode", code),
        row!("UpgradeCode", p.guid("upgrade")),
        row!("Manufacturer", m.publisher.as_str()),
        row!("ProductName", p.display.as_str()),
        row!("ProductLanguage", p.language),
        row!("ProductVersion", p.version.as_str()),
        row!("INSTALLLEVEL", "1"),
        row!("ARPNOMODIFY", "1"),
        row!(
            "SecureCustomProperties",
            "OXI_OLDER;OXI_BLOCK;OXI_EXE;OXI_BUILD"
        ),
    ];
    if p.machine {
        rows.push(row!("ALLUSERS", "1"));
    }
    table(
        db,
        "Property",
        vec![
            C::build("Property").primary_key().string(72),
            C::build("Value").localizable().string(0),
        ],
        rows,
    )
}

fn upgrades(db: &mut Database, p: &Product) -> Result<(), Error> {
    let family = p.guid("upgrade");
    let version = p.version.as_str();
    // VersionMax is exclusive. The second record detects equal and newer
    // releases without ever scheduling those products for removal.
    const DETECT_INCLUSIVE: i32 = 2 | 256;
    table(
        db,
        "Upgrade",
        vec![
            C::build("UpgradeCode").primary_key().string(38),
            C::build("VersionMin").primary_key().nullable().string(20),
            C::build("VersionMax").primary_key().nullable().string(20),
            C::build("Language").primary_key().nullable().string(255),
            C::build("Attributes").primary_key().int16(),
            C::build("Remove").nullable().string(255),
            C::build("ActionProperty").string(72),
        ],
        vec![
            row!(family, Null, version, Null, 0, Null, "OXI_OLDER"),
            row!(
                family,
                version,
                Null,
                Null,
                DETECT_INCLUSIVE,
                Null,
                "OXI_BLOCK"
            ),
        ],
    )
}

fn conditions(db: &mut Database, p: &Product, m: &Manifest) -> Result<(), Error> {
    let key = format!(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\oxiview.{}!{}",
        m.id, m.channel
    );
    table(
        db,
        "RegLocator",
        vec![
            C::build("Signature_").primary_key().string(72),
            C::build("Root").int16(),
            C::build("Key").string(255),
            C::build("Name").nullable().string(255),
            C::build("Type").nullable().int16(),
        ],
        vec![
            row!(
                "ExeLocation",
                if p.machine { 2 } else { 1 },
                key,
                "InstallLocation",
                18
            ),
            row!(
                "OsBuild",
                2,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                "CurrentBuildNumber",
                18
            ),
        ],
    )?;
    table(
        db,
        "AppSearch",
        vec![
            C::build("Property").primary_key().string(72),
            C::build("Signature_").primary_key().string(72),
        ],
        vec![row!("OXI_EXE", "ExeLocation"), row!("OXI_BUILD", "OsBuild")],
    )?;
    let scope = if p.machine {
        "Installed OR ALLUSERS = 1"
    } else {
        "Installed OR NOT ALLUSERS"
    };
    table(
        db,
        "LaunchCondition",
        vec![
            C::build("Condition").primary_key().string(255),
            C::build("Description").localizable().string(255),
        ],
        vec![
            row!(scope, "Cannot override this package's installation scope."),
            row!(
                format!(
                    "Installed OR (VersionNT64 AND OXI_BUILD >= {})",
                    m.minimum_build
                ),
                "This package requires Windows 10 build 19045 or newer (x64)."
            ),
            row!(
                "Installed OR NOT OXI_BLOCK",
                "This release or a newer release is already installed."
            ),
            row!(
                "Installed OR NOT OXI_EXE",
                "Remove the current EXE installation before installing this package."
            ),
        ],
    )
}

fn sequences(db: &mut Database, shortcuts: bool) -> Result<(), Error> {
    let mut actions = vec![
        row!("FindRelatedProducts", "NOT Installed", 25),
        row!("AppSearch", Null, 50),
        row!("LaunchConditions", Null, 100),
        row!("CostInitialize", Null, 800),
        row!("FileCost", Null, 900),
        row!("CostFinalize", Null, 1000),
    ];
    let mut ui = actions.clone();
    ui.push(row!("ExecuteAction", Null, 1300));
    sequence(db, "InstallUISequence", ui)?;
    // Run major-upgrade removal inside the transaction, before generating
    // file operations. Failure restores the previously installed product.
    actions.extend([
        row!("InstallValidate", Null, 1400),
        row!("InstallInitialize", Null, 1500),
        row!("RemoveExistingProducts", "OXI_OLDER", 1510),
        row!("ProcessComponents", Null, 1600),
        row!("UnpublishFeatures", Null, 1800),
        row!("RemoveRegistryValues", Null, 2600),
        row!("RemoveFiles", Null, 3500),
        row!("RemoveFolders", Null, 3600),
        row!("CreateFolders", Null, 3700),
        row!("InstallFiles", Null, 4000),
        row!("WriteRegistryValues", Null, 5000),
        row!("RegisterUser", Null, 6000),
        row!("RegisterProduct", Null, 6100),
        row!("PublishFeatures", Null, 6300),
        row!("PublishProduct", Null, 6400),
        row!("InstallFinalize", Null, 6600),
    ]);
    if shortcuts {
        actions.extend([
            row!("RemoveShortcuts", Null, 3200),
            row!("CreateShortcuts", Null, 4500),
        ]);
    }
    sequence(db, "InstallExecuteSequence", actions)
}

fn sequence(db: &mut Database, name: &str, rows: Rows) -> Result<(), Error> {
    table(
        db,
        name,
        vec![
            C::build("Action").primary_key().string(72),
            C::build("Condition").nullable().string(255),
            C::build("Sequence").nullable().int16(),
        ],
        rows,
    )
}
