//! One folder with a game that its owner points at: the game itself, or only its
//! installer. An installer is listed as a game that is not installed, with the place it
//! is kept in; nothing is started or unpacked.
use crate::downloads::{installed_in, title_of};
use crate::error::{AppError, Result};
use crate::{Core, EventSink};
use rusqlite::params;
use serde::Serialize;
use std::fs;
use std::path::Path;

/// Folders below the chosen one that are looked into for an installer.
const DEPTH: usize = 2;
const PACKED: [&str; 9] = ["iso", "mds", "mdf", "nrg", "rar", "7z", "zip", "msi", "001"];
/// Words that say who packed a game, and what follows them.
const PACKERS: [&str; 9] = [
    "repack",
    "steamrip",
    "codex",
    "plaza",
    "hoodlum",
    "gog",
    "by xatab",
    "rutracker edition",
    "obsidian edition",
];

#[derive(Debug, Serialize, PartialEq)]
pub struct AddedFolder {
    pub names: Vec<String>,
    /// `false`: only an installer was found.
    pub installed: bool,
    /// The library had it before.
    pub known: bool,
    pub drive: Option<String>,
}

fn invalid(message: &str) -> AppError {
    AppError::new("WINDOWS", message)
}

fn is_installer(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let Some((stem, ending)) = name.rsplit_once('.') else {
        return false;
    };
    PACKED.contains(&ending)
        || ending == "exe" && (stem.starts_with("setup") || stem.starts_with("install"))
}

/// `Moon.exe` with `Moon-1.bin` beside it unpacks the game.
pub(crate) fn unpacks(folder: &Path, program: &str) -> bool {
    let stem = &program[..program.len().saturating_sub(4)];
    folder.join(format!("{stem}-1.bin")).is_file()
}

/// Kept in a folder for installers, whatever it looks like.
fn kept_as_installer(path: &Path) -> bool {
    path.ancestors().skip(1).any(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("installers"))
    })
}

fn holds_installer(folder: &Path, depth: usize) -> bool {
    let entries: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    let kind = |e: &fs::DirEntry| e.file_type().ok();
    entries.iter().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        kind(e).is_some_and(|k| k.is_file()) && (is_installer(&name) || unpacks(folder, &name))
    }) || depth > 0
        && entries
            .iter()
            .any(|e| kind(e).is_some_and(|k| k.is_dir()) && holds_installer(&e.path(), depth - 1))
}

/// `Moon.Base.2.SteamRip.LP`, `Moon Base 2 [x RePack]` and `Moon Base 2 by xatab` are
/// `Moon Base 2`.
fn release_name(name: &str) -> String {
    let spaced = match name.contains(' ') {
        true => name.to_owned(),
        false => name.replace(['.', '_'], " "),
    };
    // Lower case letter by letter, so that both have the same places.
    let lower = spaced.to_ascii_lowercase();
    let cut = PACKERS
        .iter()
        .filter_map(|word| {
            let at = lower.find(word)?;
            let apart = !lower[..at].ends_with(|c: char| c.is_alphanumeric());
            // `[qoob RePack]` begins at the bracket.
            let open = lower[..at]
                .rfind('[')
                .filter(|o| !lower[*o..at].contains(']'));
            (at > 0 && apart).then_some(open.unwrap_or(at))
        })
        .filter(|at| *at > 0)
        .min()
        .unwrap_or(spaced.len());
    let short = spaced[..cut].trim_end_matches([' ', '-', '_', '.', '[', '(']);
    match short.trim() {
        "" => name.to_owned(),
        short => short.to_owned(),
    }
}

impl Core {
    /// Add the game in `path`, or list it as not installed when that is an installer.
    pub fn add_game_folder(&self, path: &Path, name: Option<&str>) -> Result<AddedFolder> {
        let path = marquee_platform::canonicalize(path)?;
        if path.parent().is_none() {
            return Err(invalid("Choose one game's folder, not the whole disk"));
        }
        let own = path.file_name().unwrap_or_default().to_string_lossy();
        let own = match path.is_file() {
            true => path.file_stem().unwrap_or_default().to_string_lossy(),
            false => own,
        };
        let programs = match cfg!(windows) && path.is_dir() {
            true => installed_in(&path),
            false => Vec::new(),
        };
        let mut drives = self.drives()?;
        let drive = drives
            .of(match path.is_dir() {
                true => &path,
                false => path.parent().unwrap_or(&path),
            })
            .map(|(drive, _)| drive.to_string());
        let kept = kept_as_installer(&path) && !programs.is_empty();
        if !programs.is_empty() && !kept {
            let (names, known) = self.add_programs(programs, name)?;
            if !known {
                self.scan(None, None)?;
            }
            return Ok(AddedFolder {
                names,
                installed: true,
                known,
                drive,
            });
        }
        let installer = match path.is_file() {
            true => is_installer(&path.file_name().unwrap_or_default().to_string_lossy()),
            false => kept || holds_installer(&path, DEPTH),
        };
        if !installer {
            return Err(invalid("There is no game and no installer in this folder"));
        }
        let title = name.map_or_else(|| release_name(&own), str::to_owned);
        let snapshot = self.snapshot()?;
        let same = snapshot.editions.iter().find(|e| {
            e.system == "windows"
                && e.wanted.is_none()
                && crate::romart::names_agree(&title, &title_of(&e.title))
        });
        let (names, known) = match same {
            // The installer of a game that is installed.
            Some(game) => (vec![game.title.clone()], true),
            None => {
                let id = self.add_wanted("windows", &title, "owned")?;
                let text = path
                    .to_str()
                    .ok_or_else(|| invalid("This folder's name is not readable text"))?;
                self.with_db(|db| {
                    db.conn.execute(
                        "UPDATE wanted SET path=?2,status='owned' WHERE edition_id=?1",
                        params![id, text],
                    )?;
                    Ok(())
                })?;
                (vec![title], false)
            }
        };
        self.events.emit(crate::CoreEvent::LibraryChanged);
        Ok(AddedFolder {
            names,
            installed: known,
            known,
            drive,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_who_packed_them() {
        for (name, expected) in [
            ("Moon.Base.2.SteamRip.LP", "Moon Base 2"),
            ("Moon.Base.HD.Collection.CODEX", "Moon Base HD Collection"),
            ("Moon Base 4 [qoob RePack]", "Moon Base 4"),
            ("Moon Base by xatab", "Moon Base"),
            ("Moon.Base-GOG", "Moon Base"),
            ("Moon Base", "Moon Base"),
            ("GOG", "GOG"),
            ("Magogian Nights", "Magogian Nights"),
        ] {
            assert_eq!(release_name(name), expected);
        }
    }

    #[test]
    fn an_installer_is_listed_as_not_installed_until_the_game_is_there() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("library")), true).unwrap();
        let put = |file: &str| {
            let file = temp.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"x").unwrap();
        };
        put("disk/Moon.Base.SteamRip.LP/data-1.bin");
        put("disk/Moon.Base.SteamRip.LP/Setup.exe");
        put("disk/Notes/readme.txt");
        put("disk/Sun Base/image/sun.iso");
        // A disc image with its patch is not an installed game.
        put("disk/Star Base/star.iso");
        put("disk/Star Base/star_110.exe");
        let add = |name: &str| core.add_game_folder(&temp.path().join("disk").join(name), None);
        let moon = add("Moon.Base.SteamRip.LP").unwrap();
        assert_eq!(
            (moon.names, moon.installed),
            (vec!["Moon Base".into()], false)
        );
        assert!(moon.drive.is_some());
        for name in ["Sun Base", "Star Base"] {
            assert!(!add(name).unwrap().installed, "{name}");
        }
        assert!(add("Notes").is_err());
        add("Sun Base").unwrap();
        let editions = core.snapshot().unwrap().editions;
        assert_eq!(editions.len(), 3);
        let moon = editions.iter().find(|e| e.title == "Moon Base").unwrap();
        assert_eq!(moon.wanted.as_deref(), Some("owned"));
        assert!(moon.installer.as_ref().unwrap().is_dir());
        let id = moon.id.clone();
        if cfg!(windows) {
            // Installed and pointed at: the same entry becomes playable.
            put("games/Moon Base/MoonBase.exe");
            let game = temp.path().join("games/Moon Base");
            assert!(core.add_game_folder(&game, None).unwrap().installed);
            assert!(core.add_game_folder(&game, None).unwrap().known);
            let editions = core.snapshot().unwrap().editions;
            let moon = editions.iter().find(|e| e.id == id).unwrap();
            assert!(moon.wanted.is_none() && moon.installer.is_none() && !moon.missing);
            assert_eq!(editions.len(), 3);
            // Unpacked, but kept with the installers; and an installer named like the game.
            put("installers/Comet/Comet.exe");
            put("disk/Rally/Rally.exe");
            put("disk/Rally/Rally-1.bin");
            for name in ["../installers/Comet", "Rally"] {
                assert!(!add(name).unwrap().installed, "{name}");
            }
            // Its installer is known to belong to it.
            assert!(add("Moon.Base.SteamRip.LP").unwrap().known);
        }
    }
}
