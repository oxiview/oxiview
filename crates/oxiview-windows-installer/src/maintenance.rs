//! The installed executable has no caller-selected destination. Its real parent,
//! application identity and own digest must agree with the trusted receipt.

use crate::{
    Error, InstallMode, InstallOptions, Outcome, Scope,
    disk::{self, Guard, LAUNCHER},
    system, trust,
};
use oxiview_installer_core::{Bundle, MAINTENANCE_PATH, validate_path};
use std::{
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
};

/// Run the installed launcher or maintenance command on a non-UI thread.
/// Supply OS arguments after the executable name. Launcher arguments are
/// forwarded directly to the verified entry point in its version directory.
///
/// # Errors
///
/// Rejects unknown commands, untrusted installations, incompatible packages,
/// an occupied installation lock, and failed recovery or file operations.
pub fn run_maintenance(args: impl IntoIterator<Item = OsString>) -> Result<Outcome, Error> {
    let executable = std::env::current_exe()?;
    let (root, scope) = checked_location(&executable)?;
    let args: Vec<_> = args.into_iter().collect();
    let silent = args.iter().any(|arg| arg == "--silent");
    let action = action(&executable, args)?;
    let policy = trust()?;
    scope.require_signature(policy)?;
    if scope == Scope::Machine {
        system::ensure_protected(&root, false)?;
        if matches!(action, Action::Update(_)) {
            return Err(Error::Conflict("online updates require a per-user install"));
        }
    }
    let read_only = scope == Scope::Machine && matches!(action, Action::Verify | Action::Launch(_));
    let needs_admin = scope == Scope::Machine && !read_only && !system::admin()?;
    let guard = if read_only || needs_admin {
        Guard::reader(root, policy)?
    } else {
        Guard::acquire(root, policy)?
    };
    guard.check_owner(&executable)?;
    if needs_admin {
        if silent {
            return Err(Error::Conflict("silent maintenance requires elevation"));
        }
        return request_elevation(guard, action);
    }
    let recovered = if read_only {
        guard.read_ready()?
    } else {
        guard.recover()?
    };
    if matches!(action, Action::Recover) {
        return Ok(recovered);
    }
    let installed = guard
        .current()?
        .ok_or(Error::Conflict("application is not installed"))?;
    match action {
        Action::Verify | Action::Recover => {
            guard.verify_helpers(&installed)?;
            guard.verify_files(&installed.active)?;
            Ok(recovered)
        }
        Action::Launch(arguments) => {
            let active = &installed.active;
            guard.verify_files(active)?;
            let version = active.version(&guard.root);
            let app = version.join(&active.manifest.entrypoint);
            let _parent = disk::protect(app.parent().ok_or(Error::Usage)?)?;
            Command::new(app)
                .current_dir(version)
                .args(arguments)
                .spawn()?;
            Ok(recovered)
        }
        Action::Rollback => {
            guard.verify_helpers(&installed)?;
            guard.rollback(installed)
        }
        Action::Uninstall { silent } => {
            if !silent && !system::confirm_uninstall() {
                return Err(Error::Cancelled);
            }
            guard.uninstall(installed)
        }
        Action::Update(url) => crate::online::update(guard, installed, &url),
        Action::Repair(path) => {
            let mut bundle = Bundle::open(File::open(path)?, policy)?;
            let choices = InstallOptions::from(bundle.manifest());
            guard.install(
                &mut bundle,
                InstallMode::Repair,
                choices,
                &|| false,
                &mut |_| {},
            )
        }
    }
}

fn request_elevation(guard: Guard, action: Action) -> Result<Outcome, Error> {
    let args = match action {
        Action::Uninstall { .. } => {
            if !system::confirm_uninstall() {
                return Err(Error::Cancelled);
            }
            "--silent --uninstall"
        }
        Action::Recover => "--silent --recover",
        Action::Rollback => "--silent --rollback",
        Action::Repair(_) => {
            return Err(Error::Conflict(
                "use the signed setup image for elevated repair",
            ));
        }
        _ => return Err(Error::Usage),
    };
    let outcome = guard.outcome(false);
    drop(guard);
    system::elevate(args)?;
    Ok(outcome)
}

fn checked_location(exe: &Path) -> Result<(PathBuf, Scope), Error> {
    let location = exe.parent().ok_or(Error::Usage)?;
    let label = |path: &Path| -> Result<String, Error> {
        let part = path
            .file_name()
            .and_then(|p| p.to_str())
            .ok_or(Error::Usage)?;
        validate_path(part)?;
        Ok(part.to_owned())
    };
    let channel = label(location)?;
    let id = label(location.parent().ok_or(Error::Usage)?)?;
    disk::inspect(exe)?;
    let real = fs::canonicalize(location)?;
    for scope in [Scope::Machine, Scope::User] {
        let expected = system::root(&id, &channel, scope)?;
        if disk::inspect(&expected)?.is_some() && fs::canonicalize(&expected)? == real {
            return Ok((expected, scope));
        }
    }
    Err(Error::Conflict("not an installed maintenance executable"))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Launch(Vec<OsString>),
    Verify,
    Recover,
    Repair(PathBuf),
    Update(String),
    Rollback,
    Uninstall { silent: bool },
}

pub(super) fn action(exe: &Path, args: Vec<OsString>) -> Result<Action, Error> {
    let name = exe
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Error::Usage)?;
    if name.eq_ignore_ascii_case(LAUNCHER) {
        return Ok(Action::Launch(args));
    }
    if !name.eq_ignore_ascii_case(MAINTENANCE_PATH) {
        return Err(Error::Usage);
    }
    let mut args = args;
    let silent = args
        .iter()
        .position(|v| v == "--silent")
        .map(|i| args.remove(i))
        .is_some();
    match args.as_slice() {
        [arg] if arg == "--verify" => Ok(Action::Verify),
        [arg] if arg == "--recover" => Ok(Action::Recover),
        [arg] if arg == "--rollback" => Ok(Action::Rollback),
        [arg] if arg == "--uninstall" => Ok(Action::Uninstall { silent }),
        [arg, url] if arg == "--update" => {
            let url = url
                .to_str()
                .filter(|s| {
                    s.strip_prefix("https://")
                        .is_some_and(|rest| !rest.is_empty())
                })
                .ok_or(Error::Usage)?;
            Ok(Action::Update(url.to_owned()))
        }
        [arg, file] if arg == "--repair" && !file.is_empty() => Ok(Action::Repair(file.into())),
        _ => Err(Error::Usage),
    }
}
