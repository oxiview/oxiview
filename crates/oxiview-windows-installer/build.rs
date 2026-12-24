//! Bind the release public key at compile time, including for packaged binaries.

use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-env-changed=OXIVIEW_INSTALLER_PUBLIC_KEY");
    println!("cargo:rerun-if-changed=build.rs");
    let dev = env::var_os("CARGO_FEATURE_DEV_UNSIGNED").is_some();
    let key = match env::var("OXIVIEW_INSTALLER_PUBLIC_KEY") {
        Ok(key) if key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()) => {
            key.to_ascii_lowercase()
        }
        Err(env::VarError::NotPresent) if dev => "development".into(),
        Err(env::VarError::NotPresent) => "unconfigured".into(),
        _ => return Err(io::Error::other("expected a 64-digit public key")),
    };
    let out =
        PathBuf::from(env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("missing OUT_DIR"))?);
    fs::write(out.join("trust.txt"), format!("OXIVIEW-TRUST-V1:{key}\0"))?;
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker' uiAccess='false'");
    }
    Ok(())
}
