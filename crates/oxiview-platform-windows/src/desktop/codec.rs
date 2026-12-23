//! Conversion at the CF_UNICODETEXT boundary. The framework stores UTF-8
//! with LF endings and the clipboard uses terminated UTF-16 with CRLF.

pub(super) fn encode(text: &str) -> Result<Vec<u16>, String> {
    if text.contains('\0') {
        return Err("clipboard text contains a NUL character".into());
    }
    let mut units = Vec::with_capacity(text.len().saturating_add(1));
    let mut previous = None;
    for unit in text.encode_utf16() {
        if unit == u16::from(b'\n') && previous != Some(u16::from(b'\r')) {
            units.push(u16::from(b'\r'));
        }
        units.push(unit);
        previous = Some(unit);
    }
    units.push(0);
    Ok(units)
}

pub(super) fn decode(units: &[u16]) -> Result<String, String> {
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .ok_or("unterminated clipboard text")?;
    let text = String::from_utf16(&units[..end]).map_err(|_| "invalid UTF-16 clipboard text")?;
    Ok(text.replace("\r\n", "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_mixed_newlines_and_surrogates_round_trip() -> Result<(), String> {
        let data = encode("漢字🦀\nhello\r\n")?;
        assert_eq!(
            data,
            "漢字🦀\r\nhello\r\n\0".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(decode(&data)?, "漢字🦀\nhello\n");
        assert_eq!(decode(&encode("")?)?, "");
        Ok(())
    }

    #[test]
    fn clipboard_payload_rejects_truncation_and_ignores_allocation_padding() -> Result<(), String> {
        assert!(encode("hello\0world").is_err());
        assert!(decode(&[97, 98]).is_err());
        assert!(decode(&[0xd800, 0]).is_err());
        assert!(decode(&[0xdc00, 0]).is_err());
        assert_eq!(decode(&[97, 0, 0xd800])?, "a");
        Ok(())
    }
}
