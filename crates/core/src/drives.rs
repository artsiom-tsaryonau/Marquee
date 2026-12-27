//! Which disk something is on, by a name its owner knows. The name is remembered, so a
//! disk that is not connected can still be asked for.
use crate::error::Result;
use crate::Core;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::path::Path;

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Drive {
    /// Stays the same when the disk is connected again, or to another computer with the
    /// same system.
    pub id: String,
    pub name: String,
    pub bytes: u64,
}

impl Drive {
    pub(crate) fn valid(&self) -> bool {
        self.id.len() <= 40 && self.name.len() <= 300
    }
}

impl fmt::Display for Drive {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let gb = self.bytes as f64 / 1e9;
        match gb {
            _ if gb < 1.0 => write!(f, "{}", self.name),
            // As disks are sold: 931 GiB is "1 TB".
            _ if gb < 995.0 => write!(f, "{} ({gb:.0} GB)", self.name),
            _ => {
                let size = format!("{:.1}", gb / 1000.0);
                write!(f, "{} ({} TB)", self.name, size.trim_end_matches(".0"))
            }
        }
    }
}

pub(crate) fn ensure_tables(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS drives(folder TEXT PRIMARY KEY,id TEXT NOT NULL,
            name TEXT NOT NULL,bytes INTEGER NOT NULL);",
    )?;
    Ok(())
}

/// The disk of a folder and whether it is connected.
pub(crate) type Found = (Drive, bool);

/// The disks of many folders; each folder is looked at once.
pub(crate) struct Drives<'a> {
    core: &'a Core,
    known: HashMap<String, Drive>,
    seen: HashMap<String, Option<Found>>,
}

impl Drives<'_> {
    pub fn of(&mut self, folder: &Path) -> Option<Found> {
        let text = folder.to_str()?;
        if let Some(seen) = self.seen.get(text) {
            return seen.clone();
        }
        let there = folder
            .is_dir()
            .then(|| marquee_platform::volume(folder))
            .flatten()
            .map(|(id, name, bytes)| Drive {
                id: format!("{id:x}"),
                name,
                bytes,
            });
        let found = match there {
            Some(drive) => {
                if self.known.get(text) != Some(&drive) {
                    // Only a name to show: the list is right without it.
                    let _ = self.core.with_db(|db| {
                        db.conn.execute(
                            "INSERT OR REPLACE INTO drives(folder,id,name,bytes) VALUES(?1,?2,?3,?4)",
                            params![text, drive.id, drive.name, drive.bytes as i64],
                        )?;
                        Ok(())
                    });
                }
                Some((drive, true))
            }
            None => self.known.get(text).map(|drive| {
                // A folder that was deleted is not a disk that is away.
                let above = folder.ancestors().find(|above| above.is_dir());
                let above = above.and_then(marquee_platform::volume);
                let here = above.is_some_and(|(id, _, _)| format!("{id:x}") == drive.id);
                (drive.clone(), here)
            }),
        };
        self.seen.insert(text.to_owned(), found.clone());
        found
    }
}

impl Core {
    pub(crate) fn drives(&self) -> Result<Drives<'_>> {
        let known = self.with_db(|db| {
            let mut statement = db.conn.prepare("SELECT folder,id,name,bytes FROM drives")?;
            let rows = statement.query_map([], |r| {
                let drive = Drive {
                    id: r.get(1)?,
                    name: r.get(2)?,
                    bytes: r.get::<_, i64>(3)? as u64,
                };
                Ok((r.get(0)?, drive))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        Ok(Drives {
            core: self,
            known,
            seen: HashMap::new(),
        })
    }

    /// The disk of a game's files. A Windows game is a description; its files are where
    /// its program is.
    pub(crate) fn game_drive(drives: &mut Drives, file: &Path) -> Option<Found> {
        match crate::windows::read(file) {
            Ok(game) => drives.of(game.exe.parent()?),
            Err(_) => drives.of(file.parent()?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_is_remembered_when_it_is_away() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("library")), true).unwrap();
        let folder = temp.path().join("films");
        std::fs::create_dir(&folder).unwrap();
        let (drive, here) = core.drives().unwrap().of(&folder).unwrap();
        assert!(here && !drive.name.is_empty() && !drive.id.is_empty());
        std::fs::remove_dir(&folder).unwrap();
        assert_eq!(core.drives().unwrap().of(&folder), Some((drive, true)));
        // The same place, but the disk that was there is another one.
        core.with_db(|db| {
            db.conn.execute("UPDATE drives SET id='0'", [])?;
            Ok(())
        })
        .unwrap();
        let (_, here) = core.drives().unwrap().of(&folder).unwrap();
        assert!(!here);
        assert_eq!(core.drives().unwrap().of(&temp.path().join("other")), None);
        let named = |bytes| {
            let name = "Films".into();
            Drive {
                id: String::new(),
                name,
                bytes,
            }
            .to_string()
        };
        assert_eq!(named(1_000_202_039_296), "Films (1 TB)");
        assert_eq!(named(8_001_427_599_360), "Films (8 TB)");
        assert_eq!(named(500_105_736_192), "Films (500 GB)");
    }
}
