//! Unsigned MSIX packages for Windows desktop sideloading. The OS manages the
//! deployed application directly, so there is no setup or maintenance binary.

mod metadata;

use crate::{Error, invalid, sources::Sources};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use oxiview_installer_core::Manifest;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs::File,
    io::{Read, Write},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const BLOCK_BYTES: usize = 64 * 1024;
const BLOCK_MAP: &str = r#"<?xml version="1.0" encoding="utf-8"?><BlockMap xmlns="http://schemas.microsoft.com/appx/2010/blockmap" HashMethod="http://www.w3.org/2001/04/xmlenc#sha256">"#;
const TYPES: &str = r#"<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#;

pub(super) fn export(
    file: File,
    sources: &Sources,
    manifest: &Manifest,
    publisher: &str,
) -> Result<(), Error> {
    manifest.validate_portable()?;
    let xml = metadata::manifest(manifest, publisher)?;
    let mut package = Package {
        zip: ZipWriter::new(file),
        blocks: BLOCK_MAP.to_owned(),
        types: TYPES.to_owned(),
        buffer: vec![0; BLOCK_BYTES],
    };
    for spec in &manifest.files {
        metadata::validate_name(&spec.path)?;
        let path = sources
            .get(&spec.path)
            .ok_or_else(|| invalid("missing MSIX source file"))?;
        let digest = package.add(&spec.path, File::open(path)?, spec.size)?;
        if digest != spec.sha256 {
            return Err(invalid("MSIX source changed while packaging"));
        }
    }
    for (logo, size) in [
        ("OxiAssets/StoreLogo.png", 50),
        ("OxiAssets/Square44x44Logo.png", 44),
        ("OxiAssets/Square150x150Logo.png", 150),
    ] {
        let bytes = metadata::logo(size, manifest.accent.as_deref())?;
        package.add(logo, bytes.as_slice(), bytes.len() as u64)?;
    }
    package.add("AppxManifest.xml", xml.as_bytes(), xml.len() as u64)?;
    package.finish()
}

struct Package {
    zip: ZipWriter<File>,
    blocks: String,
    types: String,
    buffer: Vec<u8>,
}

impl Package {
    fn start(&mut self, name: &str) -> Result<(), Error> {
        self.zip
            .start_file(
                name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .map_err(|e| Error::Archive(e.to_string()))
    }

    fn declare(&mut self, name: &str) -> Result<usize, Error> {
        let part = part_name(name);
        self.start(&part)?;
        let mime = content_type(name);
        let _ = write!(
            self.types,
            r#"<Override PartName="/{part}" ContentType="{mime}"/>"#
        );
        // A seekable, stored ZIP with ASCII names and no extra fields has a
        // fixed 30-byte local header followed by the URI-encoded name.
        Ok(30 + part.len())
    }

    fn add(&mut self, name: &str, mut source: impl Read, size: u64) -> Result<String, Error> {
        let header = self.declare(name)?;
        let path = metadata::escape(&name.replace('/', "\\"));
        let _ = write!(
            self.blocks,
            r#"<File Name="{path}" Size="{size}" LfhSize="{header}">"#
        );
        let mut file_hash = Sha256::new();
        let mut remaining = size;
        while remaining != 0 {
            let count = remaining.min(BLOCK_BYTES as u64) as usize;
            let chunk = &mut self.buffer[..count];
            source.read_exact(chunk)?;
            self.zip.write_all(chunk)?;
            file_hash.update(&*chunk);
            // Stored parts omit the compressed Size attribute on every block.
            let hash = STANDARD.encode(Sha256::digest(chunk));
            let _ = write!(self.blocks, r#"<Block Hash="{hash}"/>"#);
            remaining -= count as u64;
        }
        if source.read(&mut [0])? != 0 {
            return Err(invalid("MSIX source grew while packaging"));
        }
        self.blocks.push_str("</File>");
        Ok(format!("{:x}", file_hash.finalize()))
    }

    fn finish(mut self) -> Result<(), Error> {
        // The block map does not sign itself. The signature and its content
        // type will be added together by the downstream MSIX signer.
        self.blocks.push_str("</BlockMap>");
        self.declare("AppxBlockMap.xml")?;
        self.zip.write_all(self.blocks.as_bytes())?;
        self.types.push_str("</Types>");
        self.start("[Content_Types].xml")?;
        self.zip.write_all(self.types.as_bytes())?;
        self.zip
            .finish()
            .map_err(|e| Error::Archive(e.to_string()))?
            .sync_all()?;
        Ok(())
    }
}

// OPC ZIP entries are ASCII URI paths. The block map instead names the
// corresponding unescaped Windows paths, including non-ASCII characters.
fn part_name(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._/".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn content_type(path: &str) -> &'static str {
    match path {
        "AppxManifest.xml" => "application/vnd.ms-appx.manifest+xml",
        "AppxBlockMap.xml" => "application/vnd.ms-appx.blockmap+xml",
        _ => match path
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "exe" | "dll" => "application/x-msdownload",
            "png" => "image/png",
            "xml" => "application/xml",
            "txt" => "text/plain",
            "json" => "application/json",
            _ => "application/octet-stream",
        },
    }
}

#[cfg(test)]
mod tests;
