//! Immutable deployment policy shared by the setup and maintenance binaries.
//! Only an explicit development build can consume unsigned input.

use crate::Error;
use oxiview_installer_core::Trust;

/// Returns the build-time verification policy. Runtime arguments cannot change it.
///
/// # Errors
/// Returns an error for unconfigured, ambiguous or invalid verification keys.
pub fn trust() -> Result<Trust, Error> {
    // The bundler checks this same tagged constant in both PE templates.
    let binding = std::hint::black_box(include_str!(concat!(env!("OUT_DIR"), "/trust.txt")));
    let Some(key) = binding
        .strip_prefix("OXIVIEW-TRUST-V1:")
        .and_then(|s| s.strip_suffix('\0'))
    else {
        return Err(Error::System("invalid template identity".into()));
    };
    if cfg!(feature = "dev-unsigned") && key == "development" {
        return Ok(Trust::Development);
    }
    Trust::parse(key).map_err(|_| Error::System("build with OXIVIEW_INSTALLER_PUBLIC_KEY, or explicitly enable dev-unsigned for local tests".into()))
}
