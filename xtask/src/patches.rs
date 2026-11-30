//! Check that local Cargo overrides match the registered vendor inventories.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use super::Rules;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct PatchRule {
    package: String,
    path: String,
    upstream_version: String,
    upstream_archive_sha256: String,
    licenses: Vec<String>,
    checksums: String,
    modified: Vec<String>,
}

#[derive(Deserialize)]
struct CargoManifest {
    #[serde(default)]
    patch: PatchSources,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct PatchSources {
    #[serde(default)]
    crates_io: BTreeMap<String, toml::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Checksums {
    files: BTreeMap<String, String>,
}

fn valid_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part
                .chars()
                .any(|ch| ch.is_control() || "<>:\"\\|?*".contains(ch))
    })
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

fn version_number(number: &str) -> bool {
    !number.is_empty()
        && (number.len() == 1 || !number.starts_with('0'))
        && number.bytes().all(|byte| byte.is_ascii_digit())
}

fn version_identifiers(suffix: &str, prerelease: bool) -> bool {
    suffix.split('.').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            && (!prerelease
                || !part.bytes().all(|byte| byte.is_ascii_digit())
                || version_number(part))
    })
}

fn valid_version(version: &str) -> bool {
    let (version, build) = version
        .split_once('+')
        .map_or((version, None), |(core, suffix)| (core, Some(suffix)));
    let (core, pre) = version
        .split_once('-')
        .map_or((version, None), |(core, suffix)| (core, Some(suffix)));
    core.split('.').count() == 3
        && core
            .split('.')
            .all(|number| version_number(number) && number.parse::<u64>().is_ok())
        && pre.is_none_or(|suffix| version_identifiers(suffix, true))
        && build.is_none_or(|suffix| version_identifiers(suffix, false))
}

pub(super) fn validate_patch_rules(patches: &[PatchRule]) -> Result<(), String> {
    let mut registered = BTreeSet::new();
    for patch in patches {
        let invalid = |field| format!("layers.toml: invalid {field} for patch {:?}", patch.package);
        if !patch
            .package
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
            || !patch
                .package
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(invalid("package"));
        }
        if !valid_path(&patch.path) {
            return Err(invalid("path"));
        }
        if !valid_version(&patch.upstream_version) {
            return Err(invalid("upstream-version"));
        }
        if patch.upstream_archive_sha256.len() != 64
            || !patch
                .upstream_archive_sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(invalid("upstream-archive-sha256"));
        }
        if patch.licenses.is_empty() || !patch.licenses.iter().all(|path| valid_path(path)) {
            return Err(invalid("licenses"));
        }
        if !valid_path(&patch.checksums) {
            return Err(invalid("checksums"));
        }
        if !patch.modified.iter().all(|path| valid_path(path))
            || !patch.modified.is_sorted_by(|a, b| a < b)
        {
            return Err(invalid("modified (expected sorted, unique relative paths)"));
        }
        if !registered.insert((&patch.package, &patch.path)) {
            return Err(format!(
                "layers.toml: duplicate patch {} at {}",
                patch.package, patch.path
            ));
        }
    }
    Ok(())
}

fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    toml::from_str(&source).map_err(|error| format!("Invalid {}: {error}", path.display()))
}

pub(super) fn patch_violations(root: &Path, rules: &Rules) -> Result<Vec<String>, String> {
    let manifest: CargoManifest = read_toml(&root.join("Cargo.toml"))?;
    let mut registered: BTreeMap<_, _> = rules
        .patches
        .iter()
        .map(|rule| ((rule.package.as_str(), rule.path.as_str()), rule))
        .collect();
    let mut errors = Vec::new();
    for (name, entry) in &manifest.patch.crates_io {
        let path = entry.get("path").and_then(toml::Value::as_str);
        let remote = ["git", "registry", "registry-index"]
            .iter()
            .any(|key| entry.get(*key).is_some());
        let Some(path) = path.filter(|_| !remote) else {
            errors.push(format!(
                "patch.crates-io.{name}: expected a local path override"
            ));
            continue;
        };
        let package = match entry.get("package") {
            Some(value) => value
                .as_str()
                .ok_or_else(|| format!("patch.crates-io.{name}: expected a package name"))?,
            None => name,
        };
        if let Some(rule) = registered.remove(&(package, path)) {
            check_vendor(root, rule, &mut errors)?;
        } else {
            errors.push(format!(
                "patch.crates-io.{name}: unregistered patch {package} at {path}"
            ));
        }
    }
    for (package, path) in registered.into_keys() {
        errors.push(format!(
            "Registered patch {package} at {path} is missing from [patch.crates-io]"
        ));
    }
    errors.sort();
    Ok(errors)
}

fn check_vendor(root: &Path, rule: &PatchRule, errors: &mut Vec<String>) -> Result<(), String> {
    let vendor = symlink_free_path(root, &rule.path)?;
    let manifest = symlink_free_path(root, &rule.checksums)?;
    if !manifest.is_file() {
        return Err(format!("{}: expected a checksum file", rule.checksums));
    }
    let checksums: Checksums = read_toml(&manifest)?;
    for (path, digest) in &checksums.files {
        if !valid_path(path) || !valid_digest(digest) {
            return Err(format!(
                "{}: invalid path or SHA-256 digest for {path:?}",
                rule.checksums
            ));
        }
    }

    let files = vendor_files(&vendor, &manifest, errors)?;
    for license in &rule.licenses {
        match files.get(license) {
            None => errors.push(format!("{}/{license}: missing license file", rule.path)),
            Some(path)
                if path
                    .metadata()
                    .map_err(|err| format!("Cannot inspect {}: {err}", path.display()))?
                    .len()
                    == 0 =>
            {
                errors.push(format!("{}/{license}: empty license file", rule.path));
            }
            Some(_) => {}
        }
    }
    for path in &rule.modified {
        if checksums.files.contains_key(path) {
            errors.push(format!(
                "{}/{path}: listed in both modified and checksums",
                rule.path
            ));
        }
        if !files.contains_key(path) {
            errors.push(format!(
                "{}/{path}: missing modified vendor file",
                rule.path
            ));
        }
    }
    for (path, expected) in &checksums.files {
        if let Some(file) = files.get(path) {
            let bytes = fs::read(file)
                .map_err(|error| format!("Cannot read {}: {error}", file.display()))?;
            let actual = sha256(&bytes);
            if &actual != expected {
                errors.push(format!(
                    "{}/{path}: SHA-256 mismatch (expected {expected}, found {actual})",
                    rule.path
                ));
            }
        } else {
            errors.push(format!(
                "{}/{path}: missing checksummed upstream file",
                rule.path
            ));
        }
    }
    for path in files.keys() {
        if rule.modified.binary_search(path).is_err() && !checksums.files.contains_key(path) {
            errors.push(format!("{}/{path}: unauthorized vendor file", rule.path));
        }
    }
    Ok(())
}

fn symlink_free_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    for component in Path::new(relative).components() {
        path.push(component);
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))?;
        if metadata.is_symlink() {
            return Err(format!(
                "{}: symlinks are not allowed in vendor paths",
                path.display()
            ));
        }
    }
    Ok(path)
}

fn vendor_files(
    vendor: &Path,
    checksums: &Path,
    errors: &mut Vec<String>,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut directories = vec![(String::new(), vendor.to_path_buf())];
    let mut files = BTreeMap::new();
    while let Some((prefix, directory)) = directories.pop() {
        for entry in fs::read_dir(&directory)
            .map_err(|error| format!("Cannot list {}: {error}", directory.display()))?
        {
            let entry =
                entry.map_err(|error| format!("Cannot list {}: {error}", directory.display()))?;
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))?;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| valid_path(name)) else {
                errors.push(format!("{}: invalid vendor path", path.display()));
                continue;
            };
            let relative = format!("{prefix}{name}");
            if kind.is_dir() {
                directories.push((format!("{relative}/"), path));
            } else if kind.is_file() {
                if path != checksums {
                    files.insert(relative, path);
                }
            } else {
                errors.push(format!(
                    "{}: symlinks and special files are not allowed in vendor trees",
                    path.display()
                ));
            }
        }
    }
    Ok(files)
}

// FIPS 180-4, sections 5.1.1 and 6.2.
pub(super) fn sha256(bytes: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let (blocks, rest) = bytes.as_chunks::<64>();
    let mut tail = [0u8; 128];
    let end = if rest.len() < 56 { 64 } else { 128 };
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    tail[end - 8..end].copy_from_slice(&((bytes.len() as u64) * 8).to_be_bytes());
    for block in blocks.iter().chain(tail[..end].as_chunks::<64>().0) {
        let mut words = [0u32; 64];
        for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for i in 16..64 {
            let x = words[i - 15];
            let y = words[i - 2];
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            words[i] = words[i - 16]
                .wrapping_add(s0)
                .wrapping_add(words[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (constant, word) in K.into_iter().zip(words) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(choose)
                .wrapping_add(constant)
                .wrapping_add(word);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(majority);
            [a, b, c, d, e, f, g, h] = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
        }
        for (hash, word) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *hash = hash.wrapping_add(word);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in state {
        let _ = write!(hex, "{word:08x}");
    }
    hex
}
