//! A restricted single-disk ZIP profile. Entries appear in manifest order,
//! with no extra fields, comments, gaps, links, descriptors or encryption.
//! Parse the fixed-size records against the signed sizes before any writes.

use crate::{Error, FileSpec, Manifest, proof::encode};
use flate2::read::DeflateDecoder;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom, Write};

pub(super) struct Entry {
    pub(super) start: u64,
    pub(super) length: u64,
    pub(super) crc: Option<u32>,
    pub(super) deflate: bool,
}

pub(super) fn inspect(
    reader: &mut (impl Read + Seek),
    start: u64,
    manifest: &Manifest,
) -> Result<Vec<Entry>, Error> {
    let end = start
        .checked_add(manifest.payload_size)
        .and_then(|end| end.checked_sub(22))
        .filter(|&end| end >= start)
        .ok_or(Error::Invalid("missing end of central directory"))?;
    reader.seek(SeekFrom::Start(end))?;
    let mut eocd = [0; 22];
    reader.read_exact(&mut eocd)?;
    let count =
        u16::try_from(manifest.files.len()).map_err(|_| Error::Invalid("too many entries"))?;
    let mut central = start + u64::from(word(&eocd, 16)?);
    if &eocd[0..4] != b"PK\x05\x06"
        || word(&eocd, 4)? != 0
        || short(&eocd, 8)? != count
        || short(&eocd, 10)? != count
        || central + u64::from(word(&eocd, 12)?) != end
        || short(&eocd, 20)? != 0
    {
        return Err(Error::Invalid("unsupported ZIP directory"));
    }
    let directory = central;
    let mut entries = Vec::with_capacity(manifest.files.len());
    let mut position = start;
    for file in &manifest.files {
        reader.seek(SeekFrom::Start(central))?;
        let mut header = [0; 46];
        reader.read_exact(&mut header)?;
        if &header[0..4] != b"PK\x01\x02"
            || word(&header, 30)? != 0
            || short(&header, 34)? != 0
            || start + u64::from(word(&header, 42)?) != position
            || word(&header, 38)? & 0xf000_0410 != 0x8000_0000
        {
            return Err(Error::Invalid("ZIP entry is not a contiguous regular file"));
        }
        check_name(reader, short(&header, 28)?, file)?;
        central = reader.stream_position()?;
        let entry = local(reader, position, &header, file)?;
        position = entry.start + entry.length;
        if position > directory || central > end {
            return Err(Error::Invalid("overlapping ZIP entries"));
        }
        entries.push(entry);
    }
    if central != end || position != directory {
        return Err(Error::Invalid("unexpected ZIP data"));
    }
    Ok(entries)
}

fn local(
    reader: &mut (impl Read + Seek),
    position: u64,
    central: &[u8; 46],
    file: &FileSpec,
) -> Result<Entry, Error> {
    reader.seek(SeekFrom::Start(position))?;
    let mut local = [0; 30];
    reader.read_exact(&mut local)?;
    let method = short(&local, 8)?;
    if &local[..4] != b"PK\x03\x04"
        || local[4..28] != central[6..30]
        || short(&local, 28)? != 0
        || short(&local, 6)? & !0x800 != 0
        || !matches!(method, 0 | 8)
        || u64::from(word(&local, 22)?) != file.size
    {
        return Err(Error::Invalid("invalid local ZIP entry"));
    }
    check_name(reader, short(&local, 26)?, file)?;
    Ok(Entry {
        start: reader.stream_position()?,
        length: u64::from(word(&local, 18)?),
        crc: Some(word(&local, 14)?),
        deflate: method == 8,
    })
}

fn check_name(reader: &mut impl Read, len: u16, file: &FileSpec) -> Result<(), Error> {
    if usize::from(len) != file.path.len() {
        return Err(Error::Invalid("ZIP path length"));
    }
    let mut bytes = vec![0; usize::from(len)];
    reader.read_exact(&mut bytes)?;
    if bytes != file.path.as_bytes() {
        return Err(Error::Invalid("ZIP inventory mismatch"));
    }
    Ok(())
}

pub(super) fn number<const N: usize>(record: &[u8], index: usize) -> Result<[u8; N], Error> {
    record
        .get(index..index.saturating_add(N))
        .and_then(|b| b.try_into().ok())
        .ok_or(Error::Invalid("truncated record"))
}
pub(super) fn word(record: &[u8], index: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(number(record, index)?))
}
pub(super) fn short(record: &[u8], index: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(number(record, index)?))
}

impl Entry {
    pub(super) fn extract(
        &self,
        reader: &mut (impl Read + Seek),
        file: &FileSpec,
        writer: impl Write,
    ) -> Result<(), Error> {
        reader.seek(SeekFrom::Start(self.start))?;
        let range = reader.take(self.length);
        if self.deflate {
            let mut decoder = DeflateDecoder::new(range);
            self.copy(&mut decoder, file, writer)?;
            if decoder.total_in() != self.length {
                return Err(Error::Invalid("deflated length mismatch"));
            }
            Ok(())
        } else {
            self.copy(range, file, writer)
        }
    }

    fn copy(
        &self,
        mut reader: impl Read,
        file: &FileSpec,
        mut writer: impl Write,
    ) -> Result<(), Error> {
        let mut total = 0;
        let mut hash = Sha256::new();
        let mut crc = crc32fast::Hasher::new();
        let mut bytes = [0; 64 * 1024];
        loop {
            let len = reader.read(&mut bytes)?;
            if len == 0 {
                break;
            }
            total += len as u64;
            if total > file.size {
                return Err(Error::Invalid("expanded file exceeds declared length"));
            }
            let chunk = bytes
                .get(..len)
                .ok_or(Error::Invalid("invalid chunk length"))?;
            hash.update(chunk);
            crc.update(chunk);
            writer.write_all(chunk)?;
        }
        if total != file.size
            || self.crc.is_some_and(|expected| crc.finalize() != expected)
            || encode(&hash.finalize()) != file.sha256
        {
            return Err(Error::Verification("file content mismatch"));
        }
        Ok(())
    }
}
