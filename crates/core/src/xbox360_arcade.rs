//! Turn Xbox 360 Arcade packages, alone or carried on a game disc, into library
//! files named `<Name> [<title ID>].xbla`. The contents are copied unchanged, so
//! the emulator's own licence handling applies to them.

use crate::{AppError, Core, Result};
use marquee_media::xbox360::{self, Disc};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct ArcadeGame {
    pub name: String,
    pub title_id: String,
    pub file: PathBuf,
    /// False when the file was already there.
    pub added: bool,
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::new("XBOX360_ARCADE", message.into())
}

fn file_name(identity: &Disc) -> String {
    let name: String = identity
        .name
        .as_deref()
        .unwrap_or("Arcade game")
        .chars()
        .map(|c| if "/\\:*?\"<>|\0".contains(c) { ' ' } else { c })
        .collect();
    let name: String = name
        .trim()
        .trim_start_matches('.')
        .chars()
        .take(80)
        .collect();
    format!("{name} [{}].xbla", identity.title_id)
}

/// Copy `size` bytes at `offset` of `source` to a new file, never replacing one.
fn place(source: &Path, offset: u64, size: u64, out: &Path, identity: &Disc) -> Result<ArcadeGame> {
    let target = out
        .join(crate::intake::title_label(
            identity.name.as_deref().unwrap_or("Arcade game"),
            &identity.title_id,
        ))
        .join("game")
        .join(file_name(identity));
    let game = |added| ArcadeGame {
        name: identity.name.clone().unwrap_or_default(),
        title_id: identity.title_id.clone(),
        file: target.clone(),
        added,
    };
    if target.symlink_metadata().is_ok() {
        return Ok(game(false));
    }
    fs::create_dir_all(target.parent().expect("inside the title folder"))?;
    let mut input = File::open(source)?;
    input.seek(SeekFrom::Start(offset))?;
    let mut part = tempfile::Builder::new()
        .prefix(".arcade-")
        .suffix(".part")
        .tempfile_in(out)?;
    if io::copy(&mut input.take(size), part.as_file_mut())? != size {
        return Err(invalid("the source ended inside the package"));
    }
    part.as_file().sync_all()?;
    part.persist_noclobber(&target)
        .map_err(|e| AppError::from(e.error))?;
    Ok(game(true))
}

fn extract(source: &Path, out: &Path) -> Result<Vec<ArcadeGame>> {
    fs::create_dir_all(out)?;
    if xbox360::has_partition(source)? {
        let packages = xbox360::arcade_on_disc(source)?;
        if packages.is_empty() {
            return Err(invalid("this disc carries no Arcade packages"));
        }
        return packages
            .iter()
            .map(|p| place(source, p.offset, p.size, out, &p.identity))
            .collect();
    }
    let identity = xbox360::inspect(source)?;
    let size = fs::metadata(source)?.len();
    Ok(vec![place(source, 0, size, out, &identity)?])
}

impl Core {
    /// Add the Arcade games in `source` (a package, or a disc image carrying
    /// some) to the library folder `out`.
    pub fn add_xbox360_arcade(&self, source: &Path, out: &Path) -> Result<Vec<ArcadeGame>> {
        let games = extract(source, out)?;
        let out = marquee_platform::canonicalize(out)?;
        let listed = self
            .with_db(|db| db.list_roots())?
            .iter()
            .any(|r| r.system == "xbox360" && r.path == out);
        if !listed {
            let label = crate::catalog::by_id("xbox360")?.display_name;
            self.add_root("xbox360", out, Some(label))?;
        }
        self.scan(None, None)?;
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_is_added_once_under_its_own_name() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("0123ABCD");
        fs::write(&source, xbox360::test_package("Taxi: Game", 0x58410A34)).unwrap();
        let core = Core::open(Some(temp.path().join("data")), false).unwrap();
        let out = temp.path().join("arcade");
        let first = core.add_xbox360_arcade(&source, &out).unwrap();
        assert!(first[0].added);
        assert!(first[0].file.ends_with("Taxi  Game [58410A34].xbla"));
        assert!(!core.add_xbox360_arcade(&source, &out).unwrap()[0].added);
        let editions = core.snapshot().unwrap().editions;
        assert_eq!(editions.len(), 1);
        assert_eq!(editions[0].title, "Taxi: Game");
        assert!(out
            .join("Taxi Game [58410A34]/game")
            .join(first[0].file.file_name().unwrap())
            .is_file());
        assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    }
}
