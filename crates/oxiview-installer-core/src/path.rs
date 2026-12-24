//! Portable package names use forward slashes and are always relative.
//! Directory creation and reparse-point checks belong to the filesystem adapter.

use crate::Error;

/// Checks a relative, UTF-8 package file name against the supported Windows subset.
///
/// # Errors
/// Rejects traversal, aliases, UNC or drive roots, alternate streams, device
/// names and names requiring normalization by Windows.
pub fn validate_path(path: &str) -> Result<(), Error> {
    if path.len() > 1024 || path.split('/').count() > 32 {
        return Err(Error::Invalid("path exceeds the format limit"));
    }
    for part in path.split('/') {
        if part.is_empty()
            || part.ends_with([' ', '.'])
            || part.contains(['<', '>', ':', '"', '\\', '|', '?', '*', '~'])
            || part.chars().any(char::is_control)
            || part.encode_utf16().count() > 255
            || reserved(part)
        {
            return Err(Error::Invalid("unsafe Windows file name"));
        }
    }
    Ok(())
}

fn reserved(part: &str) -> bool {
    let stem = part.split_once('.').map_or(part, |(s, _)| s);
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "AUX" | "PRN" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

pub(super) fn identity(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 96
        && part
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && part
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-_".contains(&b))
        && validate_path(part).is_ok()
}
