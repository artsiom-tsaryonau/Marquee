//! A PS4 game with an update folder beside it can start as the original or as
//! the updated version. Updates convert saves, so each version keeps its own.

use crate::db::Db;
use crate::error::Result;
use crate::model::{GameVersion, GameVersions};
use std::fs;
use std::path::{Path, PathBuf};

pub const BASE: &str = "base";
pub const UPDATE: &str = "update";
/// shadPS4's switch for starting a game without its update folder.
pub const IGNORE_UPDATE_ARG: &str = "--ignore-game-patch";

fn setting(edition_id: &str) -> String {
    format!("game_version.{edition_id}")
}

/// The update folder beside the folder that holds `eboot`, as shadPS4 finds it.
fn update_dir(eboot: &Path) -> Option<PathBuf> {
    let game = eboot.parent()?;
    let name = game.file_name()?.to_str()?;
    ["-UPDATE", "-patch"]
        .iter()
        .map(|suffix| game.with_file_name(format!("{name}{suffix}")))
        .find(|dir| dir.is_dir())
}

fn app_version(folder: &Path) -> Option<String> {
    let sfo = folder.join("sce_sys/param.sfo");
    if fs::metadata(&sfo).ok()?.len() > 1024 * 1024 {
        return None;
    }
    let version = crate::ps3::parse_sfo(&fs::read(sfo).ok()?)
        .ok()?
        .app_version?;
    // "01.69" reads as "1.69".
    Some(version.strip_prefix('0').unwrap_or(&version).to_string())
}

/// The versions to choose from, for a PS4 game that has an update.
pub fn available(db: &Db, edition_id: &str, eboot: &Path) -> Result<Option<GameVersions>> {
    let Some(update) = update_dir(eboot) else {
        return Ok(None);
    };
    let label = |folder: &Path, name: &str| match app_version(folder) {
        Some(version) => format!("{name} {version}"),
        None => name.to_string(),
    };
    let base = eboot.parent().unwrap_or(eboot);
    Ok(Some(GameVersions {
        selected: selected(db, edition_id)?.to_string(),
        options: vec![
            GameVersion {
                id: UPDATE.into(),
                label: label(&update, "Update"),
            },
            GameVersion {
                id: BASE.into(),
                label: label(base, "Original"),
            },
        ],
    }))
}

/// The update unless the owner chose the original.
fn selected(db: &Db, edition_id: &str) -> Result<&'static str> {
    Ok(match db.get_setting(&setting(edition_id))?.as_deref() {
        Some(BASE) => BASE,
        _ => UPDATE,
    })
}

pub fn select(db: &Db, edition_id: &str, version: &str) -> Result<()> {
    db.set_setting(&setting(edition_id), version)
}

/// Before a shadPS4 launch: put the chosen version's saves in place and say
/// whether the update must be ignored. `shadps4` is the emulator's data folder,
/// `versions` where the saves of the versions not in use are kept.
pub fn prepare(
    db: &Db,
    edition_id: &str,
    eboot: &Path,
    serial: &str,
    shadps4: &Path,
    versions: &Path,
) -> Result<bool> {
    // The serial names folders below, so take nothing but a plain title ID.
    if serial.is_empty() || !serial.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Ok(false);
    }
    let has_update = update_dir(eboot).is_some();
    let version = if has_update {
        selected(db, edition_id)?
    } else {
        BASE
    };
    switch_saves(shadps4, &versions.join(serial), serial, version)?;
    Ok(has_update && version == BASE)
}

/// Every folder shadPS4 writes for one title: saves of each user, and the
/// game's own downloaded data. Paths are relative to its data folder.
fn save_folders(root: &Path, serial: &str) -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from("download").join(serial)];
    if let Ok(users) = fs::read_dir(root.join("home")) {
        folders.extend(users.flatten().map(|user| {
            PathBuf::from("home")
                .join(user.file_name())
                .join("savedata")
                .join(serial)
        }));
    }
    folders.retain(|folder| root.join(folder).is_dir());
    folders
}

/// `store/active` names the version whose saves are in shadPS4's folders; the
/// others wait in `store/<version>`.
fn switch_saves(shadps4: &Path, store: &Path, serial: &str, version: &str) -> Result<()> {
    let marker = store.join("active");
    let active = match fs::read_to_string(&marker) {
        Ok(text) if text.trim() == BASE => BASE,
        Ok(_) => UPDATE,
        // Never recorded: shadPS4 has been applying any update there was.
        Err(_) => version,
    };
    fs::create_dir_all(store)?;
    if active != version {
        let from = store.join(active);
        let to = store.join(version);
        for folder in save_folders(shadps4, serial) {
            let kept = from.join(&folder);
            fs::create_dir_all(kept.parent().unwrap_or(&from))?;
            fs::rename(shadps4.join(&folder), kept)?;
        }
        if to.is_dir() {
            for folder in save_folders(&to, serial) {
                let live = shadps4.join(&folder);
                fs::create_dir_all(live.parent().unwrap_or(shadps4))?;
                fs::rename(to.join(&folder), live)?;
            }
            fs::remove_dir_all(&to)?;
        } else if version == UPDATE {
            // The first start of the update carries the progress over. The
            // original never gets a save the update may have converted.
            for folder in save_folders(&from, serial) {
                copy_tree(&from.join(&folder), &shadps4.join(&folder))?;
            }
        }
    }
    fs::write(marker, version)?;
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_version_keeps_its_own_saves() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("shadPS4");
        let store = dir.path().join("versions/CUSA00000");
        let save = live.join("home/1000/savedata/CUSA00000/progress");
        let read = || fs::read_to_string(&save).ok();
        let write = |text: &str| {
            fs::create_dir_all(save.parent().unwrap()).unwrap();
            fs::write(&save, text).unwrap();
        };
        let switch = |version| switch_saves(&live, &store, "CUSA00000", version).unwrap();

        write("original");
        switch(BASE);
        assert_eq!(read().as_deref(), Some("original"));
        // The update starts from a copy of the original's progress.
        switch(UPDATE);
        assert_eq!(read().as_deref(), Some("original"));
        write("converted");
        switch(BASE);
        assert_eq!(read().as_deref(), Some("original"));
        switch(UPDATE);
        assert_eq!(read().as_deref(), Some("converted"));
    }

    #[test]
    fn the_original_never_starts_from_the_updates_save() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("shadPS4");
        let store = dir.path().join("versions/CUSA00000");
        let save = live.join("download/CUSA00000/data");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::write(&save, "converted").unwrap();
        // Nothing recorded yet, so these are the update's.
        switch_saves(&live, &store, "CUSA00000", UPDATE).unwrap();
        switch_saves(&live, &store, "CUSA00000", BASE).unwrap();
        assert!(!save.exists());
        switch_saves(&live, &store, "CUSA00000", UPDATE).unwrap();
        assert_eq!(fs::read_to_string(&save).unwrap(), "converted");
    }
}
