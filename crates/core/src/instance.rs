use crate::error::{AppError, Result};
use std::fs::{File, OpenOptions};
use std::path::Path;

pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    pub fn acquire(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        if !marquee_platform::try_lock(&file) {
            return Err(AppError::new(
                "INSTANCE_BUSY",
                "Marquee is already running with this data directory",
            ));
        }
        Ok(Self { _file: file })
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // Explicitly unlock: a concurrent fork may briefly inherit this open file
        // description before exec closes it. That child must not extend our lease.
        marquee_platform::unlock(&self._file);
    }
}
