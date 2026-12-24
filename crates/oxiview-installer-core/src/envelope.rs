//! V1 layout: optional PE image, manifest, proof, maintenance, portable ZIP,
//! alignment, 48-byte footer, then optional Authenticode certificates.
//! The PE security directory names a file offset, independent of mapped RVAs.

use crate::{
    Error, FileSpec, MAINTENANCE_PATH, MAX_MANIFEST_BYTES, MAX_PAYLOAD_BYTES, Manifest, Trust,
    archive::{self, Entry, number, short, word},
    sha256,
};
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 16] = b"OXIVIEW-BUNDLE-1";
const FOOTER: u64 = 48;
const MAX_STUB: u64 = 128 * 1024 * 1024;

/// A verified, indexed package. Each file is independently checked while being extracted.
pub struct Bundle<R> {
    reader: R,
    manifest: Manifest,
    proof: String,
    entries: Vec<Entry>,
    helper: Entry,
}

impl<R: Read + Seek> Bundle<R> {
    /// Checks a PE installer or a bare data envelope against a separately pinned identity.
    /// The compressed payload and helper are checked before exposing the inventory.
    ///
    /// # Errors
    /// Rejects untrusted signatures, damaged contents, invalid PE ranges and unsupported ZIPs.
    pub fn open(mut reader: R, trust: Trust) -> Result<Self, Error> {
        let (end, image_end) = payload_bounds(&mut reader)?;
        let footer = end
            .checked_sub(FOOTER)
            .ok_or(Error::Invalid("missing bundle footer"))?;
        reader.seek(SeekFrom::Start(footer))?;
        let mut bytes = [0; FOOTER as usize];
        reader.read_exact(&mut bytes)?;
        let start = u64::from_le_bytes(number(&bytes, 16)?);
        let length = word(&bytes, 24)? as usize;
        let signature = word(&bytes, 28)? as usize;
        let helper_length = u64::from_le_bytes(number(&bytes, 32)?);
        let zip_length = u64::from_le_bytes(number(&bytes, 40)?);
        if &bytes[..16] != MAGIC
            || start > MAX_STUB
            || start < image_end
            || (image_end == 0 && start != 0)
            || length > MAX_MANIFEST_BYTES
            || signature > 128
            || helper_length > 64 * 1024 * 1024
            || zip_length > MAX_PAYLOAD_BYTES
            || !end.is_multiple_of(8)
        {
            return Err(Error::Invalid("invalid installer envelope"));
        }
        let helper_start = start + (length + signature) as u64;
        let zip_start = helper_start + helper_length;
        let padding = footer
            .checked_sub(zip_start + zip_length)
            .filter(|&n| n < 8)
            .ok_or(Error::Invalid("inconsistent installer sizes"))?;
        reader.seek(SeekFrom::Start(start))?;
        let mut raw = vec![0; length];
        reader.read_exact(&mut raw)?;
        let manifest: Manifest =
            serde_json::from_slice(&raw).map_err(|_| Error::Invalid("malformed manifest"))?;
        let mut encoded = vec![0; signature];
        reader.read_exact(&mut encoded)?;
        let proof =
            String::from_utf8(encoded).map_err(|_| Error::Invalid("malformed signature"))?;
        manifest.verify(&proof, trust)?;
        if raw != manifest.canonical_bytes()?
            || helper_length != manifest.maintenance.size
            || zip_length != manifest.payload_size
        {
            return Err(Error::Invalid("manifest differs from envelope"));
        }
        let helper = Entry {
            start: helper_start,
            length: helper_length,
            crc: None,
            deflate: false,
        };
        helper.extract(&mut reader, &manifest.maintenance, io::sink())?;
        if sha256(reader.by_ref().take(zip_length))? != manifest.payload_sha256 {
            return Err(Error::Verification("archive digest mismatch"));
        }
        let mut trailer = vec![0; padding as usize];
        reader.read_exact(&mut trailer)?;
        if trailer.iter().any(|&b| b != 0) {
            return Err(Error::Invalid("invalid envelope padding"));
        }
        let entries = archive::inspect(&mut reader, zip_start, &manifest)?;
        Ok(Self {
            reader,
            manifest,
            proof,
            entries,
            helper,
        })
    }

    /// Returns the validated release inventory.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Returns the detached signature to store alongside the receipt.
    pub fn proof(&self) -> String {
        self.proof.clone()
    }

    /// Streams the requested file into a staging destination. Discard on error.
    ///
    /// # Errors
    /// Rejects mismatched metadata, size or digest errors and failed reads or writes.
    pub fn extract(&mut self, file: &FileSpec, writer: impl Write) -> Result<(), Error> {
        if *file == self.manifest.maintenance {
            return self.helper.extract(&mut self.reader, file, writer);
        }
        let index = self
            .manifest
            .files
            .binary_search_by(|f| f.path.cmp(&file.path))
            .ok()
            .filter(|&i| self.manifest.files.get(i) == Some(file))
            .ok_or(Error::Invalid("unknown file"))?;
        let entry = self
            .entries
            .get(index)
            .ok_or(Error::Invalid("missing entry"))?;
        entry.extract(&mut self.reader, file, writer)
    }
    /// Fully decompresses all application files into a sink and validates them.
    ///
    /// # Errors
    /// Reports invalid compressed content, checksums or input errors.
    pub fn verify(&mut self) -> Result<(), Error> {
        self.helper
            .extract(&mut self.reader, &self.manifest.maintenance, io::sink())?;
        for (entry, file) in self.entries.iter().zip(&self.manifest.files) {
            entry.extract(&mut self.reader, file, io::sink())?;
        }
        Ok(())
    }
}

/// Writes a v1 envelope after the destination's current position. Readers
/// of the helper and ZIP must be positioned at their first bytes.
///
/// # Errors
/// Reports failed I/O, malformed metadata or inconsistent declared lengths.
pub fn append_payload(
    mut out: impl Write + Seek,
    manifest: &Manifest,
    proof: &str,
    mut maintenance: impl Read,
    mut zip: impl Read,
) -> Result<(), Error> {
    let start = out.stream_position()?;
    let raw = manifest.canonical_bytes()?;
    if start > MAX_STUB || proof.len() > 128 {
        return Err(Error::Invalid("stub or proof too large"));
    }
    out.write_all(&raw)?;
    out.write_all(proof.as_bytes())?;
    if io::copy(
        &mut maintenance.by_ref().take(manifest.maintenance.size + 1),
        &mut out,
    )? != manifest.maintenance.size
        || io::copy(&mut zip.by_ref().take(manifest.payload_size + 1), &mut out)?
            != manifest.payload_size
    {
        return Err(Error::Invalid("input size changed during packaging"));
    }
    let padding = (8 - out.stream_position()? % 8) % 8;
    for _ in 0..padding {
        out.write_all(&[0])?;
    }
    out.write_all(MAGIC)?;
    out.write_all(&start.to_le_bytes())?;
    out.write_all(&(raw.len() as u32).to_le_bytes())?;
    out.write_all(&(proof.len() as u32).to_le_bytes())?;
    out.write_all(&manifest.maintenance.size.to_le_bytes())?;
    out.write_all(&manifest.payload_size.to_le_bytes())?;
    Ok(())
}

/// Checks the executable's AMD64 machine type, PE32+ header and section ranges.
///
/// # Errors
/// Reports malformed executables, wrong targets and failed reads.
pub fn validate_executable(reader: &mut (impl Read + Seek)) -> Result<(), Error> {
    image(reader).map(drop)
}

struct Image {
    content_end: u64,
    section_end: u64,
    sections: Vec<(u64, u64)>,
    signed: bool,
}

fn image(reader: &mut (impl Read + Seek)) -> Result<Image, Error> {
    let length = reader.seek(SeekFrom::End(0))?;
    reader.rewind()?;
    let mut dos = [0; 64];
    reader.read_exact(&mut dos)?;
    if &dos[..2] != b"MZ" {
        return Err(Error::Invalid("expected a Windows executable"));
    }
    let offset = u64::from(word(&dos, 60)?);
    reader.seek(SeekFrom::Start(offset))?;
    let mut pe = [0; 176];
    reader.read_exact(&mut pe)?;
    let count = short(&pe, 6)?;
    let optional = short(&pe, 20)?;
    if &pe[..4] != b"PE\0\0"
        || offset < 64
        || short(&pe, 4)? != 0x8664
        || !(1..=96).contains(&count)
        || optional < 152
        || short(&pe, 22)? & 0x2002 != 2
        || short(&pe, 24)? != 0x20b
        || word(&pe, 132)? < 5
    {
        return Err(Error::Invalid("expected an x86_64 PE32+ executable"));
    }
    let cert = u64::from(word(&pe, 168)?);
    let size = u64::from(word(&pe, 172)?);
    let signed = cert != 0 || size != 0;
    if signed && (cert == 0 || !cert.is_multiple_of(8) || size < 8 || cert + size != length) {
        return Err(Error::Invalid("invalid PE certificate table"));
    }
    let content_end = if signed { cert } else { length };
    let table = offset + 24 + u64::from(optional);
    reader.seek(SeekFrom::Start(table))?;
    let mut section_end = table + u64::from(count) * 40;
    let mut sections = Vec::new();
    for _ in 0..count {
        let mut section = [0; 40];
        reader.read_exact(&mut section)?;
        let raw = u64::from(word(&section, 20)?);
        let size = u64::from(word(&section, 16)?);
        if size == 0 {
            continue;
        }
        if raw < section_end || raw + size > content_end {
            return Err(Error::Invalid("invalid PE section bounds"));
        }
        section_end = raw + size;
        let mapped = u64::from(word(&section, 8)?);
        // A pin in padding, an overlay or a signature never binds a loaded image.
        sections.push((raw, raw + if mapped == 0 { size } else { size.min(mapped) }));
    }
    if sections.is_empty() {
        return Err(Error::Invalid("empty PE image"));
    }
    Ok(Image {
        content_end,
        section_end,
        sections,
        signed,
    })
}

fn payload_bounds(reader: &mut (impl Read + Seek)) -> Result<(u64, u64), Error> {
    reader.rewind()?;
    let mut magic = [0; 2];
    reader.read_exact(&mut magic)?;
    if &magic == b"MZ" {
        let pe = image(reader)?;
        return Ok((pe.content_end, pe.section_end));
    }
    Ok((reader.seek(SeekFrom::End(0))?, 0))
}

/// Checks an executable's target and verifies its compiled trust marker.
/// A setup stub must be unsigned until all resources have been assembled.
///
/// # Errors
/// Rejects malformed executables, nonmatching markers or pre-signed setup stubs.
pub fn check_template(
    reader: &mut (impl Read + Seek),
    trust: Trust,
    setup: bool,
) -> Result<(), Error> {
    let pe = image(reader)?;
    if pe.signed && setup {
        return Err(Error::Invalid("sign setup only after assembly"));
    }
    if pe.content_end > MAX_STUB {
        return Err(Error::Invalid("template size"));
    }
    let pin = trust.marker();
    let mut matched = false;
    for (start, end) in pe.sections {
        reader.seek(SeekFrom::Start(start))?;
        let mut bytes = vec![0; (end - start) as usize];
        reader.read_exact(&mut bytes)?;
        matched |= match_pin(&bytes, pin.as_bytes())?;
    }
    if !matched {
        return Err(Error::Verification("installer template trust pin mismatch"));
    }
    reader.rewind()?;
    Ok(())
}

fn match_pin(bytes: &[u8], expected: &[u8]) -> Result<bool, Error> {
    const PREFIX: &[u8] = b"OXIVIEW-TRUST-V1:";
    let mut seen = false;
    for (index, _) in bytes
        .windows(PREFIX.len())
        .enumerate()
        .filter(|(_, w)| *w == PREFIX)
    {
        let rest = &bytes[index + PREFIX.len()..];
        let Some(end) = rest.iter().take(65).position(|&b| b == 0) else {
            continue;
        };
        let pin = &rest[..end];
        // An executable may also contain the parser's own prefix string.
        if pin != b"development"
            && pin != b"unconfigured"
            && !(pin.len() == 64 && pin.iter().all(u8::is_ascii_hexdigit))
        {
            continue;
        }
        if pin != expected {
            return Err(Error::Verification("conflicting template trust pin"));
        }
        seen = true;
    }
    Ok(seen)
}

/// Produces a bare unsigned package for deterministic fixture and recovery testing.
/// The named files and helper replace the supplied manifest's payload metadata.
///
/// # Errors
/// Rejects invalid manifests and unsupported ZIP input.
pub fn development_bundle(
    mut manifest: Manifest,
    files: &[(&str, &[u8])],
    maintenance: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut ordered = files.to_vec();
    ordered.sort_by_key(|entry| entry.0);
    manifest.files.clear();
    for (name, bytes) in ordered {
        crate::validate_path(name)?;
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(name, options)
            .map_err(|_| Error::Invalid("fixture ZIP entry"))?;
        zip.write_all(bytes)?;
        manifest.files.push(FileSpec {
            path: name.into(),
            size: bytes.len() as u64,
            sha256: sha256(bytes)?,
        });
    }
    let archive = zip
        .finish()
        .map_err(|_| Error::Invalid("fixture ZIP finalization"))?
        .into_inner();
    manifest.maintenance = FileSpec {
        path: MAINTENANCE_PATH.into(),
        size: maintenance.len() as u64,
        sha256: sha256(maintenance)?,
    };
    manifest.payload_size = archive.len() as u64;
    manifest.payload_sha256 = sha256(archive.as_slice())?;
    let mut envelope = Cursor::new(Vec::new());
    append_payload(
        &mut envelope,
        &manifest,
        "development",
        maintenance,
        archive.as_slice(),
    )?;
    Ok(envelope.into_inner())
}
