//! The Unix names for what Windows calls something else, so that one source reads the
//! same everywhere. Apart from the rest because the standard library's own Windows
//! extensions use some of these names too.
use super::{EPOCH, STEPS};
use std::fs::{Metadata, OpenOptions};
use std::os::windows::fs::MetadataExt as _;

/// The Unix names for options that Windows has under others.
pub trait OpenOptionsExt {
    /// Windows has no mode bits. A new file takes the access list of its folder; one
    /// that must be private outside a private folder also needs [`restrict`](super::restrict).
    fn mode(&mut self, mode: u32) -> &mut Self;
    fn custom_flags(&mut self, flags: i32) -> &mut Self;
}

impl OpenOptionsExt for OpenOptions {
    fn mode(&mut self, _mode: u32) -> &mut Self {
        self
    }
    fn custom_flags(&mut self, flags: i32) -> &mut Self {
        std::os::windows::fs::OpenOptionsExt::custom_flags(self, flags as u32)
    }
}

pub trait MetadataExt {
    /// Whole seconds since 1970, and the rest in nanoseconds.
    fn mtime(&self) -> i64;
    fn mtime_nsec(&self) -> i64;
    /// Windows does not report the time of the last change of any kind here: this is
    /// the later of when the file was created and when it was last written.
    fn ctime(&self) -> i64;
    fn ctime_nsec(&self) -> i64;
    /// Only what Windows has to say: a folder, or a file that may be written or not.
    fn mode(&self) -> u32;
}

fn changed(meta: &Metadata) -> i64 {
    meta.creation_time().max(meta.last_write_time()) as i64 - EPOCH
}

impl MetadataExt for Metadata {
    fn mtime(&self) -> i64 {
        (self.last_write_time() as i64 - EPOCH).div_euclid(STEPS)
    }
    fn mtime_nsec(&self) -> i64 {
        (self.last_write_time() as i64 - EPOCH).rem_euclid(STEPS) * 100
    }
    fn ctime(&self) -> i64 {
        changed(self).div_euclid(STEPS)
    }
    fn ctime_nsec(&self) -> i64 {
        changed(self).rem_euclid(STEPS) * 100
    }
    fn mode(&self) -> u32 {
        match (self.is_dir(), self.permissions().readonly()) {
            (true, _) => 0o040755,
            (false, false) => 0o100644,
            (false, true) => 0o100444,
        }
    }
}
