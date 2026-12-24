//! Stream a verified package into a fresh version. Cleanup matches both size
//! and digest, leaves edits untouched, and never recursively removes a tree.

use crate::{
    Error, Progress,
    disk::{self, Guard, LAUNCHER},
    record::{Installed, Receipt},
    system,
};
use oxiview_installer_core::{Bundle, FileSpec, MAINTENANCE_PATH};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::Path,
};

pub(super) const HELPERS: [&str; 2] = [LAUNCHER, MAINTENANCE_PATH];

pub(super) struct Transfer<'a, C, P> {
    cancel: &'a C,
    progress: &'a mut P,
    total: u64,
    written: u64,
}

impl<'a, C: Fn() -> bool, P: FnMut(Progress)> Transfer<'a, C, P> {
    pub(super) fn new(receipt: &Receipt, cancel: &'a C, progress: &'a mut P) -> Self {
        Self {
            cancel,
            progress,
            total: receipt.manifest.files.iter().map(|f| f.size).sum(),
            written: 0,
        }
    }

    pub(super) fn stage<R: Read + Seek>(
        &mut self,
        bundle: &mut Bundle<R>,
        root: &Path,
        next: &Receipt,
        bootstrap: bool,
    ) -> Result<(), Error> {
        let source = next.staging(root);
        let dest = next.version(root);
        let _staging = disk::protect(&root.join("staging"))?;
        fs::create_dir(&source)?;
        (self.progress)(Progress::Staging {
            written: 0,
            total: self.total,
        });
        for spec in &next.manifest.files {
            self.check_cancel()?;
            let path = source.join(&spec.path);
            let _parent = disk::ensure(
                path.parent()
                    .ok_or(Error::Conflict("missing staging parent"))?,
            )?;
            let mut out = File::create_new(&path)?;
            let extracted = bundle.extract(
                spec,
                Writer {
                    file: &mut out,
                    transfer: self,
                },
            );
            if let Err(error) = extracted {
                drop(out);
                disk::remove(&path)?;
                self.check_cancel()?;
                return Err(error.into());
            }
            out.sync_all()?;
        }
        self.check_cancel()?;
        (self.progress)(Progress::Verifying);
        verify_files(&source, next)?;
        if bootstrap {
            self.stage_helpers(bundle, root, &source, &next.manifest.maintenance)?;
        }
        self.check_cancel()?;
        disk::move_file(&source, &dest)?;
        Ok(())
    }

    fn stage_helpers<R: Read + Seek>(
        &self,
        bundle: &mut Bundle<R>,
        root: &Path,
        source: &Path,
        spec: &FileSpec,
    ) -> Result<(), Error> {
        let _stage = disk::protect(source)?;
        for name in HELPERS {
            self.check_cancel()?;
            let path = source.join(name);
            let mut out = File::create_new(&path)?;
            bundle.extract(spec, &mut out)?;
            out.sync_all()?;
            drop(out);
            disk::verify(&path, spec)?;
            // Hard-link publication cannot replace a colliding file.
            fs::hard_link(&path, root.join(name))?;
            fs::remove_file(path)?;
        }
        Ok(())
    }

    fn check_cancel(&self) -> Result<(), Error> {
        if (self.cancel)() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
}

struct Writer<'a, 'b, C, P> {
    transfer: &'a mut Transfer<'b, C, P>,
    file: &'a mut File,
}

impl<C: Fn() -> bool, P: FnMut(Progress)> Write for Writer<'_, '_, C, P> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if (self.transfer.cancel)() {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.file.write(buf)?;
        self.transfer.written = self.transfer.written.saturating_add(n as u64);
        (self.transfer.progress)(Progress::Staging {
            written: self.transfer.written,
            total: self.transfer.total,
        });
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn verify_files(path: &Path, receipt: &Receipt) -> Result<(), Error> {
    for file in &receipt.manifest.files {
        disk::verify(&path.join(&file.path), file)?;
    }
    Ok(())
}

impl Guard {
    pub(super) fn verify_files(&self, receipt: &Receipt) -> Result<(), Error> {
        verify_files(&receipt.version(&self.root), receipt)
    }
    pub(super) fn verify_helpers(&self, index: &Installed) -> Result<(), Error> {
        for name in HELPERS {
            disk::verify(&self.root.join(name), &index.bootstrap.manifest.maintenance)?;
        }
        Ok(())
    }
    pub(super) fn cleanup(
        &self,
        loser: &Installed,
        winner: Option<&Installed>,
        compensating: bool,
    ) -> Result<bool, Error> {
        let mut preserved = false;
        for receipt in loser.receipts() {
            if winner.is_some_and(|current| current.receipts().any(|r| r == receipt)) {
                continue;
            }
            if compensating && receipt == &loser.active {
                preserved |= clean_version(&receipt.staging(&self.root), receipt, true)?;
            }
            preserved |= clean_version(&receipt.version(&self.root), receipt, false)?;
        }
        if winner.is_none() {
            for name in HELPERS {
                let path = self.root.join(name);
                let spec = &loser.bootstrap.manifest.maintenance;
                // This name belongs only to the recorded bootstrap. A running
                // helper can remain mapped after its directory entry is moved.
                // Keep the commit journal until a later install can retry.
                let retired = self.state(&format!("retired-{name}-{}.tmp", spec.sha256));
                preserved |= clean_owned(&retired, spec)?;
                if disk::matches(&path, spec)?
                    && fs::canonicalize(&path)? == fs::canonicalize(std::env::current_exe()?)?
                {
                    system::remove_self(&path, &retired)?;
                } else {
                    preserved |= clean_owned(&path, spec)?;
                }
            }
        }
        Ok(preserved)
    }
}

fn clean_owned(path: &Path, spec: &FileSpec) -> Result<bool, Error> {
    if disk::inspect(path)?.is_none() {
        return Ok(false);
    }
    if !disk::matches(path, spec)? {
        return Ok(true);
    }
    disk::remove(path)?;
    Ok(false)
}

fn clean_version(path: &Path, receipt: &Receipt, staging: bool) -> Result<bool, Error> {
    if disk::inspect(path)?.is_none() {
        return Ok(false);
    }
    let mut preserved = false;
    for file in &receipt.manifest.files {
        let target = path.join(&file.path);
        preserved |= clean_owned(&target, file)?;
        for ancestor in target.ancestors().skip(1).take_while(|p| *p != path) {
            disk::prune(ancestor)?;
        }
    }
    if staging {
        for name in HELPERS {
            preserved |= clean_owned(&path.join(name), &receipt.manifest.maintenance)?;
        }
    }
    disk::prune(path)?;
    Ok(preserved || disk::inspect(path)?.is_some())
}
