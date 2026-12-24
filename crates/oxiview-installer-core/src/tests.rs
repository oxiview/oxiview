//! Offline, synthetic deployment inventories and tampered ZIPs require no filesystem.

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use std::io::Cursor;

fn fixture() -> Vec<u8> {
    development_bundle(
        Manifest::default(),
        &[("example.exe", b"code"), ("assets/中文.txt", b"hi")],
        b"helper",
    )
    .unwrap()
}

fn open(bytes: Vec<u8>) -> Result<Bundle<Cursor<Vec<u8>>>, Error> {
    Bundle::open(Cursor::new(bytes), Trust::Development)
}

#[test]
fn unsigned_bundle_roundtrip_preserves_text_and_helper() {
    let bytes = fixture();
    assert_eq!(bytes, fixture());
    let mut bundle = open(bytes).unwrap();
    bundle.verify().unwrap();
    let manifest = bundle.manifest().clone();
    for (spec, expected) in [
        (&manifest.files[0], &b"hi"[..]),
        (&manifest.files[1], &b"code"[..]),
        (&manifest.maintenance, &b"helper"[..]),
    ] {
        let mut out = Vec::new();
        bundle.extract(spec, &mut out).unwrap();
        assert_eq!(out, expected);
    }
    let mut altered = manifest.files[0].clone();
    altered.path = "other".into();
    assert!(bundle.extract(&altered, Vec::new()).is_err());
    assert!(
        bundle
            .extract(&manifest.files[0], Cursor::new(&mut [0_u8; 1][..]))
            .is_err()
    );
}

fn sign(manifest: &Manifest, key: &SigningKey) -> String {
    proof::encode(&key.sign(&manifest.canonical_bytes().unwrap()).to_bytes())
}

#[test]
fn receipt_requires_pinned_signer_and_unchanged_metadata() {
    let mut m = open(fixture()).unwrap().manifest().clone();
    let key = SigningKey::from_bytes(&[17_u8; 32]);
    let sig = sign(&m, &key);
    let pin = Trust::Signed(key.verifying_key().to_bytes());
    assert_eq!(Trust::parse(&pin.marker()).unwrap(), pin);
    assert!(Trust::parse("development").is_err());
    assert!(Trust::parse(&"00".repeat(32)).is_err());
    assert!(m.verify(&sig, pin).is_ok());
    assert!(m.verify(&sig, Trust::Development).is_err());
    assert!(m.verify("development", pin).is_err());
    assert!(
        m.verify(
            &sig,
            Trust::Signed(SigningKey::from_bytes(&[23; 32]).verifying_key().to_bytes())
        )
        .is_err()
    );
    assert!(Bundle::open(Cursor::new(fixture()), pin).is_err());
    let before = m.digest();
    m.revision += 1;
    assert_ne!(before, m.digest());
    assert!(m.verify(&sig, pin).is_err());
}

#[test]
fn envelope_truncation_and_byte_mutations_reject_before_extraction() {
    let original = fixture();
    let manifest = open(original.clone()).unwrap().manifest().clone();
    let key = SigningKey::from_bytes(&[42; 32]);
    let start = original
        .windows(4)
        .position(|bytes| bytes == b"PK\x03\x04")
        .unwrap();
    let zip = &original[start..start + manifest.payload_size as usize];
    let mut dest = Cursor::new(Vec::new());
    append_payload(
        &mut dest,
        &manifest,
        &sign(&manifest, &key),
        &b"helper"[..],
        zip,
    )
    .unwrap();
    let bytes = dest.into_inner();
    let trust = Trust::Signed(key.verifying_key().to_bytes());
    let valid = |data: &[u8]| Bundle::open(Cursor::new(data), trust).is_ok();
    assert!(valid(&bytes));
    for length in 0..bytes.len() {
        assert!(!valid(&bytes[..length]));
    }
    for i in (0..bytes.len()).step_by(47) {
        let mut corrupt = bytes.clone();
        corrupt[i] ^= 1;
        assert!(!valid(&corrupt), "accepted mutation at {i}");
    }
    let mut expanded = bytes;
    expanded.extend([0; 8]);
    assert!(!valid(&expanded));
}

#[test]
fn package_path_rejects_windows_aliases_and_traversal() {
    for invalid in [
        "",
        ".",
        "..",
        "a/../a",
        "/abs",
        "//server/share",
        "C:relative",
        "\\dir\\b",
        "x:a",
        "x/./b",
        "x//b",
        "x/",
        "hidden./name",
        "ends ",
        "COM1.log",
        "aux",
        "lPt².png",
        "NUL .zip",
        "foo/CONIN$",
        "small~1.txt",
        "x\0",
        "*.exe",
        "?",
    ] {
        assert!(validate_path(invalid).is_err(), "accepted {invalid:?}");
    }
    for valid in [
        "example.exe",
        "data/猫/β.txt",
        "icons/Small Asset.png",
        "data/auxiliary",
        "data/commit",
    ] {
        validate_path(valid).unwrap();
    }
    assert!(validate_path(&"x".repeat(256)).is_err());
}

#[test]
fn manifest_conflicting_names_and_overflow_rejected() {
    for other in [
        "EXAMPLE.EXE",
        "example.exe/child",
        "MAINTENANCE.EXE",
        "launcher.exe/file",
        "EXAMple.EXE/child",
    ] {
        assert!(
            development_bundle(
                Manifest::default(),
                &[("example.exe", b"x"), (other, b"y")],
                b"h"
            )
            .is_err()
        );
    }
    let mut m = open(fixture()).unwrap().manifest().clone();
    let initial = m.clone();
    for id in ["../../x", "A", "c:", "PRN", "demo.", ""] {
        m.id = id.to_owned();
        assert!(m.validate().is_err());
    }
    m = initial.clone();
    m.files[0].size = u64::MAX;
    assert!(m.validate().is_err());
    m = initial.clone();
    m.files[1].size = MAX_PAYLOAD_BYTES;
    assert!(m.validate().is_err());
    m = initial;
    m.scope = "machine".into();
    assert!(m.validate().is_ok());
    assert!(m.verify("development", Trust::Development).is_err());
    m.scope = "auto".into();
    assert!(m.validate().is_err());
}

fn change_zip(f: impl FnOnce(&mut Vec<u8>, &mut Manifest)) -> Vec<u8> {
    let data = fixture();
    let mut m = open(data.clone()).unwrap().manifest().clone();
    let start = data.windows(4).position(|b| b == b"PK\x03\x04").unwrap();
    let mut zip = data[start..start + m.payload_size as usize].to_vec();
    f(&mut zip, &mut m);
    m.payload_sha256 = sha256(&zip[..]).unwrap();
    let mut result = Cursor::new(Vec::new());
    append_payload(&mut result, &m, "development", &b"helper"[..], &zip[..]).unwrap();
    result.into_inner()
}

#[test]
fn archive_structural_corruption_is_rejected_even_with_matching_outer_digest() {
    let cen = |zip: &[u8]| zip.windows(4).position(|b| b == b"PK\x01\x02").unwrap();
    for field in [8, 10, 28, 30, 32, 34, 41, 42, 46] {
        let bytes = change_zip(|zip, _| {
            let index = cen(zip) + field;
            zip[index] ^= if field == 41 { 0x20 } else { 1 };
        });
        assert!(open(bytes).is_err(), "field {field}");
    }
    for field in [0, 6, 8, 14, 18, 22, 26, 28, 30] {
        assert!(open(change_zip(|zip, _| zip[field] ^= 1)).is_err());
    }
}

#[test]
fn archive_inflation_respects_original_bound() {
    let bytes = change_zip(|zip, m| {
        m.files[0].size = 1;
        zip[22] = 1;
        let pos = zip.windows(4).position(|b| b == b"PK\x01\x02").unwrap();
        zip[pos + 24] = 1;
    });
    let mut bundle = open(bytes).unwrap();
    let mut output = Vec::new();
    let spec = bundle.manifest().files[0].clone();
    assert!(bundle.extract(&spec, &mut output).is_err());
    assert!(output.len() <= 1);
}

#[test]
fn archive_helper_tampering_rejects_bundle() {
    let mut bytes = fixture();
    let start = bytes.windows(6).position(|b| b == b"helper").unwrap();
    bytes[start] ^= 1;
    assert!(open(bytes).is_err());
}

#[test]
fn template_pins_must_be_mapped_unambiguous_and_match_external_trust() {
    let mut image = vec![0; 1024];
    image[..2].copy_from_slice(b"MZ");
    image[60] = 64;
    let pe = &mut image[64..];
    pe[..4].copy_from_slice(b"PE\0\0");
    pe[4..6].copy_from_slice(&0x8664_u16.to_le_bytes());
    pe[6] = 1;
    pe[20] = 240;
    pe[22] = 2;
    pe[24..26].copy_from_slice(&0x20b_u16.to_le_bytes());
    pe[132] = 16;
    pe[280..284].copy_from_slice(&512_u32.to_le_bytes());
    pe[284..288].copy_from_slice(&512_u32.to_le_bytes());
    let marker = b"OXIVIEW-TRUST-V1:development\0";
    let accepts =
        |data: &[u8]| check_template(&mut Cursor::new(data), Trust::Development, true).is_ok();
    let mut overlay = image.clone();
    overlay.extend(marker);
    assert!(!accepts(&overlay));
    image[512..512 + marker.len()].copy_from_slice(marker);
    assert!(accepts(&image));
    let invalid = b"OXIVIEW-TRUST-V1:unconfigured\0";
    image[768..768 + invalid.len()].copy_from_slice(invalid);
    assert!(!accepts(&image));
}

#[test]
fn resource_directory_case_aliases_are_rejected_at_validation() {
    assert!(
        development_bundle(
            Manifest::default(),
            &[
                ("example.exe", b"binary"),
                ("Data/a", b"a"),
                ("data/b", b"b")
            ],
            b"h"
        )
        .is_err()
    );
}
