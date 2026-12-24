//! One selector atomically records both the active version and its rollback
//! slot. Directory names are derived from authenticated manifests and numeric
//! slots, never from arbitrary paths in local journals.

use crate::{
    Error, InstallMode, InstallOptions,
    disk::{self, Guard},
};
use oxiview_installer_core::{Manifest, Trust};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    pub(super) manifest: Manifest,
    proof: String,
    slot: u32,
    pub(super) options: InstallOptions,
}

impl Receipt {
    pub(super) fn new(
        manifest: Manifest,
        proof: String,
        options: InstallOptions,
    ) -> Result<Self, Error> {
        if (options.start_menu && !manifest.start_menu)
            || (options.desktop_shortcut && !manifest.desktop_shortcut)
        {
            return Err(Error::Conflict("shortcut not authorized by the package"));
        }
        Ok(Self {
            manifest,
            proof,
            options,
            slot: 0,
        })
    }

    pub(super) fn select_slot(&mut self, root: &Path) -> Result<(), Error> {
        for slot in 0..4096 {
            self.slot = slot;
            if disk::inspect(&self.staging(root))?.is_none()
                && disk::inspect(&self.version(root))?.is_none()
            {
                return Ok(());
            }
        }
        Err(Error::Conflict("no empty version slot available"))
    }

    fn name(&self) -> String {
        format!(
            "{}-{}-{}",
            self.manifest.revision,
            self.manifest.digest(),
            self.slot
        )
    }
    pub(super) fn version(&self, root: &Path) -> PathBuf {
        root.join("versions").join(self.name())
    }
    pub(super) fn staging(&self, root: &Path) -> PathBuf {
        root.join("staging").join(self.name())
    }
    fn check(&self, trust: Trust, identity: &Manifest) -> Result<(), Error> {
        self.manifest.verify(&self.proof, trust)?;
        if !same_product(&self.manifest, identity)
            || self.slot >= 4096
            || (self.options.start_menu && !self.manifest.start_menu)
            || (self.options.desktop_shortcut && !self.manifest.desktop_shortcut)
        {
            return Err(Error::NeedsRepair("receipt identity or options mismatch"));
        }
        Ok(())
    }

    pub(super) fn effective(&self) -> Manifest {
        let mut m = self.manifest.clone();
        m.start_menu = self.options.start_menu;
        m.desktop_shortcut = self.options.desktop_shortcut;
        m
    }
}

fn same_product(a: &Manifest, b: &Manifest) -> bool {
    a.id == b.id && a.channel == b.channel && a.publisher == b.publisher && a.scope == b.scope
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct HighWater {
    revision: u64,
    digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Installed {
    pub(super) active: Receipt,
    pub(super) previous: Option<Receipt>,
    // The original verified helper remains stable across compatible updates.
    pub(super) bootstrap: Receipt,
    highest: HighWater,
}

impl Installed {
    pub(super) fn verify(&self, guard: &Guard) -> Result<(), Error> {
        let identity = &self.active.manifest;
        crate::Scope::of(identity)?.require_signature(guard.trust)?;
        self.active.check(guard.trust, identity)?;
        if crate::install_root(identity)? != guard.root {
            return Err(Error::NeedsRepair("wrong installation root"));
        }
        self.bootstrap.check(guard.trust, identity)?;
        if let Some(previous) = &self.previous {
            previous.check(guard.trust, identity)?;
            if previous.manifest.revision >= identity.revision {
                return Err(Error::NeedsRepair("invalid previous version"));
            }
        }
        if self.highest.revision < identity.revision
            || (self.highest.revision == identity.revision
                && self.highest.digest != identity.digest())
        {
            return Err(Error::NeedsRepair("inconsistent revision history"));
        }
        Ok(())
    }
    pub(super) fn activate(
        existing: Option<&Self>,
        mut next: Receipt,
        mode: InstallMode,
    ) -> Result<Self, Error> {
        let stamp = HighWater {
            revision: next.manifest.revision,
            digest: next.manifest.digest(),
        };
        let Some(old) = existing else {
            if mode == InstallMode::Repair {
                return Err(Error::Conflict("nothing installed to repair"));
            }
            return Ok(Self {
                active: next.clone(),
                previous: None,
                bootstrap: next,
                highest: stamp,
            });
        };
        let current = &old.active.manifest;
        if !same_product(current, &next.manifest) {
            return Err(Error::Conflict("product identity mismatch"));
        }
        if *current == next.manifest {
            next.options = old.active.options;
            return Ok(Self {
                active: next,
                ..old.clone()
            });
        }
        if mode == InstallMode::Repair {
            return Err(Error::Conflict("repair needs the original release"));
        }
        if stamp.revision < old.highest.revision
            || (stamp.revision == old.highest.revision && stamp.digest != old.highest.digest)
        {
            return Err(Error::Conflict("refusing a downgrade or reused revision"));
        }
        let previous = (next.manifest.retain_previous != 0).then(|| old.active.clone());
        Ok(Self {
            active: next,
            previous,
            bootstrap: old.bootstrap.clone(),
            highest: stamp,
        })
    }

    pub(super) fn rollback(&self) -> Result<Self, Error> {
        let active = self
            .previous
            .clone()
            .ok_or(Error::Conflict("no rollback slot"))?;
        Ok(Self {
            active,
            previous: None,
            ..self.clone()
        })
    }

    pub(super) fn receipts(&self) -> impl Iterator<Item = &Receipt> {
        std::iter::once(&self.active).chain(self.previous.iter())
    }
}
