//! Build a native Windows Installer database with an embedded cabinet on the
//! bundler thread. The package owns its own files, shortcut names and registry
//! entries. All machine changes run through standard Windows Installer actions.

use crate::{Error, invalid, sources::Sources};
use ::msi::{CodePage, Column, Insert, LanguageId, Package, PackageType, Value, Value::Null};
use cab::{CabinetBuilder, CompressionType};
use oxiview_installer_core::Manifest;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
};
use uuid::Uuid;

// The order of values is the Windows Installer schema order for each table.
macro_rules! row {
    ($($value:expr),+ $(,)?) => { vec![$(::msi::Value::from($value)),+] };
}

mod files;
mod policy;
#[cfg(test)]
mod tests;

type Database = Package<File>;
type Rows = Vec<Vec<Value>>;

pub(super) fn export(file: File, sources: &Sources, manifest: &Manifest) -> Result<(), Error> {
    manifest.validate_portable()?;
    let product = Product::new(manifest)?;
    let mut db = Package::create(PackageType::Installer, file)?;
    product.summary(&mut db, manifest)?;
    policy::write(&mut db, &product, manifest)?;
    files::write(&mut db, &product, manifest)?;
    cabinet(&mut db, sources, manifest)?;
    db.into_inner()?.sync_all()?;
    Ok(())
}

struct Product {
    namespace: String,
    display: String,
    version: String,
    codepage: CodePage,
    language: LanguageId,
    machine: bool,
}

impl Product {
    fn new(m: &Manifest) -> Result<Self, Error> {
        // Limit one MSZIP folder to fewer than 65535 32 KiB blocks, leaving
        // headroom for compression overhead, tables and the compound document.
        if m.files.iter().map(|f| f.size).sum::<u64>() > 1 << 30 {
            return Err(invalid("MSI payload exceeds the 1 GiB limit"));
        }
        let revision =
            u32::try_from(m.revision).map_err(|_| invalid("MSI revision must fit in 32 bits"))?;
        let version = format!(
            "{}.{}.{}",
            revision >> 24,
            revision >> 16 & 255,
            revision & 65535
        );
        let display = format!("{} ({} MSI)", m.name, m.channel);
        if display.contains(['[', ']'])
            || m.publisher.contains(['[', ']'])
            || display.encode_utf16().count() > 128
        {
            return Err(invalid("invalid MSI display name or publisher"));
        }
        let codepage = [CodePage::Windows1252, CodePage::Windows936]
            .into_iter()
            .find(|cp| {
                let valid = |s: &str| cp.decode(&cp.encode(s)) == s;
                valid(&display) && valid(&m.publisher) && m.files.iter().all(|f| valid(&f.path))
            })
            .ok_or_else(|| invalid("MSI labels and paths must round-trip through one Windows code page (1252 or 936)"))?;
        let language = LanguageId::from_tag(if codepage == CodePage::Windows936 {
            "zh-CN"
        } else {
            "en-US"
        });
        Ok(Self {
            namespace: format!("oxiview-msi-v1/{}/{}/{}", m.scope, m.id, m.channel),
            display,
            version,
            codepage,
            language,
            machine: m.scope == "machine",
        })
    }

    // Domain-separated UUIDv8 identifiers let unrelated products with the
    // same file names coexist. Component IDs are stable across major upgrades.
    fn guid(&self, key: &str) -> Uuid {
        let digest = Sha256::digest(format!("{}/{key}", self.namespace));
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&digest[..16]);
        bytes[6] = bytes[6] & 0x0f | 0x80;
        bytes[8] = bytes[8] & 0x3f | 0x80;
        Uuid::from_bytes(bytes)
    }

    fn summary(&self, db: &mut Database, m: &Manifest) -> Result<(), Error> {
        // A rebuilt cabinet has new timestamps, so its PackageCode must be fresh.
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|_| invalid("secure randomness unavailable"))?;
        db.set_database_codepage(self.codepage);
        let info = db.summary_info_mut();
        info.set_codepage(self.codepage);
        info.set_arch("x64");
        info.set_languages(&[self.language]);
        info.set_uuid(uuid::Builder::from_random_bytes(random).into_uuid());
        info.set_author(m.publisher.as_str());
        info.set_subject(self.display.as_str());
        info.set_creating_application("cargo-oxiview");
        info.set_page_count(500);
        // Compressed, long filenames. Per-user packages need no elevation.
        info.set_word_count(if self.machine { 2 } else { 10 });
        info.set_doc_security(2);
        Ok(())
    }
}

fn table(db: &mut Database, name: &str, columns: Vec<Column>, rows: Rows) -> Result<(), Error> {
    db.create_table(name, columns)?;
    if !rows.is_empty() {
        db.insert_rows(Insert::into(name).rows(rows))?;
    }
    Ok(())
}

fn cabinet(db: &mut Database, sources: &Sources, m: &Manifest) -> Result<(), Error> {
    let mut builder = CabinetBuilder::new();
    let folder = builder.add_folder(CompressionType::MsZip);
    for index in 1..=m.files.len() {
        folder.add_file(format!("F{index:05}"));
    }
    let mut writer = builder.build(db.write_stream("payload.cab")?)?;
    let mut buffer = vec![0; 64 * 1024];
    for spec in &m.files {
        let source = sources
            .get(&spec.path)
            .ok_or_else(|| invalid("missing MSI input"))?;
        let mut input = File::open(source)?.take(spec.size + 1);
        let mut file = writer
            .next_file()?
            .ok_or_else(|| invalid("missing CAB entry"))?;
        let mut hash = Sha256::new();
        let mut length = 0;
        loop {
            let count = input.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
            file.write_all(&buffer[..count])?;
            length += count as u64;
        }
        if length != spec.size || format!("{:x}", hash.finalize()) != spec.sha256 {
            return Err(invalid(format!(
                "input changed during MSI build: {}",
                spec.path
            )));
        }
    }
    writer.finish()?.flush()?;
    Ok(())
}
