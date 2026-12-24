//! The selector and the journal are written on one volume. Pending records
//! compensate to the old selector. Committed records can only finish cleanup.
//! Every entry point holds the same launch barrier while consulting these files.

use crate::{
    Error, InstallMode, InstallOptions, Outcome, Progress,
    disk::{self, Guard},
    record::{Installed, Receipt},
    stage::{HELPERS, Transfer},
    system,
};
use oxiview_installer_core::{Bundle, Manifest};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Seek},
    path::Path,
};

const ACTIVE: &str = "active.json";
const PENDING: &str = "pending.json";
const COMMITTED: &str = "committed.json";
const SNAPSHOT_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    before: Option<Installed>,
    after: Option<Installed>,
    snapshot: Vec<u8>,
}

fn effective(index: Option<&Installed>) -> Option<Manifest> {
    index.map(|v| v.active.effective())
}

impl Journal {
    fn new(
        guard: &Guard,
        before: Option<Installed>,
        after: Option<Installed>,
    ) -> Result<Self, Error> {
        let snapshot = system::prepare(
            &guard.root,
            effective(before.as_ref()).as_ref(),
            effective(after.as_ref()).as_ref(),
        )?;
        let journal = Self {
            before,
            after,
            snapshot,
        };
        journal.validate(guard)?;
        Ok(journal)
    }

    fn validate(&self, guard: &Guard) -> Result<(), Error> {
        if self.snapshot.len() > SNAPSHOT_LIMIT || (self.before.is_none() && self.after.is_none()) {
            return Err(Error::NeedsRepair("invalid integration journal"));
        }
        for state in self.before.iter().chain(self.after.iter()) {
            state.verify(guard)?;
        }
        if let (Some(old), Some(new)) = (&self.before, &self.after)
            && old.bootstrap != new.bootstrap
        {
            return Err(Error::NeedsRepair("mismatched bootstrap identity"));
        }
        Ok(())
    }

    fn integrate(&self, root: &Path) -> Result<(), Error> {
        system::apply(
            root,
            effective(self.before.as_ref()).as_ref(),
            effective(self.after.as_ref()).as_ref(),
            &self.snapshot,
        )
    }

    fn compensate(&self, guard: &Guard) -> Result<(), Error> {
        let current = guard.current()?;
        if current != self.before && current != self.after {
            return Err(Error::NeedsRepair("selector changed during recovery"));
        }
        system::revert(
            &guard.root,
            effective(self.before.as_ref()).as_ref(),
            effective(self.after.as_ref()).as_ref(),
            &self.snapshot,
        )?;
        if current != self.before {
            guard.publish(self.before.as_ref())?;
        }
        if let Some(after) = &self.after {
            guard.cleanup(after, self.before.as_ref(), true)?;
        }
        disk::remove(&guard.state(PENDING))?;
        if self.before.is_none() {
            guard.prune();
        }
        Ok(())
    }

    fn finalize(&self, guard: &Guard) -> Result<bool, Error> {
        if guard.current()? != self.after {
            return Err(Error::NeedsRepair("committed selector mismatch"));
        }
        let mut pending = false;
        if let Some(before) = &self.before {
            pending = guard.cleanup(before, self.after.as_ref(), false)?;
        }
        disk::remove(&guard.state(COMMITTED))?;
        if self.after.is_none() {
            guard.prune();
        }
        Ok(pending)
    }

    fn transact<P: FnMut(Progress)>(
        &self,
        guard: &Guard,
        prepare: impl FnOnce(&mut P) -> Result<(), Error>,
        progress: &mut P,
    ) -> Result<Outcome, Error> {
        if disk::inspect(&guard.state(PENDING))?.is_some()
            || disk::inspect(&guard.state(COMMITTED))?.is_some()
        {
            return Err(Error::Busy);
        }
        disk::write(&guard.state(PENDING), self)?;
        checkpoint(Boundary::Intent)?;
        let result = (|| {
            prepare(progress)?;
            checkpoint(Boundary::Prepared)?;
            progress(Progress::Committing);
            guard.publish(self.after.as_ref())?;
            checkpoint(Boundary::Switched)?;
            self.integrate(&guard.root)?;
            checkpoint(Boundary::Integrated)?;
            disk::move_file(&guard.state(PENDING), &guard.state(COMMITTED))?;
            Ok(())
        })();
        if let Err(error) = result {
            #[cfg(test)]
            if matches!(error, Error::Injected) {
                return Err(error);
            }
            if let Err(recovery) = self.compensate(guard) {
                tracing::warn!(%error,%recovery,"cannot finish compensating the installation");
                return Err(Error::NeedsRepair("transaction requires recovery"));
            }
            return Err(error);
        }
        checkpoint(Boundary::Committed)?;
        progress(Progress::Cleaning);
        let pending = self.finalize(guard).unwrap_or_else(|error| {
            tracing::warn!(%error,"installation cleanup deferred");
            true
        });
        Ok(guard.outcome(pending))
    }
}

impl Guard {
    pub(super) fn check_owner(&self, executable: &Path) -> Result<(), Error> {
        if let Some(active) = self.current()? {
            return disk::verify(executable, &active.bootstrap.manifest.maintenance);
        }
        for name in [PENDING, COMMITTED] {
            if let Some(journal) = disk::read::<Journal>(&self.state(name))? {
                journal.validate(self)?;
                let state = journal
                    .before
                    .or(journal.after)
                    .ok_or(Error::NeedsRepair("no owner receipt"))?;
                return disk::verify(executable, &state.bootstrap.manifest.maintenance);
            }
        }
        Err(Error::NeedsRepair("no installation record"))
    }

    pub(super) fn current(&self) -> Result<Option<Installed>, Error> {
        let index = disk::read::<Installed>(&self.state(ACTIVE))?;
        if let Some(index) = &index {
            index.verify(self)?;
        }
        Ok(index)
    }

    fn publish(&self, state: Option<&Installed>) -> Result<(), Error> {
        match state {
            Some(index) => disk::write(&self.state(ACTIVE), index),
            None => disk::remove(&self.state(ACTIVE)),
        }
    }

    fn prune(&self) {
        for name in ["staging", "versions", "state", ""] {
            if let Err(error) = disk::prune(&self.root.join(name)) {
                tracing::warn!(%error,"could not remove empty installer directory");
            }
        }
    }

    // A shared launcher must never compensate or prune an administrator's
    // in-flight transaction. Only a committed selector is safe to observe.
    pub(super) fn read_ready(&self) -> Result<Outcome, Error> {
        if disk::inspect(&self.state(PENDING))?.is_some() {
            return Err(Error::NeedsRepair(
                "pending machine transaction requires elevated recovery",
            ));
        }
        Ok(self.outcome(disk::inspect(&self.state(COMMITTED))?.is_some()))
    }

    pub(super) fn recover(&self) -> Result<Outcome, Error> {
        let pending = disk::read::<Journal>(&self.state(PENDING))?;
        let committed = disk::read::<Journal>(&self.state(COMMITTED))?;
        if pending.is_some() && committed.is_some() {
            return Err(Error::NeedsRepair("conflicting transaction records"));
        }
        if let Some(journal) = pending {
            journal.validate(self)?;
            journal.compensate(self)?;
        }
        if let Some(journal) = committed {
            journal.validate(self)?;
            // Occupied files from a retired version can defer cleanup. They
            // must not prevent launching a verified committed replacement.
            let pending = match journal.finalize(self) {
                Ok(pending) => pending,
                Err(Error::Io(error)) if journal.after.is_some() => {
                    tracing::warn!(%error,"retired files remain in use");
                    true
                }
                Err(error) => return Err(error),
            };
            return Ok(self.outcome(pending));
        }
        Ok(self.outcome(false))
    }

    pub(super) fn install<R: Read + Seek>(
        &self,
        bundle: &mut Bundle<R>,
        mode: InstallMode,
        options: InstallOptions,
        cancel: &impl Fn() -> bool,
        progress: &mut impl FnMut(Progress),
    ) -> Result<Outcome, Error> {
        let manifest = bundle.manifest();
        manifest.verify(&bundle.proof(), self.trust)?;
        let scope = crate::Scope::of(manifest)?;
        scope.require_signature(self.trust)?;
        if crate::install_root(manifest)? != self.root {
            return Err(Error::Conflict("bundle targets a different installation"));
        }
        if scope == crate::Scope::Machine {
            system::require_admin()?;
            system::ensure_protected(&self.root, false)?;
        }
        self.recover()?;
        let before = self.current()?;
        if let Some(current) = &before {
            self.verify_helpers(current)?;
        } else {
            self.check_fresh()?;
        }
        let repair = before
            .as_ref()
            .filter(|s| s.active.manifest == *bundle.manifest());
        let options = repair.map_or(options, |s| s.active.options);
        let mut receipt = Receipt::new(bundle.manifest().clone(), bundle.proof(), options)?;
        receipt.select_slot(&self.root)?;
        let next = Installed::activate(before.as_ref(), receipt, mode)?;
        let fresh = before.is_none();
        let journal = Journal::new(self, before, Some(next))?;
        if cancel() {
            return Err(Error::Cancelled);
        }
        for name in ["state", "versions", "staging"] {
            drop(disk::ensure(&self.root.join(name))?);
        }
        let Some(index) = &journal.after else {
            return Err(Error::Conflict("missing target version"));
        };
        let manifest = &index.active.manifest;
        let bytes =
            manifest.files.iter().map(|f| f.size).sum::<u64>() + 2 * manifest.maintenance.size;
        system::check_space(&self.root, bytes)?;
        journal.transact(
            self,
            |progress| {
                let mut transfer = Transfer::new(&index.active, cancel, progress);
                transfer.stage(bundle, &self.root, &index.active, fresh)?;
                if cancel() {
                    return Err(Error::Cancelled);
                }
                Ok(())
            },
            progress,
        )
    }

    fn check_fresh(&self) -> Result<(), Error> {
        for name in HELPERS {
            if disk::inspect(&self.root.join(name))?.is_some() {
                return Err(Error::Conflict(
                    "foreign launcher or maintenance executable",
                ));
            }
        }
        if disk::inspect(&self.root)?.is_some() {
            for result in fs::read_dir(&self.root)? {
                let entry = result?;
                if !matches!(
                    entry.file_name().to_str(),
                    Some("state" | "staging" | "versions")
                ) || !disk::inspect(&entry.path())?.is_some_and(|m| m.is_dir())
                    || fs::read_dir(entry.path())?.next().is_some()
                {
                    return Err(Error::Conflict("installation directory is occupied"));
                }
            }
        }
        Ok(())
    }

    pub(super) fn rollback(&self, current: Installed) -> Result<Outcome, Error> {
        let prior = current.rollback()?;
        self.verify_files(&prior.active)?;
        Journal::new(self, Some(current), Some(prior))?.transact(self, |_| Ok(()), &mut |_| {})
    }

    pub(super) fn uninstall(&self, current: Installed) -> Result<Outcome, Error> {
        Journal::new(self, Some(current), None)?.transact(self, |_| Ok(()), &mut |_| {})
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Boundary {
    Intent,
    Prepared,
    Switched,
    Integrated,
    Committed,
}

fn checkpoint(_boundary: Boundary) -> Result<(), Error> {
    #[cfg(test)]
    if system::interrupt(_boundary) {
        return Err(Error::Injected);
    }
    Ok(())
}
