//! Ed25519 authenticates canonical manifest bytes. Verification keys come
//! from the application template or another independent trusted source.

use crate::{Error, Manifest};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::io::Read;

/// A caller-supplied policy. No signing key from an untrusted payload is accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Require this pinned Ed25519 public key.
    Signed([u8; 32]),
    /// Accept only a package explicitly marked as unsigned development data.
    Development,
}

impl Trust {
    /// Parses an Ed25519 public key as 64 lowercase hexadecimal digits.
    ///
    /// # Errors
    /// Rejects malformed or weak public keys. Development mode requires an explicit choice.
    pub fn parse(public_hex: &str) -> Result<Self, Error> {
        let bytes = decode(public_hex)?;
        verifier(&bytes)?;
        Ok(Self::Signed(bytes))
    }
    /// Returns the public key hex or the exact development marker used in an executable.
    pub fn marker(self) -> String {
        match self {
            Self::Development => "development".to_owned(),
            Self::Signed(key) => encode(&key),
        }
    }
}

fn verifier(bytes: &[u8; 32]) -> Result<VerifyingKey, Error> {
    VerifyingKey::from_bytes(bytes)
        .ok()
        .filter(|v| !v.is_weak())
        .ok_or(Error::Verification("invalid verification key"))
}

/// Computes the lowercase SHA-256 digest from the current reader position through EOF.
///
/// # Errors
/// Reports failure to read all bytes.
pub fn sha256(mut reader: impl Read) -> Result<String, Error> {
    let mut hash = Sha256::new();
    std::io::copy(&mut reader, &mut hash)?;
    Ok(encode(&hash.finalize()))
}

pub(super) fn encode(input: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(input.len() * 2);
    for byte in input {
        let _ = write!(&mut s, "{byte:02x}");
    }
    s
}

pub(super) fn decode<const N: usize>(input: &str) -> Result<[u8; N], Error> {
    if input.len() != N * 2
        || !input.is_ascii()
        || input
            .bytes()
            .any(|b| !b.is_ascii_hexdigit() || b.is_ascii_uppercase())
    {
        return Err(Error::Invalid("expected lowercase hex"));
    }
    let mut bytes = [0; N];
    for (byte, pair) in bytes.iter_mut().zip(input.as_bytes().as_chunks::<2>().0) {
        let digits = std::str::from_utf8(pair).map_err(|_| Error::Invalid("invalid hex"))?;
        *byte = u8::from_str_radix(digits, 16).map_err(|_| Error::Invalid("invalid hex"))?;
    }
    Ok(bytes)
}

impl Manifest {
    /// Authenticates a receipt or package manifest against an external trust policy.
    ///
    /// # Errors
    /// Rejects invalid fields, unsigned production data, or an invalid signature.
    pub fn verify(&self, proof: &str, trust: Trust) -> Result<(), Error> {
        let bytes = self.canonical_bytes()?;
        match trust {
            Trust::Signed(key) => verifier(&key)?
                .verify_strict(&bytes, &Signature::from_bytes(&decode(proof)?))
                .map_err(|_| Error::Verification("manifest signature")),
            Trust::Development if proof == "development" && self.scope == "user" => Ok(()),
            Trust::Development => Err(Error::Verification("expected unsigned development package")),
        }
    }
    /// Canonical manifest identity, including the payload, resources and installation options.
    /// Returns an empty identity for invalid records, which must fail validation before use.
    pub fn digest(&self) -> String {
        self.canonical_bytes()
            .map(|v| encode(&Sha256::digest(v)))
            .unwrap_or_default()
    }
}
