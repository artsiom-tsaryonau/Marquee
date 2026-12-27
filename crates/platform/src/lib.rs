//! What Marquee needs from the operating system, behind one set of names.
//!
//! On Linux and macOS these are the standard library's Unix extensions and the
//! system calls Marquee has always used. On Windows each one is the nearest
//! equivalent with the same promise; where the promise differs, the item says so.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{names::*, *};

/// Which file or directory a path is, however it is spelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileId {
    pub device: u64,
    pub inode: u64,
}

mod limited;
pub use limited::Limited;

/// For tests that plant a link to a file. Windows allows that only with Developer
/// Mode or an administrator; without either this says so and returns false, and the
/// test leaves that part out. Everywhere else a link that fails is a failed test.
#[doc(hidden)]
pub fn plant_link(target: impl AsRef<std::path::Path>, link: impl AsRef<std::path::Path>) -> bool {
    match symlink(target, link) {
        Ok(()) => true,
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(1314) => {
            eprintln!("skipped: links to files need Windows' Developer Mode");
            false
        }
        Err(e) => panic!("no link: {e}"),
    }
}

/// A path inside a game, package or folder as text that means the same on every
/// computer: with `/` between its parts.
pub fn portable(relative: &std::path::Path) -> String {
    let text = relative.to_string_lossy();
    match cfg!(windows) {
        true => text.replace('\\', "/"),
        false => text.into_owned(),
    }
}

/// A program's file name here: `marquee-manager`, or `marquee-manager.exe`.
pub fn program_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

#[cfg(test)]
mod tests;
