//! Secret material is read from a separate bounded file. Only the public
//! pin and detached signatures ever appear in distributable artifacts.

use crate::{Error, invalid};
use ed25519_dalek::{Signer, SigningKey};
use oxiview_installer_core::Trust;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
use zeroize::Zeroizing;

pub(super) fn generate(path: &Path) -> Result<String, Error> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut seed = Zeroizing::new([0; 32]);
    getrandom::fill(seed.as_mut()).map_err(|_| invalid("secure randomness unavailable"))?;
    let mut file = options.open(path)?;
    file.write_all(seed.as_ref())?;
    file.sync_all()?;
    Ok(Trust::Signed(SigningKey::from_bytes(&seed).verifying_key().to_bytes()).marker())
}

pub(super) enum Signing {
    Signed(Box<SigningKey>),
    Development,
}

impl Signing {
    pub(super) fn load(path: Option<&Path>, development: bool) -> Result<Self, Error> {
        match (path, development) {
            (Some(path), false) => {
                let mut seed = Zeroizing::new([0_u8; 32]);
                let file = File::open(path)?;
                let mut input = file.take(65);
                let mut bytes = Zeroizing::new(Vec::with_capacity(65));
                input.read_to_end(&mut bytes)?;
                match bytes.len() {
                    32 => seed[..32].copy_from_slice(&bytes),
                    64 => {
                        for (unit, pair) in seed.iter_mut().zip(bytes.as_chunks::<2>().0) {
                            let part = std::str::from_utf8(pair)
                                .map_err(|_| invalid("invalid key encoding"))?;
                            if !part.bytes().all(|b| b.is_ascii_hexdigit()) {
                                return Err(invalid("invalid hex seed"));
                            }
                            *unit = u8::from_str_radix(part, 16)
                                .map_err(|_| invalid("invalid hex seed"))?;
                        }
                    }
                    _ => return Err(invalid("expected a 32-byte seed or 64 hexadecimal digits")),
                }
                let key = SigningKey::from_bytes(&seed);
                Ok(Self::Signed(Box::new(key)))
            }
            (None, true) => Ok(Self::Development),
            _ => Err(invalid("setup requires --signing-key or --dev-unsigned")),
        }
    }

    pub(super) fn trust(&self) -> Trust {
        match self {
            Self::Development => Trust::Development,
            Self::Signed(key) => Trust::Signed(key.verifying_key().to_bytes()),
        }
    }

    pub(super) fn proof(&self, bytes: &[u8]) -> String {
        match self {
            Self::Development => "development".into(),
            Self::Signed(key) => {
                use std::fmt::Write;
                let mut signature = String::with_capacity(128);
                for byte in key.sign(bytes).to_bytes() {
                    let _ = write!(&mut signature, "{byte:02x}");
                }
                signature
            }
        }
    }
}
