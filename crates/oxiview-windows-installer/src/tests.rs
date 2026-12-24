//! Exercise the actual archive reader and filesystem against hermetic integration state.
use super::*;
use crate::{
    disk::{Guard, LAUNCHER},
    maintenance::{Action, action},
    record::Installed,
    transaction::Boundary,
};
use oxiview_installer_core::{MAINTENANCE_PATH, development_bundle};
use std::{
    cell::Cell,
    fs,
    io::Cursor,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("target/xtask")
            .join(format!("installer-{}-{id}-中文 folder", std::process::id()));
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::create_dir(&dir).unwrap();
        system::BASE.replace(dir.clone());
        system::BREAKPOINT.set(None);
        system::FAIL.set(false);
        system::FULL.set(false);
        system::REGISTRATION.set(None);
        Self(dir)
    }
    fn root(&self) -> PathBuf {
        self.0.join("org.oxiview.example/stable")
    }
    fn guard(&self) -> Guard {
        Guard::acquire(self.root(), Trust::Development).unwrap()
    }
    fn current(&self) -> Installed {
        self.guard().current().unwrap().unwrap()
    }
    fn verify(&self, revision: u64) {
        let current = self.current();
        self.guard().verify_files(&current.active).unwrap();
        self.guard().verify_helpers(&current).unwrap();
        assert_eq!(current.active.manifest.revision, revision);
        assert_eq!(system::REGISTRATION.get(), Some(revision));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bundle(revision: u64) -> Bundle<Cursor<Vec<u8>>> {
    let manifest = Manifest {
        revision,
        version: format!("1.0.{revision}"),
        ..Manifest::default()
    };
    let bytes = development_bundle(
        manifest,
        &[
            ("example.exe", &revision.to_le_bytes()),
            ("example/中文.txt", b"sample"),
        ],
        b"maintenance",
    )
    .unwrap();
    Bundle::open(Cursor::new(bytes), Trust::Development).unwrap()
}

fn apply(revision: u64, mode: InstallMode) -> Result<Outcome, Error> {
    let mut input = bundle(revision);
    let options = InstallOptions::from(input.manifest());
    deploy(
        &mut input,
        mode,
        options,
        || false,
        |_| {},
        Trust::Development,
    )
}

fn update(revision: u64) -> Result<Outcome, Error> {
    apply(revision, InstallMode::Install)
}

#[test]
fn installation_upgrade_rollback_and_uninstall_preserve_unknown_files() {
    let f = Fixture::new();
    assert!(apply(1, InstallMode::Repair).is_err());
    update(1).unwrap();
    f.verify(1);
    let original = f.current().active.version(&f.root());
    fs::write(original.join("notes"), "mine").unwrap();
    update(2).unwrap();
    f.verify(2);
    assert!(update(1).is_err());
    let current = f.current();
    f.guard().rollback(current).unwrap();
    f.verify(1);
    update(3).unwrap();
    update(4).unwrap();
    assert_eq!(fs::read_to_string(original.join("notes")).unwrap(), "mine");
    let current = f.current();
    let user = current.active.version(&f.root()).join("example/中文.txt");
    fs::write(&user, "mine too").unwrap();
    assert!(f.guard().uninstall(current).unwrap().pending_cleanup);
    assert_eq!(fs::read_to_string(user).unwrap(), "mine too");
    assert_eq!(fs::read_to_string(original.join("notes")).unwrap(), "mine");
    assert!(!f.root().join(LAUNCHER).exists());
    assert!(!f.root().join(MAINTENANCE_PATH).exists());
    assert_eq!(system::REGISTRATION.get(), None);
}

#[test]
fn repair_missing_data_reinstalls_exact_version_and_shortcut_choices() {
    let f = Fixture::new();
    let options = InstallOptions {
        start_menu: false,
        desktop_shortcut: false,
    };
    deploy(
        &mut bundle(1),
        InstallMode::Install,
        options,
        || false,
        |_| {},
        Trust::Development,
    )
    .unwrap();
    let original = f.current().active.version(&f.root());
    fs::remove_file(original.join("example.exe")).unwrap();
    assert!(apply(2, InstallMode::Repair).is_err());
    apply(1, InstallMode::Repair).unwrap();
    f.verify(1);
    assert_eq!(f.current().active.options, options);
    assert!(!original.exists());
    let current = f.current();
    assert!(!f.guard().uninstall(current).unwrap().pending_cleanup);
    assert!(!f.root().exists());
}

#[test]
fn install_duplicate_writers_and_damaged_receipts_do_not_mutate_selection() {
    let f = Fixture::new();
    update(1).unwrap();
    let lock = f.guard();
    assert!(matches!(update(2), Err(Error::Busy)));
    drop(lock);
    f.verify(1);
    let mut corrupted = f.current();
    corrupted.active.manifest.entrypoint = "../foreign.exe".into();
    let state = f.root().join("state/active.json");
    fs::write(&state, serde_json::to_vec(&corrupted).unwrap()).unwrap();
    assert!(update(2).is_err());
    assert_eq!(system::REGISTRATION.get(), Some(1));
    assert!(!f.root().join("state/pending.json").exists());
}

#[test]
fn deployment_rejects_untrusted_manifest_and_undeclared_shortcuts() {
    let f = Fixture::new();
    let mut data = bundle(1);
    let mut options = InstallOptions::from(data.manifest());
    assert!(
        deploy(
            &mut data,
            InstallMode::Install,
            options,
            || false,
            |_| {},
            Trust::Signed([1; 32])
        )
        .is_err()
    );
    options.desktop_shortcut = true;
    assert!(
        deploy(
            &mut data,
            InstallMode::Install,
            options,
            || false,
            |_| {},
            Trust::Development
        )
        .is_err()
    );
    assert!(!f.root().exists());
}

#[test]
fn update_interrupted_at_each_boundary_recovers_consistent_version() {
    for boundary in [
        Boundary::Intent,
        Boundary::Prepared,
        Boundary::Switched,
        Boundary::Integrated,
        Boundary::Committed,
    ] {
        let f = Fixture::new();
        update(1).unwrap();
        system::BREAKPOINT.set(Some(boundary));
        assert!(matches!(update(2), Err(Error::Injected)));
        for _ in 0..2 {
            f.guard().recover().unwrap();
            f.verify(if boundary == Boundary::Committed {
                2
            } else {
                1
            });
        }
    }
}

#[test]
fn uninstall_interruption_before_commit_restores_the_original_install() {
    let f = Fixture::new();
    update(1).unwrap();
    let current = f.current();
    system::BREAKPOINT.set(Some(Boundary::Integrated));
    assert!(matches!(f.guard().uninstall(current), Err(Error::Injected)));
    f.guard().recover().unwrap();
    f.verify(1);
}

#[test]
fn installation_cancel_or_failure_compensates_the_original_state() {
    let f = Fixture::new();
    system::FULL.set(true);
    assert!(update(1).is_err());
    assert_eq!(system::REGISTRATION.get(), None);
    system::FULL.set(false);
    let cancelled = Cell::new(false);
    let mut data = bundle(1);
    let options = InstallOptions::from(data.manifest());
    let result = deploy(
        &mut data,
        InstallMode::Install,
        options,
        || cancelled.get(),
        |p| {
            if matches!(p,Progress::Staging{written,..} if written>0) {
                cancelled.set(true);
            }
        },
        Trust::Development,
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(!f.root().exists());
    update(1).unwrap();
    system::FAIL.set(true);
    assert!(update(2).is_err());
    f.verify(1);
    assert!(!f.root().join("state/pending.json").exists());
}

#[cfg(unix)]
#[test]
fn redirected_staging_directory_cannot_receive_files() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    update(1).unwrap();
    let target = f.0.join("elsewhere");
    fs::create_dir(&target).unwrap();
    let staging = f.root().join("staging");
    fs::remove_dir(&staging).unwrap();
    symlink(&target, staging).unwrap();
    assert!(update(2).is_err());
    assert_eq!(fs::read_dir(target).unwrap().count(), 0);
    f.verify(1);
}

#[test]
fn maintenance_arguments_reject_destination_overrides_and_preserve_launcher_arguments() {
    let args: Vec<std::ffi::OsString> = vec!["--silent".into(), "--uninstall".into()];
    assert_eq!(
        action(Path::new(LAUNCHER), args.clone()).unwrap(),
        Action::Launch(args.clone())
    );
    assert_eq!(
        action(Path::new(MAINTENANCE_PATH), args).unwrap(),
        Action::Uninstall { silent: true }
    );
    assert!(
        action(
            Path::new(MAINTENANCE_PATH),
            vec!["--uninstall".into(), "C:\\other".into()]
        )
        .is_err()
    );
}

#[test]
fn first_install_interrupted_before_commit_can_be_retried() {
    for point in [
        Boundary::Intent,
        Boundary::Prepared,
        Boundary::Switched,
        Boundary::Integrated,
    ] {
        let f = Fixture::new();
        system::BREAKPOINT.set(Some(point));
        assert!(matches!(update(1), Err(Error::Injected)));
        update(1).unwrap();
        f.verify(1);
        assert_eq!(fs::read_dir(f.root().join("versions")).unwrap().count(), 1);
    }
}

#[test]
fn rollback_rejects_modified_previous_version_and_preserves_active() {
    let f = Fixture::new();
    update(1).unwrap();
    let old = f.current().active.version(&f.root());
    update(2).unwrap();
    fs::write(old.join("example.exe"), b"damaged").unwrap();
    let active = f.current();
    assert!(matches!(
        f.guard().rollback(active),
        Err(Error::NeedsRepair(_))
    ));
    f.verify(2);
}

#[test]
fn uninstall_does_not_clean_reused_staging_directories() {
    let f = Fixture::new();
    update(1).unwrap();
    let current = f.current();
    let old_staging = current.active.staging(&f.root());
    fs::create_dir(&old_staging).unwrap();
    let user_file = old_staging.join("example.exe");
    fs::write(&user_file, 1_u64.to_le_bytes()).unwrap();
    f.guard().uninstall(current).unwrap();
    assert_eq!(fs::read(user_file).unwrap(), 1_u64.to_le_bytes());
}

#[test]
fn deployment_refuses_occupied_unowned_directory_and_changed_maintenance() {
    let f = Fixture::new();
    fs::create_dir_all(f.root()).unwrap();
    let path = f.root().join(MAINTENANCE_PATH);
    fs::write(&path, b"foreign").unwrap();
    assert!(matches!(update(1), Err(Error::Conflict(_))));
    assert_eq!(fs::read(&path).unwrap(), b"foreign");
    fs::remove_file(&path).unwrap();
    update(1).unwrap();
    fs::write(&path, b"changed").unwrap();
    assert!(matches!(update(2), Err(Error::NeedsRepair(_))));
    assert_eq!(fs::read(&path).unwrap(), b"changed");
}

#[test]
fn update_same_revision_different_bytes_never_replaces_or_repairs() {
    let f = Fixture::new();
    update(1).unwrap();
    let bytes = development_bundle(
        Manifest {
            version: "1.0.1".into(),
            ..Manifest::default()
        },
        &[("example.exe", b"other")],
        b"maintenance",
    )
    .unwrap();
    let mut altered = Bundle::open(Cursor::new(bytes), Trust::Development).unwrap();
    let options = InstallOptions::from(altered.manifest());
    for mode in [InstallMode::Install, InstallMode::Repair] {
        assert!(matches!(
            deploy(
                &mut altered,
                mode,
                options,
                || false,
                |_| {},
                Trust::Development
            ),
            Err(Error::Conflict(_))
        ));
    }
    f.verify(1);
}

#[test]
fn cancellation_observed_after_switch_barrier_does_not_halt_commit() {
    let f = Fixture::new();
    let mut data = bundle(1);
    let options = InstallOptions::from(data.manifest());
    let cancel = Cell::new(false);
    let mut samples = vec![];
    deploy(
        &mut data,
        InstallMode::Install,
        options,
        || cancel.get(),
        |event| match event {
            Progress::Committing => cancel.set(true),
            Progress::Staging { written, total } => samples.push((written, total)),
            _ => {}
        },
        Trust::Development,
    )
    .unwrap();
    assert!(cancel.get());
    assert_eq!(samples.first(), Some(&(0, 14)));
    assert_eq!(samples.last(), Some(&(14, 14)));
    assert!(samples.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    f.verify(1);
}

#[test]
fn read_only_launchers_never_create_state_or_race_an_installer() {
    let f = Fixture::new();
    let reader = || Guard::reader(f.root(), Trust::Development);
    assert!(reader().is_err());
    assert!(!f.root().parent().unwrap().exists());
    update(1).unwrap();
    let first = reader().unwrap();
    let second = reader().unwrap();
    assert_eq!(
        first.current().unwrap().unwrap().active.manifest.revision,
        1
    );
    assert!(matches!(update(2), Err(Error::Busy)));
    drop(first);
    assert!(matches!(update(2), Err(Error::Busy)));
    drop(second);
    let writer = f.guard();
    assert!(matches!(reader(), Err(Error::Busy)));
    drop(writer);
    update(2).unwrap();
    f.verify(2);
}

#[test]
fn read_only_checks_refuse_a_pending_transaction_without_recovering_it() {
    let f = Fixture::new();
    update(1).unwrap();
    system::BREAKPOINT.set(Some(Boundary::Switched));
    assert!(matches!(update(2), Err(Error::Injected)));
    let reader = Guard::reader(f.root(), Trust::Development).unwrap();
    assert!(matches!(reader.read_ready(), Err(Error::NeedsRepair(_))));
    assert!(f.root().join("state/pending.json").exists());
    drop(reader);
    f.guard().recover().unwrap();
    f.verify(1);
}

#[test]
fn a_development_receipt_cannot_claim_a_machine_install() {
    let f = Fixture::new();
    update(1).unwrap();
    let mut forged = f.current();
    forged.active.manifest.scope = "machine".into();
    forged.bootstrap.manifest.scope = "machine".into();
    assert!(matches!(forged.verify(&f.guard()), Err(Error::Conflict(_))));
    f.verify(1);
}

#[test]
fn updates_only_accept_a_single_https_location() {
    let update = |url: &str| {
        action(
            Path::new(MAINTENANCE_PATH),
            vec!["--silent".into(), "--update".into(), url.into()],
        )
    };
    let url = "https://example.org/update.json";
    assert_eq!(update(url).unwrap(), Action::Update(url.into()));
    for invalid in [
        "http://example.org",
        "https://",
        "file:///C:/other",
        "--rollback",
    ] {
        assert!(matches!(update(invalid), Err(Error::Usage)));
    }
}

#[test]
fn setup_recovery_retires_only_the_recorded_image_without_reinstalling() {
    let fixture = Fixture::new();
    let source = bundle(1);
    recover_with_policy(&source, Trust::Development).unwrap();
    assert!(!fixture.root().exists());
    update(1).unwrap();
    let index = fixture.current();
    let spec = &index.bootstrap.manifest.maintenance;
    let retired = fixture
        .root()
        .join("state")
        .join(format!("retired-Maintenance.exe-{}.tmp", spec.sha256));
    system::BREAKPOINT.set(Some(Boundary::Committed));
    assert!(matches!(
        fixture.guard().uninstall(index),
        Err(Error::Injected)
    ));
    fs::rename(fixture.root().join(MAINTENANCE_PATH), &retired).unwrap();
    let keep = fixture.root().join("state/other.tmp");
    fs::write(&keep, b"unowned").unwrap();
    assert!(recover_with_policy(&source, Trust::Signed([0; 32])).is_err());
    assert!(retired.exists());
    recover_with_policy(&source, Trust::Development).unwrap();
    assert!(!retired.exists());
    assert!(!fixture.root().join("state/active.json").exists());
    assert_eq!(fs::read(keep).unwrap(), b"unowned");
}
