//! Only the installed, verified helper and the running signed setup image
//! can request elevation. No destination, file path or program is accepted
//! across that boundary. The child verifies its own package independently.

use crate::{
    Error, InstallMode, InstallOptions, Outcome, Progress, install, install_root, system, trust,
};
use oxiview_installer_core::{Bundle, Manifest, Trust};
use std::{
    fs::File,
    io::{Read, Seek},
};

const FLAG: &str = "--oxiview-machine";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    User,
    Machine,
}
impl Scope {
    pub(crate) fn of(m: &Manifest) -> Result<Self, Error> {
        match m.scope.as_str() {
            "user" => Ok(Self::User),
            "machine" => Ok(Self::Machine),
            _ => Err(Error::Conflict("unrecognized installation scope")),
        }
    }
    pub(crate) fn require_signature(self, policy: Trust) -> Result<(), Error> {
        if self == Self::Machine && !matches!(policy, Trust::Signed(_)) {
            return Err(Error::Conflict(
                "all-users installation requires a pinned signing key",
            ));
        }
        Ok(())
    }
}

struct Request {
    digest: String,
    mode: InstallMode,
    options: InstallOptions,
}

impl Request {
    fn encode(&self) -> String {
        let mode = match self.mode {
            InstallMode::Install => "install",
            InstallMode::Repair => "repair",
        };
        let mask = u8::from(self.options.start_menu) + 2 * u8::from(self.options.desktop_shortcut);
        format!("{FLAG} {} {mode} {mask}", self.digest)
    }
    fn parse(args: &[String]) -> Result<Self, Error> {
        let [flag, digest, mode, mask] = args else {
            return Err(Error::Usage);
        };
        if flag != FLAG
            || digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(Error::Usage);
        }
        let mode = match mode.as_str() {
            "install" => InstallMode::Install,
            "repair" => InstallMode::Repair,
            _ => return Err(Error::Usage),
        };
        if !matches!(mask.as_str(), "0" | "1" | "2" | "3") {
            return Err(Error::Usage);
        }
        let options = InstallOptions {
            start_menu: matches!(mask.as_str(), "1" | "3"),
            desktop_shortcut: matches!(mask.as_str(), "2" | "3"),
        };
        Ok(Self {
            digest: digest.clone(),
            mode,
            options,
        })
    }
}

/// Handle a private elevation request in Setup before interpreting normal CLI
/// arguments. Pass all command-line arguments except the executable name.
/// Returns false when the request belongs to the ordinary user interface.
///
/// # Errors
/// Rejects unsigned, mismatched or non-elevated requests and deployment failures.
pub fn machine_helper(args: &[String]) -> Result<bool, Error> {
    if args.first().is_none_or(|arg| arg != FLAG) {
        return Ok(false);
    }
    let request = Request::parse(args)?;
    let policy = trust()?;
    Scope::Machine.require_signature(policy)?;
    system::require_admin()?;
    let mut bundle = Bundle::open(File::open(std::env::current_exe()?)?, policy)?;
    if Scope::of(bundle.manifest())? != Scope::Machine
        || bundle.manifest().digest() != request.digest
    {
        return Err(Error::Conflict(
            "elevated installer and selected release differ",
        ));
    }
    // The fixed destination and every file hash are derived afresh from this
    // image. The UI process can only lower the signed shortcut permissions.
    install(&mut bundle, request.mode, request.options, || false, |_| {})?;
    Ok(true)
}

/// Install after an interactive confirmation. Run on a worker thread. For a
/// signed all-users package this may wait for UAC and the isolated helper.
/// Silent deployment uses [install] and never requests an elevation prompt.
///
/// # Errors
/// Returns verification, elevation, cancellation or transaction errors.
pub fn install_interactive<R: Read + Seek>(
    bundle: &mut Bundle<R>,
    mode: InstallMode,
    options: InstallOptions,
    cancel: impl Fn() -> bool,
    mut progress: impl FnMut(Progress),
) -> Result<Outcome, Error> {
    if Scope::of(bundle.manifest())? == Scope::User || system::admin()? {
        return install(bundle, mode, options, cancel, progress);
    }
    let policy = trust()?;
    Scope::Machine.require_signature(policy)?;
    bundle.manifest().verify(&bundle.proof(), policy)?;
    let root = install_root(bundle.manifest())?;
    system::check_conflict(bundle.manifest())?;
    let request = Request {
        digest: bundle.manifest().digest(),
        mode,
        options,
    };
    if cancel() {
        return Err(Error::Cancelled);
    }
    progress(Progress::Committing);
    system::elevate(&request.encode())?;
    Ok(Outcome {
        root,
        pending_cleanup: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elevation_protocol_rejects_paths_switches_and_unsigned_machine_packages() {
        let r = Request {
            digest: "a".repeat(64),
            mode: InstallMode::Repair,
            options: InstallOptions {
                start_menu: true,
                desktop_shortcut: false,
            },
        };
        let mut args: Vec<_> = r.encode().split_whitespace().map(str::to_owned).collect();
        let copy = Request::parse(&args).unwrap();
        assert_eq!(copy.options, r.options);
        assert_eq!(copy.mode, r.mode);
        assert_eq!(copy.digest, r.digest);
        args.push("C:\\other".into());
        assert!(Request::parse(&args).is_err());
        args.pop();
        args[3] = "-1".into();
        assert!(Request::parse(&args).is_err());
        args[3] = "0".into();
        args[1] = "..".into();
        assert!(Request::parse(&args).is_err());
        assert!(
            Scope::Machine
                .require_signature(Trust::Development)
                .is_err()
        );
        assert!(Scope::User.require_signature(Trust::Development).is_ok());
    }
}
