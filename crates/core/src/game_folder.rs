//! What makes `library/<platform>/<Title [ID]>/` complete beside `game/`: its
//! description (`marquee.json`) and the settings this title has in its emulator
//! (`config/`). Also the move of an emulator's install into such a folder.

use crate::paths::Paths;
use crate::{Core, Result};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The 16-digit program ID in the header of a 3DS cartridge dump.
fn n3ds_id(image: &Path) -> Option<String> {
    let mut header = [0u8; 0x110];
    fs::File::open(image).ok()?.read_exact(&mut header).ok()?;
    (&header[0x100..0x104] == b"NCSD").then(|| {
        let id = u64::from_le_bytes(header[0x108..0x110].try_into().expect("eight bytes"));
        format!("{id:016X}")
    })
}

/// The settings files an emulator keeps for one title: the name each has below
/// `config/`, and where the emulator reads it. Only these are ever packaged or
/// written back.
pub(crate) fn title_settings(
    paths: &Paths,
    platform: &str,
    title_id: &str,
    entry: &str,
    program: Option<&Path>,
) -> Vec<(String, PathBuf)> {
    let found = match platform {
        // RPCS3 names a game's settings by the ID in PARAM.SFO, which is not
        // always the folder it is installed in.
        "ps3" if !title_id.is_empty() => Some((
            "rpcs3/xdg-config/rpcs3",
            format!(
                "custom_configs/config_{}.yml",
                program
                    .and_then(crate::library::ps3_folder_param)
                    .map_or_else(|| title_id.replace('-', ""), |m| m.title_id),
            ),
        )),
        "ps4" if !title_id.is_empty() => Some((
            "shadps4/xdg-data/shadPS4",
            format!("custom_configs/{title_id}.json"),
        )),
        "switch" => crate::packages::switch_id(entry)
            .map(|id| ("eden/xdg-config/eden", format!("custom/{id:016X}.ini"))),
        "3ds" => program
            .and_then(n3ds_id)
            .map(|id| ("azahar/xdg-config/azahar-emu", format!("custom/{id}.ini"))),
        _ => None,
    };
    found
        .map(|(home, name)| {
            let path = paths.data_dir.join(home).join(&name);
            (name, path)
        })
        .into_iter()
        .collect()
}

/// `<title>` for a game file inside `library/<platform>/<title>/game/`, also
/// when the path goes through an emulator's link.
fn title_dir(program: &Path, platform: &str) -> Option<PathBuf> {
    let real = marquee_platform::canonicalize(program).ok()?;
    let game = real.ancestors().find(|dir| {
        let platform_dir = dir.parent().and_then(Path::parent);
        dir.file_name().is_some_and(|n| n == "game")
            && platform_dir.is_some_and(|p| {
                p.file_name().is_some_and(|n| n == platform)
                    && p.parent()
                        .and_then(Path::file_name)
                        .is_some_and(|n| n == "library")
            })
    })?;
    game.parent().map(Path::to_path_buf)
}

impl Core {
    /// Write `marquee.json` and `config/` into each game folder of the library
    /// layout. Without `refresh`, folders that are already described are left.
    /// A game that cannot be packaged is passed over.
    pub fn describe_games(&self, refresh: bool) -> Result<Vec<PathBuf>> {
        let snapshot = self.snapshot()?;
        let mut described = Vec::new();
        for edition in &snapshot.editions {
            let Some(media) = snapshot
                .media
                .iter()
                .find(|m| m.edition_id == edition.id && m.available)
            else {
                continue;
            };
            let Some(folder) = title_dir(&media.path, &edition.system) else {
                continue;
            };
            let target = folder.join("marquee.json");
            if described.contains(&folder) || (!refresh && target.is_file()) {
                continue;
            }
            let Ok(manifest) = self.describe_edition(&edition.id) else {
                continue;
            };
            // Without hashes: the files are right here.
            fs::write(&target, serde_json::to_string_pretty(&manifest)?)?;
            let settings = title_settings(
                &self.paths,
                &manifest.platform,
                &manifest.title_id,
                &manifest.entry,
                Some(&media.path),
            );
            for (name, live) in settings {
                let copy = folder.join("config").join(name);
                if live.is_file() {
                    fs::create_dir_all(copy.parent().expect("below config/"))?;
                    fs::copy(&live, &copy)?;
                } else if copy.is_file() {
                    fs::remove_file(&copy)?;
                }
            }
            described.push(folder);
        }
        Ok(described)
    }

    /// Move a game an emulator has just installed into the library and leave the
    /// emulator a link to it. Without a library folder for the system, or across
    /// disks, the install stays where it is.
    pub(crate) fn adopt_install(
        &self,
        system: &str,
        installed: &Path,
        title: &str,
        title_id: &str,
    ) -> Result<Option<PathBuf>> {
        if !fs::symlink_metadata(installed)?.is_dir() {
            return Ok(None);
        }
        let Some(root) = self
            .snapshot()?
            .roots
            .into_iter()
            .map(|r| r.path)
            .find(|p| {
                p.is_dir()
                    && p.file_name().is_some_and(|n| n == system)
                    && p.parent()
                        .and_then(Path::file_name)
                        .is_some_and(|n| n == "library")
            })
        else {
            return Ok(None);
        };
        let folder = root.join(crate::intake::title_label(title, title_id));
        let game = folder.join("game");
        if game.symlink_metadata().is_ok() {
            return Ok(None);
        }
        fs::create_dir_all(&folder)?;
        if fs::rename(installed, &game).is_err() {
            let _ = fs::remove_dir(&folder);
            return Ok(None);
        }
        if let Err(error) = marquee_platform::symlink(&game, installed) {
            fs::rename(&game, installed)?;
            return Err(error.into());
        }
        Ok(Some(game))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps3_settings_follow_the_title_id_not_the_install_folder() {
        let temp = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(temp.path().join("data"))).unwrap();
        let usrdir = temp.path().join("NPEB00002/USRDIR");
        fs::create_dir_all(&usrdir).unwrap();
        fs::write(usrdir.join("EBOOT.BIN"), b"program").unwrap();
        let sfo = crate::ps3::tests::sfo(&[
            ("CATEGORY", "HG"),
            ("TITLE", "Game"),
            ("TITLE_ID", "BLES00001"),
        ]);
        fs::write(temp.path().join("NPEB00002/PARAM.SFO"), sfo).unwrap();
        let settings = title_settings(
            &paths,
            "ps3",
            "NPEB00002",
            "USRDIR/EBOOT.BIN",
            Some(&usrdir.join("EBOOT.BIN")),
        );
        assert_eq!(settings[0].0, "custom_configs/config_BLES00001.yml");
    }

    #[test]
    fn an_install_moves_into_the_library_and_the_emulator_keeps_a_link() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("data")), false).unwrap();
        let installed = temp.path().join("hdd/game/NPEB00001");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("data"), b"x").unwrap();
        // No library folder yet: it stays.
        assert!(core
            .adopt_install("ps3", &installed, "A: Game", "NPEB00001")
            .unwrap()
            .is_none());
        let root = temp.path().join("library/ps3");
        fs::create_dir_all(&root).unwrap();
        core.add_root("ps3", root, None).unwrap();
        let game = core
            .adopt_install("ps3", &installed, "A: Game", "NPEB00001")
            .unwrap()
            .unwrap();
        assert!(game.ends_with("library/ps3/A Game [NPEB00001]/game"));
        assert!(installed.is_symlink());
        assert_eq!(fs::read(installed.join("data")).unwrap(), b"x");
    }
}
