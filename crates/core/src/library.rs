use crate::catalog;
use crate::db::{now_rfc3339, Db};
use crate::error::{path_display, AppError, Result};
use crate::iso::identify_disc_iso;
use crate::model::{
    Edition, LibraryRoot, LibrarySnapshot, MediaFile, MediaKind, RootKind, RootStatus, ScanReport,
    SkipCount,
};
use crate::runners;
use marquee_platform::MetadataExt;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn add_root(db: &Db, path: &Path, system: &str, label: Option<&str>) -> Result<LibraryRoot> {
    // Validates the system id against the shipped descriptors.
    let descriptor = catalog::by_id(system)?;
    let canonical = marquee_platform::canonicalize(path).map_err(|_| {
        AppError::new(
            "ROOT_OFFLINE",
            format!("folder not found: {}", path_display(path)),
        )
        .with_context(json!({ "path": path_display(path) }))
    })?;
    if !canonical.is_dir() {
        return Err(AppError::new(
            "ROOT_OFFLINE",
            format!("not a folder: {}", path_display(&canonical)),
        ));
    }
    if let Some((id, _)) = db.root_by_path(&canonical)? {
        let roots = snapshot_roots(db)?;
        let existing = roots
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| AppError::new("DB", "root vanished"))?;
        if existing.system != system {
            return Err(AppError::new("ROOT_SYSTEM_CONFLICT", format!("This folder is already registered as {}. Choose its existing category or a different folder; its games and history were kept.", existing.system)));
        }
        return Ok(existing);
    }
    // Offline storage relocation retains the registered path as a compatibility
    // link. Re-adding its physical destination must keep that root and its media
    // identities rather than scanning the same games under new absolute paths.
    for existing in snapshot_roots(db)? {
        if marquee_platform::canonicalize(&existing.path).ok().as_ref() == Some(&canonical) {
            if existing.system != system {
                return Err(AppError::new("ROOT_SYSTEM_CONFLICT", format!("This folder is already registered as {}. Choose its existing category or a different folder; its games and history were kept.", existing.system)));
            }
            return Ok(existing);
        }
    }
    let id = Uuid::new_v4().to_string();
    db.upsert_root(&id, &canonical, "folder", &descriptor.id, label)?;
    Ok(LibraryRoot {
        id,
        path: canonical,
        kind: RootKind::Folder,
        system: descriptor.id,
        label: label.map(str::to_string),
        status: RootStatus::Online,
        last_scan_at: None,
    })
}

pub fn scan_root(db: &Db, root_id: Option<&str>) -> Result<ScanReport> {
    let roots = snapshot_roots(db)?;
    let selected: Vec<LibraryRoot> = match root_id {
        Some(id) => roots.into_iter().filter(|r| r.id == id).collect(),
        None => roots,
    };
    if selected.is_empty() {
        return Err(AppError::new(
            "ROOT_OFFLINE",
            "no library folder configured",
        ));
    }
    let mut report = ScanReport::default();
    let mut skip_map: BTreeMap<String, u32> = BTreeMap::new();
    for root in &selected {
        if !root.path.is_dir() {
            return Err(AppError::new(
                "ROOT_OFFLINE",
                format!(
                    "library folder is not available: {}",
                    path_display(&root.path)
                ),
            )
            .with_context(json!({ "root_id": root.id, "path": path_display(&root.path) })));
        }
        let descriptor = catalog::by_id(&root.system)?;
        walk_dir(db, &root.path, &descriptor, &mut report, &mut skip_map)?;
        db.update_scan_time(&root.id, &now_rfc3339())?;
    }
    report.skipped_by_kind = skip_map
        .into_iter()
        .map(|(kind, count)| SkipCount { kind, count })
        .collect();
    report.skipped_unsupported = report.skipped_by_kind.iter().map(|s| s.count).sum();
    report.missing = snapshot_media(db)?.iter().filter(|m| !m.available).count() as u32;
    Ok(report)
}

/// Drop library entries whose files are gone, keeping any with play history, a
/// favourite mark or a custom title (those stay and show as missing).
pub fn prune_missing(db: &Db) -> Result<u32> {
    let mut removed = 0;
    for edition in snapshot_editions(db)? {
        let file_gone = find_media_for_edition(db, &edition.id)?.is_none_or(|m| !m.path.exists());
        if edition.missing && file_gone && db.delete_unplayed_edition(&edition.id)? {
            removed += 1;
        }
    }
    Ok(removed)
}

fn walk_dir(
    db: &Db,
    dir: &Path,
    descriptor: &catalog::SystemDescriptor,
    report: &mut ScanReport,
    skip_map: &mut BTreeMap<String, u32>,
) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let mut meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        // Symlinked disc images are common (one folder pointing at another drive).
        // Follow links to files only; linked folders stay skipped so a loop cannot recurse forever.
        if meta.file_type().is_symlink() {
            match fs::metadata(&path) {
                Ok(target) if target.is_file() => meta = target,
                _ => continue,
            }
        }
        if meta.is_dir() {
            if descriptor.id == "ps4" && is_ps4_overlay(&path) {
                continue; // shadPS4 loads it on top of its base game.
            }
            // A PS5 game folder can hold hundreds of thousands of files: take
            // its eboot.bin and look no further.
            if descriptor.id == "ps5" {
                let eboot = path.join("eboot.bin");
                if let (Some(_), Ok(meta)) = (ps5_param(&eboot), fs::metadata(&eboot)) {
                    report.scanned += 1;
                    ingest_disc(db, &eboot, &meta, descriptor, MediaKind::Rom, report)?;
                    continue;
                }
            }
            walk_dir(db, &path, descriptor, report, skip_map)?;
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if descriptor.id == "neogeo" && entry.file_name().eq_ignore_ascii_case("neogeo.zip") {
            continue; // Firmware is a dependency, not a playable game.
        }
        // A prepared PS4 game is its eboot.bin beside sce_sys/param.sfo; other .bin
        // files in the folder are game data.
        if descriptor.id == "ps4" && ps4_param(&path).is_none() {
            continue;
        }
        // Likewise a PS3 game in a folder (installed or a dumped disc): only
        // its EBOOT.BIN, and not for updates or DLC.
        if descriptor.id == "ps3"
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
            && ps3_folder_param(&path).is_none()
        {
            continue;
        }
        // A game installed in Vita3K is `app/<title ID>/eboot.bin`.
        if descriptor.id == "vita" && vita_installed_param(&path).is_none() {
            continue;
        }
        if descriptor.id == "renpy" && !is_renpy_start_script(&path) {
            continue; // Libraries inside a game ship shell scripts of their own.
        }
        // Other .bin files outside a PS5 game folder's entry are data.
        if descriptor.id == "ps5" && ps5_param(&path).is_none() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        // Only extensions this system knows about count toward the report, so a
        // stray README or cover PNG is silent rather than "unsupported".
        if !descriptor.supports_extension(&ext) && !descriptor.skips_extension(&ext) {
            continue;
        }
        report.scanned += 1;
        if !descriptor.supports_extension(&ext) {
            *skip_map.entry(ext).or_default() += 1;
            continue;
        }
        let Some(kind) = MediaKind::for_system_extension(&descriptor.id, &ext) else {
            *skip_map.entry(ext).or_default() += 1;
            continue;
        };
        if let Err(err) = ingest_disc(db, &path, &meta, descriptor, kind, report) {
            if err.code == "DB" {
                return Err(err);
            }
            report
                .warnings
                .push(format!("{}: {}", path_display(&path), err.message));
        }
    }
    Ok(())
}

fn ingest_disc(
    db: &Db,
    path: &Path,
    meta: &fs::Metadata,
    descriptor: &catalog::SystemDescriptor,
    kind: MediaKind,
    report: &mut ScanReport,
) -> Result<()> {
    let mtime = meta.mtime();
    let size = meta.len() as i64;
    let existing = db.media_by_path(path)?;
    // An installed PS3 or Vita game lives in the library and its emulator holds
    // a link to it, so one file has two paths. It is still one game.
    if existing.is_none() && known_by_another_path(db, path)? {
        report.updated += 1;
        return Ok(());
    }
    let unchanged = existing
        .as_ref()
        .map(|row| row.size_bytes == size && row.mtime == mtime)
        .unwrap_or(false);
    // CUE identity depends on companion tracks. Re-read bounded metadata on
    // every scan so restored/replaced tracks cannot leave a stale identity.
    if unchanged && !matches!(kind, MediaKind::Ps1Cue | MediaKind::Xbox360Iso) {
        report.updated += 1;
        return Ok(());
    }
    // `.chd` is compressed and not ISO9660 on disk, so it carries no serial.
    // `.cue` is a sheet; its data track holds the filesystem.
    let ps3 = if kind == MediaKind::Ps3Iso {
        Some(crate::ps3::inspect_disc_metadata(path)?)
    } else {
        None
    };
    let xbox360 = if kind == MediaKind::Xbox360Iso {
        Some(marquee_media::xbox360::inspect(path)?)
    } else {
        None
    };
    let ps4 = match descriptor.id.as_str() {
        "ps4" => ps4_param(path),
        "vita" => vita_installed_param(path),
        "ps5" => ps5_param(path),
        _ => None,
    };
    let installed = (descriptor.id == "ps3" && kind == MediaKind::Rom)
        .then(|| ps3_folder_param(path))
        .flatten();
    // Wii U folder games are named by meta/meta.xml, not by the .rpx file name.
    let wiiu = (descriptor.id == "wiiu")
        .then(|| marquee_media::wiiu::meta(path))
        .flatten();
    let identity = match kind {
        _ if ps4.is_some() => {
            let m = ps4.as_ref().unwrap();
            crate::iso::DiscIdentity {
                serial: Some(m.title_id.clone()),
                serial_raw: Some(m.title_id.clone()),
                region: None,
            }
        }
        _ if installed.is_some() => {
            let m = installed.as_ref().unwrap();
            crate::iso::DiscIdentity {
                serial: Some(m.title_id.clone()),
                serial_raw: Some(m.title_id.clone()),
                region: None,
            }
        }
        _ if wiiu.is_some() => {
            let m = wiiu.as_ref().unwrap();
            crate::iso::DiscIdentity {
                serial: Some(m.title_id.clone()),
                serial_raw: Some(m.title_id.clone()),
                region: None,
            }
        }
        MediaKind::Xbox360Iso => {
            let m = xbox360.as_ref().unwrap();
            crate::iso::DiscIdentity {
                serial: Some(m.title_id.clone()),
                serial_raw: Some(m.title_id.clone()),
                region: None,
            }
        }
        MediaKind::Ps3Iso => {
            let m = ps3.as_ref().unwrap();
            crate::iso::DiscIdentity {
                serial: Some(m.title_id.clone()),
                serial_raw: Some(m.title_id.clone()),
                region: None,
            }
        }
        MediaKind::Ps1Cue => match crate::cue::identify_cue(path) {
            Ok(identity) => identity,
            Err(err) => {
                report
                    .warnings
                    .push(format!("{}: {}", path_display(path), err.message));
                crate::iso::unresolved()
            }
        },
        MediaKind::Ps1Chd | MediaKind::Rom => crate::iso::unresolved(),
        _ => identify_disc_iso(path)?,
    };
    if identity.serial.is_none() {
        report.unresolved_serial += 1;
    }
    let edition_id = match existing.as_ref() {
        Some(row) => row.edition_id.clone(),
        // A game added without files takes this file when it is the same game.
        None => match crate::wanted::claim(db, &descriptor.id, &title_from_filename(path))? {
            Some(id) => id,
            None => Uuid::new_v4().to_string(),
        },
    };
    let media_id = match existing.as_ref() {
        Some(row) => row.id.clone(),
        None => Uuid::new_v4().to_string(),
    };
    let title = ps3
        .as_ref()
        .map(|m| m.title.clone())
        .or_else(|| installed.as_ref().map(|m| plain_title(&m.title)))
        .or_else(|| wiiu.as_ref().map(|m| m.title.clone()))
        .or_else(|| ps4.as_ref().map(|m| plain_title(&m.title)))
        .or_else(|| xbox360.as_ref().and_then(|m| m.name.clone()))
        .or_else(|| {
            (descriptor.id == "windows")
                .then(|| crate::windows::read(path).ok().map(|game| game.name))
                .flatten()
        })
        .unwrap_or_else(|| title_from_filename(path));
    db.upsert_edition(
        &edition_id,
        &descriptor.id,
        &title,
        Some(&media_id),
        &now_rfc3339(),
    )?;
    db.upsert_media(
        &media_id,
        &edition_id,
        kind.as_str(),
        path,
        size,
        mtime,
        identity.serial.as_deref(),
        identity.serial_raw.as_deref(),
        identity.region.as_deref(),
        None,
    )?;
    if existing
        .as_ref()
        .is_some_and(|m| m.serial != identity.serial)
    {
        // Keep cache files harmlessly on disk; detach stale art until the
        // optional background lookup fetches the new identity's cover.
        db.conn
            .execute("DELETE FROM artwork WHERE edition_id=?1", [&edition_id])?;
    }
    if existing.is_some() {
        report.updated += 1;
    } else {
        report.added += 1;
    }
    Ok(())
}

fn known_by_another_path(db: &Db, path: &Path) -> Result<bool> {
    let Ok(real) = marquee_platform::canonicalize(path) else {
        return Ok(false);
    };
    Ok(db
        .list_media()?
        .iter()
        .any(|media| marquee_platform::canonicalize(&media.path).is_ok_and(|other| other == real)))
}

/// A PS4 update or mod folder: `<game>-UPDATE`, `<game>-patch` or `<game>-mods`
/// beside `<game>`. Alone it is not skipped, so a stray folder stays visible.
fn is_ps4_overlay(dir: &Path) -> bool {
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    ["-UPDATE", "-patch", "-mods"].iter().any(|suffix| {
        name.strip_suffix(suffix)
            .is_some_and(|base| !base.is_empty() && dir.with_file_name(base).is_dir())
    })
}

/// `Name.sh` beside `Name.py`, `renpy/` and `game/` starts a Linux Ren'Py game.
pub(crate) fn is_renpy_start_script(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "sh")
        && path.with_extension("py").is_file()
        && path.parent().is_some_and(|dir| {
            dir.join("renpy").is_dir() && dir.join("game").is_dir() && dir.join("lib").is_dir()
        })
}

/// PARAM.SFO of a PS3 game that boots from a folder:
///
/// - installed in RPCS3, `<ID>/USRDIR/EBOOT.BIN`: category `HG` is an installed
///   game and `DG` a disc game installed from a package;
/// - a dumped disc, `<disc>/PS3_GAME/USRDIR/EBOOT.BIN` beside
///   `<disc>/PS3_DISC.SFB`, category `DG`.
///
/// `GD` is update or install data, and the digital manuals some games add are
/// not games.
pub(crate) fn ps3_folder_param(path: &Path) -> Option<crate::ps3::Metadata> {
    let usrdir = path.parent()?;
    if !path.file_name()?.eq_ignore_ascii_case("EBOOT.BIN")
        || !usrdir.file_name()?.eq_ignore_ascii_case("USRDIR")
    {
        return None;
    }
    let game = usrdir.parent()?;
    let disc = game.file_name()?.eq_ignore_ascii_case("PS3_GAME");
    if disc && !game.parent()?.join("PS3_DISC.SFB").is_file() {
        return None;
    }
    let sfo = game.join("PARAM.SFO");
    if fs::metadata(&sfo).ok()?.len() > 1024 * 1024 {
        return None;
    }
    let meta = crate::ps3::parse_sfo(&fs::read(sfo).ok()?).ok()?;
    let wanted: &[&str] = if disc { &["DG"] } else { &["HG", "DG"] };
    let manual = ["Digital Manual", "Manual (Digital)"]
        .iter()
        .any(|end| meta.title.ends_with(end));
    (wanted.contains(&meta.category.as_str()) && !manual).then_some(meta)
}

/// A title without trademark signs, which sometimes stand where a space belongs
/// ("Killzone™2").
fn plain_title(title: &str) -> String {
    let spaced = title.replace(['™', '®'], " ");
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// PARAM.SFO of a game installed in Vita3K. The folder is named after the title
/// ID, which is how Vita3K starts it.
fn vita_installed_param(path: &Path) -> Option<crate::ps3::Metadata> {
    let game = path.parent()?;
    if !game.parent()?.file_name()?.eq_ignore_ascii_case("app") {
        return None;
    }
    ps4_param(path).filter(|m| game.file_name().is_some_and(|n| n == m.title_id.as_str()))
}

/// `sce_sys/param.json` of a decrypted PS5 game, read beside its eboot.bin.
pub(crate) fn ps5_param(path: &Path) -> Option<crate::ps3::Metadata> {
    if !path.file_name()?.eq_ignore_ascii_case("eboot.bin") {
        return None;
    }
    let json = path.parent()?.join("sce_sys").join("param.json");
    if fs::metadata(&json).ok()?.len() > 1024 * 1024 {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&fs::read(json).ok()?).ok()?;
    let title_id = value.get("titleId")?.as_str()?;
    if title_id.len() != 9 || !title_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let names = value.get("localizedParameters")?;
    let language = names
        .get("defaultLanguage")
        .and_then(|v| v.as_str())
        .unwrap_or("en-US");
    let title = names.get(language)?.get("titleName")?.as_str()?;
    Some(crate::ps3::Metadata {
        title: title.to_owned(),
        title_id: title_id.to_owned(),
        category: "gd".into(),
        app_version: None,
        system_version: None,
    })
}

/// PARAM.SFO of a prepared PS4 game, read beside its eboot.bin.
pub(crate) fn ps4_param(path: &Path) -> Option<crate::ps3::Metadata> {
    if !path.file_name()?.eq_ignore_ascii_case("eboot.bin") {
        return None;
    }
    let sfo = path.parent()?.join("sce_sys").join("param.sfo");
    if fs::metadata(&sfo).ok()?.len() > 1024 * 1024 {
        return None;
    }
    crate::ps3::parse_sfo(&fs::read(sfo).ok()?).ok()
}

fn title_from_filename(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown".to_string())
}

pub fn snapshot(db: &Db) -> Result<LibrarySnapshot> {
    Ok(LibrarySnapshot {
        catalogue: crate::metadata::snapshot(db)?,
        systems: Vec::new(),
        roots: snapshot_roots(db)?,
        editions: snapshot_editions(db)?,
        media: snapshot_media(db)?,
        runners: runners::snapshot(db)?,
        sessions: crate::sessions::list(db)?,
        settings: db.load_settings()?,
    })
}

pub fn snapshot_roots(db: &Db) -> Result<Vec<LibraryRoot>> {
    db.list_roots()?
        .into_iter()
        .map(|row| {
            let status = if row.path.is_dir() {
                RootStatus::Online
            } else {
                RootStatus::Offline
            };
            Ok(LibraryRoot {
                id: row.id,
                path: row.path,
                kind: RootKind::Folder,
                system: row.system,
                label: row.label,
                status,
                last_scan_at: row.last_scan_at,
            })
        })
        .collect()
}

pub fn snapshot_media(db: &Db) -> Result<Vec<MediaFile>> {
    db.list_media()?
        .into_iter()
        .map(|row| {
            let kind = MediaKind::parse(&row.kind).unwrap_or(MediaKind::Iso);
            let mut available = row.path.is_file();
            let mut skip_reason = row.skip_reason;
            if kind == MediaKind::Xbox360Iso && available {
                match marquee_media::xbox360::inspect(&row.path) {
                    Ok(identity) if row.serial.as_deref() == Some(identity.title_id.as_str()) => {}
                    Ok(_) => {
                        skip_reason =
                            Some("Xbox 360 disc identity changed. Rescan before launching.".into());
                    }
                    Err(err) => {
                        available = false;
                        skip_reason = Some(err.message);
                    }
                }
            }
            if cfg!(windows) && available && row.path.extension().is_some_and(|e| e == "mqwin") {
                skip_reason = crate::windows::away(&row.path);
                available = skip_reason.is_none();
            }
            if kind == MediaKind::Ps1Cue && available {
                if let Err(err) = crate::cue::manifest(&row.path) {
                    available = false;
                    skip_reason = Some(err.message);
                }
            }
            if kind == MediaKind::Rom
                && available
                && row
                    .path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                && db
                    .edition_by_id(&row.edition_id)?
                    .is_some_and(|e| e.system == "neogeo")
            {
                skip_reason = crate::neogeo::issue(&row.path);
            }
            Ok(MediaFile {
                id: row.id,
                edition_id: row.edition_id,
                kind,
                available,
                path: row.path,
                size_bytes: row.size_bytes as u64,
                mtime: row.mtime,
                serial: row.serial,
                serial_raw: row.serial_raw,
                region: row.region,
                skip_reason,
            })
        })
        .collect()
}

pub fn snapshot_editions(db: &Db) -> Result<Vec<Edition>> {
    let media = snapshot_media(db)?;
    let covers: BTreeMap<String, String> = db.list_cover_paths()?.into_iter().collect();
    let infos = crate::romfacts::list(db)?;
    let wanted = crate::wanted::statuses(db)?;
    let installers = crate::wanted::installers(db)?;
    let mut editions = db
        .list_editions()?
        .into_iter()
        .map(|row| {
            let media_missing = match &row.media_id {
                Some(mid) => media
                    .iter()
                    .find(|m| &m.id == mid)
                    .map(|m| !m.available || m.skip_reason.is_some())
                    .unwrap_or(true),
                None => true,
            };
            let attached = row
                .media_id
                .as_ref()
                .and_then(|mid| media.iter().find(|m| &m.id == mid));
            let versions = match attached {
                Some(m) if row.system == "ps4" && m.available => {
                    crate::game_version::available(db, &row.id, &m.path)?
                }
                _ => None,
            };
            Ok(Edition {
                runner_override: db.profile_runner(&row.id)?,
                versions,
                cover_small: covers
                    .get(&row.id)
                    .and_then(|path| crate::small_covers::of(Path::new(path))),
                cover_path: covers.get(&row.id).map(PathBuf::from),
                info: infos.get(&row.id).cloned(),
                wanted: wanted.get(&row.id).cloned(),
                installer: installers.get(&row.id).map(PathBuf::from),
                id: row.id,
                system: row.system,
                title: row
                    .display_title
                    .clone()
                    .unwrap_or_else(|| row.scan_title.clone()),
                scan_title: row.scan_title,
                display_title: row.display_title,
                favorite: row.favorite,
                media_id: row.media_id,
                last_played_at: row.last_played_at,
                playtime_seconds: row.playtime_seconds,
                play_count: row.play_count,
                imported_at: row.imported_at,
                missing: media_missing,
                serial: attached.and_then(|m| m.serial.clone()),
                region: attached.and_then(|m| m.region.clone()),
                disc_of: None,
                disc_count: 0,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    crate::discs::mark(&mut editions, &media);
    Ok(editions)
}

pub fn find_media_for_edition(db: &Db, edition_id: &str) -> Result<Option<MediaFile>> {
    Ok(snapshot_media(db)?
        .into_iter()
        .find(|m| m.edition_id == edition_id))
}

/// The discs of this game, when it has more than one.
pub fn disc_set(db: &Db, edition_id: &str) -> Result<Option<Vec<crate::discs::Disc>>> {
    let editions = db.list_editions()?;
    let media = snapshot_media(db)?;
    let sets = crate::discs::sets(media.iter().filter(|m| m.available).filter_map(|m| {
        let edition = editions
            .iter()
            .find(|e| e.media_id.as_ref() == Some(&m.id))?;
        Some((
            edition.id.as_str(),
            edition.system.as_str(),
            m.path.as_path(),
        ))
    }));
    Ok(sets
        .into_iter()
        .find(|discs| discs.iter().any(|d| d.edition_id == edition_id)))
}

pub(crate) fn ingest_ps3_disc(
    db: &Db,
    path: &Path,
    descriptor: &catalog::SystemDescriptor,
    report: &mut ScanReport,
) -> Result<()> {
    ingest_disc(
        db,
        path,
        &fs::metadata(path)?,
        descriptor,
        MediaKind::Ps3Iso,
        report,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_games_own_start_script_is_listed() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Example-1.0-pc");
        for folder in ["renpy", "game", "lib/py3"] {
            fs::create_dir_all(game.join(folder)).unwrap();
        }
        for file in ["Example.sh", "Example.py", "update.sh", "lib/py3/helper.sh"] {
            fs::write(game.join(file), "x").unwrap();
        }
        assert!(is_renpy_start_script(&game.join("Example.sh")));
        assert!(!is_renpy_start_script(&game.join("update.sh")));
        assert!(!is_renpy_start_script(&game.join("lib/py3/helper.sh")));
    }

    #[test]
    fn ps4_overlay_needs_its_base_game_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "Game",
            "Game-UPDATE",
            "Game-patch",
            "Game-mods",
            "Alone-UPDATE",
        ] {
            fs::create_dir(dir.path().join(name)).unwrap();
        }
        let overlay = |name: &str| is_ps4_overlay(&dir.path().join(name));
        assert!(overlay("Game-UPDATE") && overlay("Game-patch") && overlay("Game-mods"));
        assert!(!overlay("Game") && !overlay("Alone-UPDATE"));
    }

    #[test]
    fn a_ps5_folder_is_named_by_param_json_beside_its_eboot() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Game [PPSA00000]");
        fs::create_dir_all(game.join("sce_sys")).unwrap();
        fs::write(game.join("eboot.bin"), b"x").unwrap();
        fs::write(
            game.join("sce_sys/param.json"),
            br#"{"titleId":"PPSA00000","localizedParameters":{"defaultLanguage":"de-DE","de-DE":{"titleName":"Spiel"}}}"#,
        )
        .unwrap();
        let found = ps5_param(&game.join("eboot.bin")).unwrap();
        assert_eq!(
            (found.title.as_str(), found.title_id.as_str()),
            ("Spiel", "PPSA00000")
        );
        assert!(ps5_param(&game.join("data.bin")).is_none());
        fs::write(game.join("sce_sys/param.json"), br#"{"titleId":"../x"}"#).unwrap();
        assert!(ps5_param(&game.join("eboot.bin")).is_none());
    }
}
