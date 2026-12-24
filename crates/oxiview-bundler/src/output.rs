//! Stage only newly created files beside their final names. Hard links
//! publish each complete artifact without overwriting a concurrent release.

use crate::{Error, invalid};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

pub(super) struct Output {
    temp: PathBuf,
    pub(super) path: PathBuf,
}
impl Output {
    pub(super) fn create(dir: &Path, name: &str) -> Result<(Self, File), Error> {
        let path = dir.join(name);
        if path.try_exists()? {
            return Err(invalid(format!("refusing to overwrite {}", path.display())));
        }
        let nonce = getrandom::u64().map_err(|_| invalid("secure randomness unavailable"))?;
        let suffix = path.extension().and_then(|s| s.to_str()).unwrap_or("tmp");
        let temp = dir.join(format!(".oxiview-{nonce:016x}.{suffix}"));
        let handle = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&temp)?;
        Ok((Self { temp, path }, handle))
    }
    pub(super) fn staged(&self) -> &Path {
        &self.temp
    }
    pub(super) fn name(&self) -> Result<&str, Error> {
        self.path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("invalid output name"))
    }
    pub(super) fn open(&self) -> Result<File, Error> {
        Ok(File::open(&self.temp)?)
    }
    pub(super) fn publish(&self) -> Result<PathBuf, Error> {
        fs::hard_link(&self.temp, &self.path)?;
        Ok(self.path.clone())
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.temp);
    }
}
