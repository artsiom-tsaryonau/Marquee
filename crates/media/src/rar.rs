//! RAR adapter over `unrar-rs`, a decoder written in Rust. It lists entries,
//! refuses what Marquee will not unpack and streams one entry's bytes into a
//! file the caller opened. The library never creates anything on disk here,
//! and its cleaned names are not used: callers check the stored name.
use crate::error::{AppError, Result};
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use unrar_rs::types::IndexedMemberInfo;
use unrar_rs::{Limits, RarArchive};

/// Enough to hold the signature and the main header, which says whether the
/// file is one volume of a set.
const HEAD_BYTES: u64 = 64 * 1024;
/// The largest dictionary an entry may ask the decoder to allocate.
const MAX_DICTIONARY: u64 = 1 << 30;

pub(crate) struct Archive {
    inner: RarArchive,
    entries: Vec<IndexedMemberInfo>,
    /// The entry `next` returns after this one.
    next: usize,
    /// Entries before this one have been decoded. In a solid archive each entry
    /// needs those before it, so skipping only decodes when a later one is read.
    decoded: usize,
}

pub(crate) struct Header {
    /// As stored in the archive, not cleaned.
    pub name: String,
    pub size: u64,
    pub directory: bool,
    /// None when the archive records another kind of hash.
    pub crc32: Option<u32>,
}

fn format_error(detail: impl std::fmt::Display) -> AppError {
    AppError::new("INTAKE_FORMAT", format!("RAR read failed: {detail}"))
}

fn unsupported() -> AppError {
    AppError::new(
        "INTAKE_FORMAT",
        "Encrypted or multi-volume RAR archives are not supported",
    )
}

/// A fault inside the decoder on a malformed archive is a bad archive, not a
/// reason to take the worker down.
fn guard<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(format_error("the decoder could not handle this archive")))
}

fn is_volume(path: &Path) -> Result<bool> {
    let mut head = Vec::new();
    File::open(path)?.take(HEAD_BYTES).read_to_end(&mut head)?;
    let walk =
        RarArchive::parse_volume_facts_walk(Cursor::new(head), None).map_err(format_error)?;
    Ok(walk.facts.is_volume)
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        guard(|| {
            let file = File::open(path)?;
            let mut inner = RarArchive::open(file).map_err(format_error)?;
            if is_volume(path)? || inner.metadata().is_encrypted {
                return Err(unsupported());
            }
            let mut limits = Limits::default();
            limits.max_dict_size = MAX_DICTIONARY;
            inner.set_limits(limits);
            let entries = inner.indexed_member_infos();
            Ok(Self {
                inner,
                entries,
                next: 0,
                decoded: 0,
            })
        })
    }

    pub fn next(&mut self) -> Result<Option<Header>> {
        let Some(entry) = self.entries.get(self.next) else {
            return Ok(None);
        };
        let info = &entry.info;
        if info.is_encrypted || !entry.extractable {
            return Err(unsupported());
        }
        // An unknown redirection type sets no flag but still names a target.
        // RAR4 Unix modes mark links in the low bits of the attributes.
        if info.is_symlink
            || info.is_hardlink
            || info.is_file_copy
            || info.link_target.is_some()
            || info.attributes.0 & 0o170000 == 0o120000
        {
            return Err(AppError::new(
                "INTAKE_UNSAFE",
                "RAR links and redirection entries are not supported",
            ));
        }
        // A replacement character means the stored name could not be decoded.
        if info.raw_name.contains('\u{fffd}') {
            return Err(AppError::new(
                "INTAKE_UNSAFE",
                "RAR filename is not valid Unicode",
            ));
        }
        let size = match info.unpacked_size {
            Some(size) => size,
            None if info.is_directory => 0,
            None => return Err(format_error("an entry does not declare its size")),
        };
        self.next += 1;
        Ok(Some(Header {
            name: info.raw_name.clone(),
            size,
            directory: info.is_directory,
            crc32: info.crc32,
        }))
    }

    /// Leave the entry `next` just returned unread.
    pub fn skip(&mut self) -> Result<()> {
        Ok(())
    }

    /// Stream the entry `next` just returned into `file`: exactly `size` bytes,
    /// checked against the archive's checksum.
    pub fn write(&mut self, file: &mut File, size: u64) -> Result<()> {
        let index = self
            .next
            .checked_sub(1)
            .ok_or_else(|| format_error("no entry is selected"))?;
        guard(|| {
            while self.decoded < index {
                let earlier = self.decoded;
                if !self.entries[earlier].info.is_directory {
                    self.inner
                        .by_index(earlier)
                        .and_then(|entry| entry.skip())
                        .map_err(format_error)?;
                }
                self.decoded += 1;
            }
            let mut output = Limited {
                file,
                remaining: size,
                exceeded: false,
                io: None,
            };
            let result = self
                .inner
                .by_index(index)
                .and_then(|entry| entry.copy_to(&mut output));
            self.decoded = index + 1;
            if output.exceeded {
                return Err(AppError::new(
                    "INTAKE_LIMIT",
                    "An entry unpacked to more than its declared size",
                ));
            }
            if let Some(err) = output.io {
                return Err(err.into());
            }
            result.map_err(format_error)?;
            if output.remaining != 0 {
                return Err(format_error("an entry ended before its declared size"));
            }
            output.file.flush()?;
            Ok(())
        })
    }
}

/// Writes at most the declared number of bytes.
struct Limited<'a> {
    file: &'a mut File,
    remaining: u64,
    exceeded: bool,
    io: Option<std::io::Error>,
}

impl Write for Limited<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            self.exceeded = true;
            return Err(std::io::Error::other("over the declared size"));
        }
        if let Err(err) = self.file.write_all(bytes) {
            let kind = err.kind();
            self.io = Some(err);
            return Err(kind.into());
        }
        self.remaining -= bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_written_past_the_declared_size() {
        let mut file = tempfile::tempfile().unwrap();
        let mut output = Limited {
            file: &mut file,
            remaining: 2,
            exceeded: false,
            io: None,
        };
        assert!(output.write(b"abc").is_err());
        assert!(output.exceeded);
        assert_eq!(file.metadata().unwrap().len(), 0);
    }
}
