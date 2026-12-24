//! Resolve allowlisted relative resources without walking links. The root
//! follows the selected configuration file, not the process working directory.

use crate::{Error, invalid};
use oxiview_installer_core::{
    FileSpec, MAX_FILES, MAX_PAYLOAD_BYTES, sha256, validate_executable, validate_path,
};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
};

pub(super) type Sources = BTreeMap<String, PathBuf>;

pub(super) fn collect(
    root: &Path,
    patterns: &[String],
    binary: &Path,
    entrypoint: &str,
) -> Result<Sources, Error> {
    let mut files = BTreeMap::new();
    validate_executable(&mut File::open(binary)?)?;
    files.insert(entrypoint.to_owned(), binary.to_owned());
    for pattern in patterns {
        if let Some(dir) = pattern.strip_suffix("/**") {
            let path = resource(root, dir)?;
            walk(dir, &path, &mut files)?;
        } else {
            let path = resource(root, pattern)?;
            insert(pattern, &path, &mut files)?;
        }
    }
    Ok(files)
}

pub(super) fn resource(root: &Path, name: &str) -> Result<PathBuf, Error> {
    validate_path(name)?;
    let mut path = root.to_owned();
    for part in name.split('/') {
        path.push(part);
        check(&path)?;
    }
    Ok(path)
}

pub(super) fn exclude_key(path: &Path, key: Option<&Path>) -> Result<(), Error> {
    if let Some(key) = key
        && same_file::is_same_file(path, key)?
    {
        return Err(invalid(
            "private signing key cannot be included as a resource",
        ));
    }
    Ok(())
}

fn walk(name: &str, path: &Path, files: &mut Sources) -> Result<(), Error> {
    for child in fs::read_dir(path)? {
        let child = child?;
        let segment = child
            .file_name()
            .into_string()
            .map_err(|_| invalid("resource name is not UTF-8"))?;
        let relative = format!("{name}/{segment}");
        validate_path(&relative)?;
        let entry = child.path();
        if check(&entry)?.is_dir() {
            walk(&relative, &entry, files)?;
        } else {
            insert(&relative, &entry, files)?;
        }
    }
    Ok(())
}

fn insert(name: &str, path: &Path, files: &mut Sources) -> Result<(), Error> {
    if files.len() >= MAX_FILES || files.insert(name.to_owned(), path.to_owned()).is_some() {
        return Err(invalid("duplicate resource or too many files"));
    }
    Ok(())
}

fn check(path: &Path) -> Result<fs::Metadata, Error> {
    let meta = path.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return Err(invalid("reparse points are forbidden"));
        }
    }
    if !meta.is_dir() && !meta.is_file() {
        return Err(invalid("only regular files and folders can be packaged"));
    }
    Ok(meta)
}

pub(super) fn describe(name: &str, path: &Path, key: Option<&Path>) -> Result<FileSpec, Error> {
    exclude_key(path, key)?;
    let meta = check(path)?;
    if !meta.is_file() || meta.len() > MAX_PAYLOAD_BYTES {
        return Err(invalid("expected a regular file within the size limit"));
    }
    Ok(FileSpec {
        path: name.to_owned(),
        size: meta.len(),
        sha256: sha256(File::open(path)?)?,
    })
}
