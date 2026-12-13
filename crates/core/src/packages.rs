//! `.marquee` game packages: export a prepared game to one file, import it into
//! another Marquee library.
//!
//! A package is a ZIP64 with stored members: `marquee.json` first, then the game
//! (`game/`) and what belongs to it: a PS4 or PS3 update (`update/`), PS4 add-ons
//! (`addcont/`) and Switch add-on files (`extra/`). Every file is hashed. Saves,
//! BIOS, firmware, keys and licences are never included. On Btrfs and XFS large
//! files share their disk blocks with the playable copy (see [`share_extents`]).
//! Per-title fixes are not packaged either: the receiving Marquee seeds them from
//! its own catalogue. Nothing in a package is executed during import.

use crate::db::Db;
use crate::paths::Paths;
use crate::{AppError, Core, Result};
use marquee_manager::portable::{self, Manifest, PayloadFile, RuntimeRef, MANIFEST_NAME};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_MANIFEST: u64 = 128 * 1024 * 1024;
/// Left free on the destination disk beyond the payload itself.
const SPARE: u64 = 1024 * 1024 * 1024;
/// Members this large start on a block boundary so their blocks can be shared.
const ALIGN_FROM: u64 = 64 * 1024;
const BLOCK: u64 = 4096;
/// PS3 games installed in RPCS3 start from this file, relative to their folder.
const PS3_INSTALLED_ENTRY: &str = "USRDIR/EBOOT.BIN";
/// The same file in a dumped disc folder.
const PS3_DISC_ENTRY: &str = "PS3_GAME/USRDIR/EBOOT.BIN";

#[derive(Debug, Serialize)]
pub struct Exported {
    pub package: PathBuf,
    pub files: usize,
    pub bytes: u64,
    /// Bytes the package shares on disk with the files it was made from.
    pub shared_bytes: u64,
}

/// What happened to one library game in a whole-library export.
#[derive(Debug, Serialize)]
pub struct Outcome {
    pub edition_id: String,
    pub system: String,
    pub title: String,
    /// `written`, `exists` or `skipped`.
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub bytes: u64,
    pub shared_bytes: u64,
}

/// Whether the files inside an old archive are all inside packages.
#[derive(Debug, Serialize)]
pub struct Coverage {
    pub archive: PathBuf,
    /// True only when every file that matters was found.
    pub covered: bool,
    pub files: usize,
    pub missing: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Download-site notes that no game needs.
fn is_note(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    name == "vimm's lair.txt" || name.ends_with(".url") || name.ends_with(".html")
}

/// Size and CRC-32 of every file in every package below `dir`.
fn packaged_contents(dir: &Path, out: &mut HashSet<(u64, u32)>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            packaged_contents(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "marquee") {
            let (mut zip, _) = open_package(&path)?;
            for index in 0..zip.len() {
                let member = zip.by_index_raw(index).map_err(zip_error)?;
                out.insert((member.size(), member.crc32()));
            }
        }
    }
    Ok(())
}

fn coverage(archive: &Path, packaged: &HashSet<(u64, u32)>) -> Coverage {
    let mut result = Coverage {
        archive: archive.to_path_buf(),
        covered: false,
        files: 0,
        missing: Vec::new(),
        error: None,
    };
    let listed = marquee_media::archive::kind_of(archive)
        .and_then(|kind| marquee_media::archive::list_entries(archive, kind));
    match listed {
        Ok(entries) => {
            for entry in entries.iter().filter(|e| e.size > 0 && !is_note(&e.rel)) {
                result.files += 1;
                if !entry
                    .crc32
                    .is_some_and(|crc| packaged.contains(&(entry.size, crc)))
                {
                    result.missing.push(entry.rel.display().to_string());
                }
            }
            result.covered = result.files > 0 && result.missing.is_empty();
        }
        Err(error) => result.error = Some(error.to_string()),
    }
    result
}

/// Compare each archive with the packages below `packages`, by size and CRC-32.
/// Nothing is unpacked or changed.
pub fn package_coverage(archives: &[PathBuf], packages: &Path) -> Result<Vec<Coverage>> {
    let mut packaged = HashSet::new();
    packaged_contents(packages, &mut packaged)?;
    Ok(archives.iter().map(|a| coverage(a, &packaged)).collect())
}

#[derive(Debug, Serialize)]
pub struct Verified {
    pub title: String,
    pub platform: String,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct ImportReport {
    pub title: String,
    pub platform: String,
    pub files: usize,
    pub bytes: u64,
    /// Folders or files this import creates.
    pub creates: Vec<PathBuf>,
    pub warnings: Vec<String>,
    pub imported: bool,
    /// Serial or title ID from the manifest; empty when the platform has none.
    pub title_id: String,
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::new("PORTABLE", message.into())
}

/// The runtime a game needs: its title's own runner when the catalogue has one,
/// else the system's.
fn runtime_id(system: &str, title_id: &str) -> Result<String> {
    if let Some(own) = crate::emulators::catalogue()?
        .into_iter()
        .find(|d| d.systems.iter().any(|s| s == system) && d.titles.iter().any(|t| t == title_id))
    {
        return Ok(own.id);
    }
    let descriptor = crate::catalog::by_id(system)?;
    Ok(descriptor.emulator.unwrap_or(descriptor.runner_kind))
}

fn installed_version(db: &Db, runtime: &str) -> Result<Option<String>> {
    Ok(crate::emulators::installed(db, runtime)?.map(|i| i.version))
}

fn addcont_dir(paths: &Paths, title_id: &str) -> PathBuf {
    paths
        .data_dir
        .join("shadps4/xdg-data/shadPS4/addcont")
        .join(title_id)
}

/// Every regular file below `root`, as `<prefix>/<relative path>`. A link inside a
/// game would copy something outside it, so links are refused.
fn collect(root: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    collect_without(root, prefix, &|_| false, out)
}

/// Like [`collect`], leaving out entries whose prefixed path `skip` accepts.
fn collect_without(
    root: &Path,
    prefix: &str,
    skip: &dyn Fn(&str) -> bool,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(root)?.collect::<io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let kind = entry.file_type()?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("a file name is not valid UTF-8"))?;
        let relative = format!("{prefix}/{name}");
        if skip(&relative) {
            continue;
        }
        if kind.is_dir() {
            collect_without(&entry.path(), &relative, skip, out)?;
        } else if kind.is_file() {
            out.push((relative, entry.path()));
        } else {
            return Err(invalid(format!(
                "{} is a link or special file; packages hold plain files only",
                entry.path().display()
            )));
        }
    }
    Ok(())
}

/// Copy at most `limit` bytes and return how many were copied and their SHA-256.
fn copy_hashed(from: &mut impl Read, to: &mut impl Write, limit: u64) -> Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    let mut limited = from.take(limit);
    loop {
        let read = limited.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        to.write_all(&buffer[..read])?;
        total += read as u64;
    }
    Ok((total, format!("{:x}", hasher.finalize())))
}

struct Plan {
    manifest: Manifest,
    sources: Vec<(String, PathBuf)>,
}

fn ps3_hdd(paths: &Paths) -> PathBuf {
    paths.data_dir.join("rpcs3/xdg-config/rpcs3/dev_hdd0/game")
}

fn vita_apps(paths: &Paths) -> PathBuf {
    paths.data_dir.join("vita3k/xdg-data/Vita3K/Vita3K/ux0/app")
}

/// `<disc>/PS3_GAME/USRDIR/EBOOT.BIN`.
fn is_ps3_disc_eboot(path: &Path) -> bool {
    path.ancestors()
        .nth(2)
        .and_then(Path::file_name)
        .is_some_and(|n| n == "PS3_GAME")
}

fn switch_content(paths: &Paths) -> PathBuf {
    paths.data_dir.join("eden/xdg-data/eden/external-content")
}

/// Saves and logs a Ren'Py or RPG Maker game writes into its own folder.
fn in_folder_save(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    path == "game/game/saves"
        || matches!(
            path,
            "game/log.txt" | "game/errors.txt" | "game/traceback.txt"
        )
        || [".rpgsave", ".rmmzsave"].iter().any(|s| name.ends_with(s))
        || (name.starts_with("save")
            && [".rvdata2", ".rvdata", ".rxdata"]
                .iter()
                .any(|s| name.ends_with(s)))
}

/// The 16-digit Switch ID written in brackets in a file name.
pub(crate) fn switch_id(name: &str) -> Option<u64> {
    name.split('[').skip(1).find_map(|part| {
        let id = part.split(']').next()?;
        (id.len() == 16)
            .then(|| u64::from_str_radix(id, 16).ok())
            .flatten()
    })
}

/// A game, its update and its add-ons share all but the low 13 bits of the ID.
fn same_switch_title(a: u64, b: u64) -> bool {
    a >> 13 == b >> 13
}

/// The files a cue sheet lists, which must sit beside it.
fn cue_files(cue: &Path) -> Result<Vec<String>> {
    if fs::metadata(cue)?.len() > 1024 * 1024 {
        return Err(invalid("the cue sheet is too large"));
    }
    let text = String::from_utf8_lossy(&fs::read(cue)?).into_owned();
    let mut names = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("FILE ") else {
            continue;
        };
        let name = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next(),
            None => rest.split_whitespace().next(),
        }
        .unwrap_or("");
        if name.is_empty() || name.contains(['/', '\\']) || name == ".." {
            return Err(invalid("the cue sheet names a file outside its folder"));
        }
        if !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    if names.is_empty() {
        return Err(invalid("the cue sheet lists no files"));
    }
    Ok(names)
}

fn file_name(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .ok_or_else(|| invalid("a file name is not valid UTF-8"))
}

/// The name a folder game is packaged under. In the one-folder-per-game layout
/// the folder the emulator opens is `<Title [ID]>/game`, so the title folder
/// above it is the name (docs/STORAGE_LAYOUT.md).
fn game_folder_name(game: &Path) -> Result<String> {
    match game.parent() {
        Some(parent) if game.file_name().is_some_and(|n| n == "game") => file_name(parent),
        _ => file_name(game),
    }
}

fn plain_source(path: &Path) -> Result<()> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(invalid(format!(
            "{} is a link or not a file; package the real file",
            path.display()
        )));
    }
    Ok(())
}

/// A disc image and, for a cue sheet, the tracks it lists.
fn disc_files(image: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    plain_source(image)?;
    let name = file_name(image)?;
    out.push((format!("game/{name}"), image.to_path_buf()));
    if name.to_ascii_lowercase().ends_with(".cue") {
        let parent = image
            .parent()
            .ok_or_else(|| invalid("the game file has no folder"))?;
        for track in cue_files(image)? {
            let path = parent.join(&track);
            plain_source(&path)?;
            out.push((format!("game/{track}"), path));
        }
    }
    Ok(())
}

fn plan_export(db: &Db, paths: &Paths, edition_id: &str) -> Result<Plan> {
    // A multi-disc game is one package, whichever disc was asked for.
    let discs = crate::library::disc_set(db, edition_id)?;
    let edition_id = discs
        .as_ref()
        .map_or(edition_id, |discs| discs[0].edition_id.as_str());
    let edition = db
        .edition_by_id(edition_id)?
        .ok_or_else(|| invalid("that game is not in the library"))?;
    let media = crate::library::find_media_for_edition(db, edition_id)?
        .filter(|m| m.available)
        .ok_or_else(|| invalid("the game's files are not available"))?;
    let system = edition.system.clone();
    let mut title = edition.display_title.unwrap_or(edition.scan_title);
    if let (Some(_), Some((name, _))) = (&discs, crate::discs::split(&title)) {
        title = name;
    }
    // The title ID can name a folder; PlayStation serials carry a dot.
    let mut title_id: String = media
        .serial
        .iter()
        .flat_map(|s| s.chars())
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let mut entry = file_name(&media.path)?;
    let parent = media
        .path
        .parent()
        .ok_or_else(|| invalid("the game file has no folder"))?
        .to_path_buf();
    let extension = media
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let runtime = runtime_id(&system, &title_id)?;
    let mut version = installed_version(db, &runtime)?;
    let mut sources = Vec::new();
    let folder = if system == "ps5" {
        if !entry.eq_ignore_ascii_case("eboot.bin") {
            return Err(invalid("expected a PS5 game folder"));
        }
        collect(&parent, "game", &mut sources)?;
        Some(game_folder_name(&parent)?)
    } else if system == "ps4" {
        if !entry.eq_ignore_ascii_case("eboot.bin") {
            return Err(invalid("expected a prepared PS4 game folder"));
        }
        collect(&parent, "game", &mut sources)?;
        let name = file_name(&parent)?;
        for suffix in ["-UPDATE", "-patch"] {
            let overlay = parent.with_file_name(format!("{name}{suffix}"));
            if overlay.is_dir() {
                collect(&overlay, "update", &mut sources)?;
                break; // shadPS4 reads the first of these it finds.
            }
        }
        let addons = addcont_dir(paths, &title_id);
        if !title_id.is_empty() && addons.is_dir() {
            collect(&addons, "addcont", &mut sources)?;
        }
        Some(game_folder_name(&parent)?)
    } else if system == "ps3"
        && entry.eq_ignore_ascii_case("EBOOT.BIN")
        && is_ps3_disc_eboot(&media.path)
    {
        let disc = media
            .path
            .ancestors()
            .nth(3)
            .ok_or_else(|| invalid("expected a PS3 disc folder"))?;
        entry = PS3_DISC_ENTRY.into();
        // The disc's firmware update and licence ticket stay behind.
        collect_without(
            disc,
            "game",
            &|path| matches!(path, "game/PS3_UPDATE" | "game/PS3_GAME/LICDIR"),
            &mut sources,
        )?;
        Some(game_folder_name(disc)?)
    } else if system == "ps3" && entry.eq_ignore_ascii_case("EBOOT.BIN") {
        let game = parent
            .parent()
            .ok_or_else(|| invalid("expected an installed PS3 game folder"))?;
        entry = PS3_INSTALLED_ENTRY.into();
        // RPCS3 installs by folder name, which can differ from the title ID in
        // PARAM.SFO. Scanned through the library instead of the emulator's
        // link, the folder is `game` and only PARAM.SFO can name it.
        let name = file_name(game)?;
        title_id = match crate::library::ps3_folder_param(&media.path) {
            Some(meta) if name == "game" => meta.title_id,
            _ => name,
        };
        collect(game, "game", &mut sources)?;
        Some(title_id.clone())
    } else if system == "vita" {
        title_id = file_name(&parent)?;
        // `sce_sys/package` holds the licence.
        collect_without(
            &parent,
            "game",
            &|path| path.eq_ignore_ascii_case("game/sce_sys/package"),
            &mut sources,
        )?;
        Some(title_id.clone())
    } else if system == "wiiu" && extension == "rpx" {
        let game = parent
            .parent()
            .filter(|_| parent.file_name().is_some_and(|n| n == "code"))
            .ok_or_else(|| invalid("expected a Wii U game folder with code/"))?;
        entry = format!("code/{entry}");
        collect(game, "game", &mut sources)?;
        Some(game_folder_name(game)?)
    } else if system == "renpy" {
        collect_without(&parent, "game", &in_folder_save, &mut sources)?;
        Some(file_name(&parent)?)
    } else if system == "windows" {
        let game = crate::windows::read(&media.path)?;
        if game.exe.components().any(|c| c.as_os_str() == "drive_c") {
            return Err(invalid(
                "installed inside a Wine prefix, which also holds accounts and saves; not packaged",
            ));
        }
        let folder = game
            .exe
            .parent()
            .ok_or_else(|| invalid("the program has no folder"))?;
        // A program dropped straight into a download folder would pull in all of it.
        if folder.parent().is_none() || std::env::var_os("HOME").is_some_and(|h| folder == h) {
            return Err(invalid("the program has no folder of its own"));
        }
        entry = file_name(&game.exe)?;
        version = Some(game.proton);
        collect_without(folder, "game", &in_folder_save, &mut sources)?;
        Some(file_name(folder)?)
    } else if extension == "cue" || discs.is_some() {
        match &discs {
            Some(discs) => {
                for disc in discs {
                    disc_files(&disc.path, &mut sources)?;
                }
                let mut names: Vec<_> = sources.iter().map(|(name, _)| name).collect();
                names.sort();
                if names.windows(2).any(|pair| pair[0] == pair[1]) {
                    return Err(invalid("two discs have files with the same name"));
                }
            }
            None => disc_files(&media.path, &mut sources)?,
        }
        let stem = media
            .path
            .file_stem()
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid("a file name is not valid UTF-8"))?;
        // A folder named for one disc would stop the others from matching it.
        let stem = match (&discs, crate::discs::split(stem)) {
            (Some(_), Some((name, _))) => name,
            _ => stem.to_owned(),
        };
        Some(stem.trim().to_owned())
    } else {
        // Games spread over several files need rules of their own; refusing them
        // is better than exporting half a game.
        if matches!(extension.as_str(), "gdi" | "m3u" | "ccd" | "mds") {
            return Err(invalid(
                "this game is made of several files; packaging it is not supported yet",
            ));
        }
        plain_source(&media.path)?;
        sources.push((format!("game/{entry}"), media.path.clone()));
        None
    };
    // An update installed into RPCS3 for a disc game.
    if system == "ps3" && entry != PS3_INSTALLED_ENTRY && !title_id.is_empty() {
        let id = title_id.replace('-', "");
        let installed = ps3_hdd(paths).join(&id);
        let is_update = fs::read(installed.join("PARAM.SFO"))
            .ok()
            .and_then(|raw| crate::ps3::parse_sfo(&raw).ok())
            .is_some_and(|sfo| sfo.category == "GD");
        if is_update {
            title_id = id;
            collect(&installed, "update", &mut sources)?;
        }
    }
    if system == "switch" {
        if let Some(game) = switch_id(&entry) {
            let mut extras: Vec<_> = fs::read_dir(switch_content(paths))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    file_name(p)
                        .ok()
                        .and_then(|n| switch_id(&n))
                        .is_some_and(|id| id != game && same_switch_title(id, game))
                })
                .collect();
            extras.sort();
            for path in extras {
                sources.push((format!("extra/{}", file_name(&path)?), path));
            }
        }
    }
    for (name, path) in
        crate::game_folder::title_settings(paths, &system, &title_id, &entry, Some(&media.path))
    {
        if path.is_file() {
            sources.push((format!("config/{name}"), path));
        }
    }
    let needs = crate::setup::builds_for(&system, &title_id)?
        .into_iter()
        .map(|build| build.id)
        .collect();
    let manifest = Manifest {
        needs,
        schema: portable::SCHEMA,
        platform: system,
        title_id,
        title,
        folder,
        entry,
        files: Vec::new(),
        runtime: RuntimeRef {
            version,
            id: runtime,
            os: std::env::consts::OS.into(),
            cpu: std::env::consts::ARCH.into(),
        },
    };
    Ok(Plan { manifest, sources })
}

fn package_name(manifest: &Manifest) -> String {
    let title: String = manifest
        .title
        .chars()
        .map(|c| if "/\\:*?\"<>|\0".contains(c) { ' ' } else { c })
        .collect();
    let title: String = title
        .trim()
        .trim_start_matches('.')
        .chars()
        .take(120)
        .collect();
    let id = if manifest.title_id.is_empty() || title.contains(&manifest.title_id) {
        String::new()
    } else {
        format!(" [{}]", manifest.title_id)
    };
    format!("{title}{id}.{}.marquee", manifest.platform)
}

fn zip_error(error: zip::result::ZipError) -> AppError {
    invalid(format!("package archive: {error}"))
}

fn write_package(mut plan: Plan, out_dir: &Path) -> Result<Exported> {
    for (name, source) in &plan.sources {
        let meta = fs::metadata(source)?;
        let size = meta.len();
        let (read, sha256) = copy_hashed(&mut File::open(source)?, &mut io::sink(), u64::MAX)?;
        if read != size {
            return Err(invalid(format!(
                "{} changed during export",
                source.display()
            )));
        }
        plan.manifest.files.push(PayloadFile {
            path: name.clone(),
            size,
            sha256,
            executable: meta.permissions().mode() & 0o111 != 0,
        });
    }
    portable::check(&plan.manifest)?;
    fs::create_dir_all(out_dir)?;
    let target = out_dir.join(package_name(&plan.manifest));
    if target.exists() {
        return Err(invalid(format!("{} already exists", target.display())));
    }
    let part = tempfile::Builder::new()
        .prefix(".export-")
        .suffix(".part")
        .tempfile_in(out_dir)?;
    let mut zip = ZipWriter::new(part.reopen()?);
    // Game data is mostly compressed already, so members are stored.
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file(MANIFEST_NAME, stored).map_err(zip_error)?;
    zip.write_all(serde_json::to_string_pretty(&plan.manifest)?.as_bytes())?;
    for ((name, source), listed) in plan.sources.iter().zip(&plan.manifest.files) {
        let mut options = stored.large_file(listed.size >= u32::MAX as u64);
        if listed.size >= ALIGN_FROM {
            options = options.with_alignment(BLOCK as u16);
        }
        zip.start_file(name.as_str(), options).map_err(zip_error)?;
        let (written, sha256) = copy_hashed(&mut File::open(source)?, &mut zip, u64::MAX)?;
        if written != listed.size || sha256 != listed.sha256 {
            return Err(invalid(format!(
                "{} changed during export",
                source.display()
            )));
        }
    }
    zip.finish().map_err(zip_error)?.sync_all()?;
    // Never replace a package that appeared meanwhile.
    part.persist_noclobber(&target)
        .map_err(|e| AppError::from(e.error))?;
    let shared_bytes = share_extents(&target, &plan.sources)?;
    Ok(Exported {
        shared_bytes,
        files: plan.manifest.files.len(),
        bytes: plan.manifest.total_bytes(),
        package: target,
    })
}

/// Ask the filesystem to store each large member and its source file only once.
/// The kernel compares the bytes and shares them only when they are identical,
/// and a later write to either file gets its own copy. Filesystems without this
/// (ext4) keep two copies; that is reported as zero shared bytes, not an error.
fn share_extents(package: &Path, sources: &[(String, PathBuf)]) -> Result<u64> {
    #[repr(C)]
    struct Range {
        src_offset: u64,
        src_length: u64,
        dest_count: u16,
        reserved1: u16,
        reserved2: u32,
        // One destination.
        dest_fd: i64,
        dest_offset: u64,
        bytes_deduped: u64,
        status: i32,
        reserved: u32,
    }
    // _IOWR(0x94, 54, struct file_dedupe_range), sized without the destinations.
    const FIDEDUPERANGE: libc::c_ulong = 0xC018_9436;
    const STEP: u64 = 16 * 1024 * 1024;
    let mut zip = ZipArchive::new(File::open(package)?).map_err(zip_error)?;
    let destination = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(package)?;
    let mut shared = 0;
    for (name, source) in sources {
        let (start, size) = {
            let member = zip.by_name(name).map_err(zip_error)?;
            (member.data_start(), member.size())
        };
        if size < ALIGN_FROM || start % BLOCK != 0 {
            continue;
        }
        let source = File::open(source)?;
        let whole_blocks = size - size % BLOCK;
        let mut done = 0;
        while done < whole_blocks {
            let mut range = Range {
                src_offset: done,
                src_length: STEP.min(whole_blocks - done),
                dest_count: 1,
                reserved1: 0,
                reserved2: 0,
                dest_fd: i64::from(destination.as_raw_fd()),
                dest_offset: start + done,
                bytes_deduped: 0,
                status: 0,
                reserved: 0,
            };
            // SAFETY: both descriptors are open and `range` matches the kernel's
            // layout with the single destination that `dest_count` announces.
            let failed = unsafe {
                libc::ioctl(
                    source.as_raw_fd(),
                    FIDEDUPERANGE as _,
                    &mut range as *mut Range,
                )
            } != 0;
            if failed || range.status != 0 || range.bytes_deduped == 0 {
                break;
            }
            done += range.bytes_deduped;
            shared += range.bytes_deduped;
        }
    }
    Ok(shared)
}

/// Read every member back and check it against the manifest.
pub fn verify_package(path: &Path) -> Result<Verified> {
    let (mut zip, manifest) = open_package(path)?;
    for file in &manifest.files {
        let mut entry = zip.by_name(&file.path).map_err(zip_error)?;
        let (read, sha256) = copy_hashed(&mut entry, &mut io::sink(), file.size.saturating_add(1))
            .map_err(|e| invalid(format!("{} is damaged: {}", file.path, e.message)))?;
        if read != file.size || !sha256.eq_ignore_ascii_case(&file.sha256) {
            return Err(invalid(format!(
                "{} does not match the manifest",
                file.path
            )));
        }
    }
    Ok(Verified {
        files: manifest.files.len(),
        bytes: manifest.total_bytes(),
        title: manifest.title,
        platform: manifest.platform,
    })
}

fn open_package(path: &Path) -> Result<(ZipArchive<File>, Manifest)> {
    let mut zip = ZipArchive::new(File::open(path)?).map_err(zip_error)?;
    let manifest = {
        let entry = zip
            .by_name(MANIFEST_NAME)
            .map_err(|_| invalid("not a .marquee package: marquee.json is missing"))?;
        if entry.size() > MAX_MANIFEST {
            return Err(invalid("the manifest is too large"));
        }
        let mut raw = String::new();
        entry.take(MAX_MANIFEST).read_to_string(&mut raw)?;
        portable::parse(&raw)?
    };
    // The archive holds exactly what the manifest lists.
    let listed: HashSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    if zip.len() != listed.len() + 1
        || zip
            .file_names()
            .any(|name| name != MANIFEST_NAME && !listed.contains(name))
    {
        return Err(invalid("the archive and its manifest list different files"));
    }
    Ok((zip, manifest))
}

fn free_bytes(dir: &Path) -> Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())
        .map_err(|_| invalid("bad destination path"))?;
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stats) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok((stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64))
}

/// One thing an import puts in place: a staged path and where it goes.
struct Move {
    /// Path inside the package, e.g. `game` or `addcont/<label>`.
    from: String,
    to: PathBuf,
}

/// The emulator folder a game installs into, when it does not live in a library
/// folder of the owner's.
fn emulator_home(paths: &Paths, manifest: &Manifest) -> Option<PathBuf> {
    manifest.folder.as_ref()?;
    match manifest.platform.as_str() {
        "ps3" if manifest.entry == PS3_INSTALLED_ENTRY => Some(ps3_hdd(paths)),
        "vita" => Some(vita_apps(paths)),
        _ => None,
    }
}

/// Where each part of a package goes. The first move is always the game.
fn layout(paths: &Paths, manifest: &Manifest, root: &Path) -> Vec<Move> {
    // Emulator installs keep their ID folder, Windows and Ren'Py games their own.
    let installed = emulator_home(paths, manifest).is_some();
    let own = installed || matches!(manifest.platform.as_str(), "windows" | "renpy");
    let title = root.join(crate::intake::title_label(
        &manifest.title,
        &manifest.title_id,
    ));
    let game = match &manifest.folder {
        Some(folder) => Move {
            from: "game".into(),
            to: if own {
                root.join(folder)
            } else {
                title.join("game")
            },
        },
        None => Move {
            from: format!("game/{}", manifest.entry),
            to: if own {
                root.join(&manifest.entry)
            } else {
                title.join("game").join(&manifest.entry)
            },
        },
    };
    let mut moves = vec![game];
    if manifest.files.iter().any(|f| f.path.starts_with("update/")) {
        let to = if manifest.platform == "ps3" {
            ps3_hdd(paths).join(&manifest.title_id)
        } else {
            let mut name = moves[0].to.file_name().unwrap_or_default().to_os_string();
            name.push("-UPDATE");
            moves[0].to.with_file_name(name)
        };
        moves.push(Move {
            from: "update".into(),
            to,
        });
    }
    let mut labels: Vec<&str> = manifest
        .files
        .iter()
        .filter_map(|f| f.path.strip_prefix("addcont/")?.split('/').next())
        .collect();
    labels.sort();
    labels.dedup();
    let base = addcont_dir(paths, &manifest.title_id);
    moves.extend(labels.into_iter().map(|label| Move {
        from: format!("addcont/{label}"),
        to: base.join(label),
    }));
    let extras = switch_content(paths);
    moves.extend(manifest.files.iter().filter_map(|f| {
        Some(Move {
            from: f.path.clone(),
            to: extras.join(f.path.strip_prefix("extra/")?),
        })
    }));
    moves
}

/// Extract into hidden staging folders, check every hash, then move into place
/// without replacing anything. A failure leaves the library as it was.
fn extract(zip: &mut ZipArchive<File>, manifest: &Manifest, moves: &[Move]) -> Result<()> {
    // One staging folder two levels above each destination: the same disk, and
    // beside the library folder, so a scan never sees a half-written game.
    let mut staging: Vec<(PathBuf, tempfile::TempDir)> = Vec::new();
    let mut staged = Vec::new();
    for (index, item) in moves.iter().enumerate() {
        let parent = item
            .to
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| invalid("bad destination"))?
            .to_path_buf();
        if !staging.iter().any(|(p, _)| p == &parent) {
            fs::create_dir_all(&parent)?;
            let dir = tempfile::Builder::new()
                .prefix(".marquee-import-")
                .tempdir_in(&parent)?;
            staging.push((parent.clone(), dir));
        }
        let (_, dir) = staging.iter().find(|(p, _)| p == &parent).expect("added");
        staged.push(dir.path().join(index.to_string()));
    }
    for file in manifest
        .files
        .iter()
        .filter(|f| !f.path.starts_with("config/"))
    {
        let target = moves
            .iter()
            .zip(&staged)
            .find_map(|(item, at)| match file.path.strip_prefix(&item.from)? {
                "" => Some(at.clone()),
                rest => Some(at.join(rest.strip_prefix('/')?)),
            })
            .ok_or_else(|| invalid(format!("{} has no destination", file.path)))?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut entry = zip.by_name(&file.path).map_err(zip_error)?;
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if file.executable { 0o755 } else { 0o644 })
            .open(&target)?;
        let (written, sha256) = copy_hashed(&mut entry, &mut out, file.size.saturating_add(1))
            .map_err(|e| invalid(format!("{} is damaged: {}", file.path, e.message)))?;
        if written != file.size || !sha256.eq_ignore_ascii_case(&file.sha256) {
            return Err(invalid(format!(
                "{} does not match the manifest; the package is damaged or altered",
                file.path
            )));
        }
    }
    let mut done: Vec<(&PathBuf, &PathBuf)> = Vec::new();
    for (item, from) in moves.iter().zip(&staged) {
        let to = &item.to;
        let moved = (|| -> io::Result<()> {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            if to.symlink_metadata().is_ok() {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            fs::rename(from, to)
        })();
        if let Err(error) = moved {
            for (from, to) in done.into_iter().rev() {
                let _ = fs::rename(to, from);
            }
            return Err(invalid(format!(
                "could not place {}: {error}",
                to.display()
            )));
        }
        done.push((from, to));
    }
    Ok(())
}

/// Give the emulator this title's packaged settings, where it has none yet.
/// Only the names [`crate::game_folder::title_settings`] lists are written.
fn restore_settings(
    zip: &mut ZipArchive<File>,
    manifest: &Manifest,
    paths: &Paths,
    game: &Path,
) -> Result<()> {
    let program = match manifest.folder {
        Some(_) => game.join(&manifest.entry),
        None => game.to_path_buf(),
    };
    for (name, live) in crate::game_folder::title_settings(
        paths,
        &manifest.platform,
        &manifest.title_id,
        &manifest.entry,
        Some(&program),
    ) {
        let packaged = format!("config/{name}");
        let Some(file) = manifest.files.iter().find(|f| f.path == packaged) else {
            continue;
        };
        if live.symlink_metadata().is_ok() {
            continue;
        }
        fs::create_dir_all(live.parent().expect("below the emulator folder"))?;
        let mut data = Vec::new();
        let mut entry = zip.by_name(&packaged).map_err(zip_error)?;
        let (written, sha256) = copy_hashed(&mut entry, &mut data, 1024 * 1024)?;
        if written != file.size || !sha256.eq_ignore_ascii_case(&file.sha256) {
            return Err(invalid(format!("{packaged} does not match the manifest")));
        }
        fs::write(live, data)?;
    }
    Ok(())
}

fn import_into(
    db: &Db,
    paths: &Paths,
    package: &Path,
    root: &Path,
    dry_run: bool,
) -> Result<ImportReport> {
    let (mut zip, manifest) = open_package(package)?;
    let runtime = runtime_id(&manifest.platform, &manifest.title_id)?;
    let moves = layout(paths, &manifest, root);
    let creates: Vec<PathBuf> = moves.iter().map(|m| m.to.clone()).collect();
    if let Some(taken) = creates.iter().find(|p| p.symlink_metadata().is_ok()) {
        return Err(invalid(format!(
            "{} already exists; nothing was changed",
            taken.display()
        )));
    }
    let existing = root
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or_else(|| invalid("the destination folder does not exist"))?;
    let free = free_bytes(existing)?;
    if free < manifest.total_bytes().saturating_add(SPARE) {
        return Err(invalid(format!(
            "not enough space: {} bytes needed, {free} free",
            manifest.total_bytes()
        )));
    }
    let mut warnings = Vec::new();
    // A Windows package names its Proton build, which is not an installed emulator.
    if manifest.platform != "windows" {
        match (installed_version(db, &runtime)?, &manifest.runtime.version) {
            (None, _) => warnings.push(format!("{runtime} is not installed here")),
            (Some(here), Some(there)) if &here != there => warnings.push(format!(
                "exported with {runtime} {there}; this library has {here}"
            )),
            _ => {}
        }
    }
    if manifest.platform == "ps3" {
        warnings.push(
            "keys and licences are not packaged: an encrypted disc image needs its .dkey beside it, and a Store game its .rap".into(),
        );
    }
    if !dry_run {
        extract(&mut zip, &manifest, &moves)?;
        restore_settings(&mut zip, &manifest, paths, &moves[0].to)?;
    }
    Ok(ImportReport {
        title: manifest.title.clone(),
        title_id: manifest.title_id.clone(),
        platform: manifest.platform.clone(),
        files: manifest.files.len(),
        bytes: manifest.total_bytes(),
        creates,
        warnings,
        imported: !dry_run,
    })
}

impl Core {
    /// The package manifest of a library game, with no files listed.
    pub(crate) fn describe_edition(&self, edition_id: &str) -> Result<Manifest> {
        self.with_db(|db| plan_export(db, &self.paths, edition_id))
            .map(|plan| plan.manifest)
    }

    /// Write `edition_id`'s game to a new `.marquee` file in `out_dir`.
    pub fn export_package(&self, edition_id: &str, out_dir: &Path) -> Result<Exported> {
        // Plan under the database lock; hash and copy without it.
        let plan = self.with_db(|db| plan_export(db, &self.paths, edition_id))?;
        write_package(plan, out_dir)
    }

    /// Write every library game that can be packaged to `out_dir/<system>/`.
    /// Games already packaged there are left alone; `progress` hears each result.
    pub fn export_all_packages(
        &self,
        out_dir: &Path,
        systems: &[String],
        progress: &mut dyn FnMut(&Outcome),
    ) -> Result<Vec<Outcome>> {
        let mut editions = self.snapshot()?.editions;
        // Windows and Ren'Py games are found again in their download folders, so
        // the owner does not keep packages of them: only when asked for by name.
        editions.retain(|e| {
            if systems.is_empty() {
                !matches!(e.system.as_str(), "windows" | "renpy")
            } else {
                systems.contains(&e.system)
            }
        });
        editions.sort_by(|a, b| (&a.system, &a.title).cmp(&(&b.system, &b.title)));
        let mut outcomes = Vec::new();
        for edition in editions {
            let mut outcome = Outcome {
                edition_id: edition.id.clone(),
                system: edition.system.clone(),
                title: edition.title.clone(),
                status: "skipped",
                package: None,
                reason: None,
                bytes: 0,
                shared_bytes: 0,
            };
            let dir = out_dir.join(&edition.system);
            let result = self
                .with_db(|db| plan_export(db, &self.paths, &edition.id))
                .and_then(|plan| {
                    let target = dir.join(package_name(&plan.manifest));
                    if target.exists() {
                        outcome.status = "exists";
                        outcome.package = Some(target);
                        return Ok(());
                    }
                    let exported = write_package(plan, &dir)?;
                    outcome.status = "written";
                    outcome.bytes = exported.bytes;
                    outcome.shared_bytes = exported.shared_bytes;
                    outcome.package = Some(exported.package);
                    Ok(())
                });
            if let Err(error) = result {
                outcome.reason = Some(error.message);
            }
            progress(&outcome);
            outcomes.push(outcome);
        }
        Ok(outcomes)
    }

    /// Add a package's game to the library folder for its system, or to `into`
    /// (which must be one of that system's library folders). With `dry_run`,
    /// report what would happen and change nothing.
    pub fn import_package(
        &self,
        package: &Path,
        into: Option<&Path>,
        dry_run: bool,
    ) -> Result<ImportReport> {
        let (_, manifest) = open_package(package)?;
        let mut report = self.import_files(package, into, dry_run, &manifest)?;
        report.title_id = manifest.title_id.clone();
        // What this Marquee still lacks to play it.
        let known = crate::setup::builds()?;
        for id in &manifest.needs {
            if !known.iter().any(|build| &build.id == id) {
                report.warnings.push(format!(
                    "This package uses a setup this Marquee does not know ({id}); update Marquee."
                ));
            }
        }
        for line in self
            .title_setup(&manifest.platform, &manifest.title_id)?
            .missing()
        {
            report.warnings.push(format!("Still needed: {line}."));
        }
        Ok(report)
    }

    fn import_files(
        &self,
        package: &Path,
        into: Option<&Path>,
        dry_run: bool,
        manifest: &Manifest,
    ) -> Result<ImportReport> {
        let system = manifest.platform.clone();
        let into = into.map(fs::canonicalize).transpose()?;
        if let Some(hdd) = emulator_home(&self.paths, manifest) {
            let report = self.with_db(|db| import_into(db, &self.paths, package, &hdd, dry_run))?;
            if report.imported {
                // A new library does not list the emulator's game folder yet.
                let hdd = fs::canonicalize(&hdd)?;
                if !self
                    .with_db(|db| db.list_roots())?
                    .iter()
                    .any(|r| r.path == hdd)
                {
                    let label = crate::catalog::by_id(&system)?.display_name;
                    self.add_root(&system, hdd.clone(), Some(label))?;
                }
                self.scan(None, None)?;
                // Scanned at the emulator's path first, then moved behind a link.
                if let Some(folder) = &manifest.folder {
                    self.adopt_install(
                        &system,
                        &hdd.join(folder),
                        &manifest.title,
                        &manifest.title_id,
                    )?;
                }
            }
            return Ok(report);
        }
        if system == "windows" {
            let slug = crate::windows::slug(&manifest.title)?;
            let entry = self.windows_dir().join(format!("games/{slug}.mqwin"));
            if entry.symlink_metadata().is_ok() {
                return Err(invalid(format!(
                    "{} is already in this library",
                    manifest.title
                )));
            }
            // The windows library folder holds game entries, not games.
            let folder = into.ok_or_else(|| {
                invalid("choose a destination folder for this Windows game (--into)")
            })?;
            let mut report =
                self.with_db(|db| import_into(db, &self.paths, package, &folder, dry_run))?;
            if report.imported {
                let exe = report.creates[0].join(&manifest.entry);
                let proton = manifest
                    .runtime
                    .version
                    .as_deref()
                    .ok_or_else(|| invalid("the package names no Proton build"))?;
                let entry = self.add_windows_game(&exe, &manifest.title, None, proton)?;
                report.creates.push(entry);
            }
            return Ok(report);
        }
        let roots: Vec<_> = self
            .with_db(|db| db.list_roots())?
            .into_iter()
            .filter(|r| r.system == system && r.path.is_dir())
            .filter(|r| into.as_ref().is_none_or(|wanted| &r.path == wanted))
            .collect();
        let root = match roots.as_slice() {
            [only] => only,
            [] => {
                return Err(invalid(format!(
                    "no library folder for {system}; add one first (library add-root)"
                )))
            }
            many => {
                let paths: Vec<_> = many.iter().map(|r| r.path.display().to_string()).collect();
                return Err(invalid(format!(
                    "several {system} library folders; choose one as the destination (--into): {}",
                    paths.join(", ")
                )));
            }
        };
        let root_id = root.id.clone();
        let root_path = root.path.clone();
        let report =
            self.with_db(|db| import_into(db, &self.paths, package, &root_path, dry_run))?;
        if report.imported {
            self.scan(Some(&root_id), None)?;
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_package_records_the_runtime_its_title_needs() {
        let id = |system, title| runtime_id(system, title).unwrap();
        assert_eq!(id("ps5", "PPSA01342"), "kyty-demons-souls");
        assert_eq!(id("ps5", "PPSA06732"), "kytyps5");
        assert_eq!(id("ps5", ""), "kytyps5");
    }

    use super::*;

    fn put(path: &Path, contents: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    struct Library {
        dir: tempfile::TempDir,
        paths: Paths,
        db: Db,
    }

    fn library() -> Library {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(dir.path().join("data"))).unwrap();
        fs::create_dir_all(dir.path().join("roms")).unwrap();
        Library {
            paths,
            db: Db::open_in_memory().unwrap(),
            dir,
        }
    }

    /// A PS4 game with an update and one add-on, as the scanner would list it.
    fn exported_ps4(source: &Library, out: &Path) -> PathBuf {
        let root = source.dir.path().join("roms");
        put(&root.join("Game [CUSA00000]/eboot.bin"), b"base program");
        put(&root.join("Game [CUSA00000]/data/level"), b"level data");
        put(
            &root.join("Game [CUSA00000]-UPDATE/eboot.bin"),
            b"new program",
        );
        let addons = addcont_dir(&source.paths, "CUSA00000");
        put(&addons.join("DLC000001/sce_sys/param.sfo"), b"addon");
        let mut sources = Vec::new();
        collect(&root.join("Game [CUSA00000]"), "game", &mut sources).unwrap();
        collect(
            &root.join("Game [CUSA00000]-UPDATE"),
            "update",
            &mut sources,
        )
        .unwrap();
        collect(&addons, "addcont", &mut sources).unwrap();
        let settings = source
            .paths
            .data_dir
            .join("shadps4/xdg-data/shadPS4/custom_configs/CUSA00000.json");
        put(&settings, b"{}");
        sources.push(("config/custom_configs/CUSA00000.json".into(), settings));
        let manifest = Manifest {
            needs: Vec::new(),
            schema: portable::SCHEMA,
            platform: "ps4".into(),
            title_id: "CUSA00000".into(),
            title: "Game: The Test".into(),
            folder: Some("Game [CUSA00000]".into()),
            entry: "eboot.bin".into(),
            files: Vec::new(),
            runtime: RuntimeRef {
                id: "shadps4".into(),
                version: Some("v.0.21.0".into()),
                os: "linux".into(),
                cpu: "x86_64".into(),
            },
        };
        write_package(Plan { manifest, sources }, out)
            .unwrap()
            .package
    }

    #[test]
    fn a_ps4_game_with_update_and_addon_moves_between_libraries() {
        let (a, b) = (library(), library());
        let package = exported_ps4(&a, a.dir.path());
        assert!(package.ends_with("Game  The Test [CUSA00000].ps4.marquee"));
        let root = b.dir.path().join("roms");

        let preview = import_into(&b.db, &b.paths, &package, &root, true).unwrap();
        assert!(!preview.imported && preview.creates.len() == 3);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert!(preview.warnings[0].contains("not installed"));

        let report = import_into(&b.db, &b.paths, &package, &root, false).unwrap();
        assert!(report.imported && report.files == 5);
        let read = |p: PathBuf| fs::read_to_string(p).unwrap();
        let title = root.join("Game The Test [CUSA00000]");
        assert_eq!(read(title.join("game/data/level")), "level data");
        assert_eq!(read(title.join("game-UPDATE/eboot.bin")), "new program");
        // The title's settings reach the emulator, not the library.
        let settings = b
            .paths
            .data_dir
            .join("shadps4/xdg-data/shadPS4/custom_configs/CUSA00000.json");
        assert_eq!(read(settings), "{}");
        assert!(!title.join("config").exists());
        assert_eq!(
            read(addcont_dir(&b.paths, "CUSA00000").join("DLC000001/sce_sys/param.sfo")),
            "addon"
        );
        // A second import replaces nothing.
        assert!(import_into(&b.db, &b.paths, &package, &root, false).is_err());
    }

    #[test]
    fn a_damaged_package_leaves_the_library_untouched() {
        let (a, b) = (library(), library());
        let package = exported_ps4(&a, a.dir.path());
        let mut bytes = fs::read(&package).unwrap();
        let at = bytes.windows(10).position(|w| w == b"level data").unwrap();
        bytes[at] ^= 1;
        fs::write(&package, bytes).unwrap();
        let root = b.dir.path().join("roms");
        let error = import_into(&b.db, &b.paths, &package, &root, false).unwrap_err();
        assert_eq!(error.code, "PORTABLE");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert!(!addcont_dir(&b.paths, "CUSA00000").exists());
        let leftovers = fs::read_dir(b.dir.path())
            .unwrap()
            .filter(|e| {
                let name = e.as_ref().unwrap().file_name();
                name.to_string_lossy().starts_with(".marquee-import-")
            })
            .count();
        assert_eq!(leftovers, 0);
    }

    /// Package `sources` and import the result into a second library.
    fn moved(
        a: &Library,
        b: &Library,
        platform: &str,
        title_id: &str,
        folder: Option<&str>,
        entry: &str,
        sources: Vec<(String, PathBuf)>,
    ) -> (Exported, Vec<Move>) {
        let manifest = Manifest {
            needs: Vec::new(),
            schema: portable::SCHEMA,
            platform: platform.into(),
            title_id: title_id.into(),
            title: "Test".into(),
            folder: folder.map(str::to_owned),
            entry: entry.into(),
            files: Vec::new(),
            runtime: RuntimeRef {
                id: "x".into(),
                version: None,
                os: "linux".into(),
                cpu: "x86_64".into(),
            },
        };
        let exported = write_package(Plan { manifest, sources }, a.dir.path()).unwrap();
        let root = b.dir.path().join("roms");
        verify_package(&exported.package).unwrap();
        import_into(&b.db, &b.paths, &exported.package, &root, false).unwrap();
        let (_, manifest) = open_package(&exported.package).unwrap();
        let moves = layout(&b.paths, &manifest, &root);
        (exported, moves)
    }

    #[test]
    fn programs_stay_executable_large_files_are_aligned_and_saves_stay_home() {
        let (a, b) = (library(), library());
        let game = a.dir.path().join("Novel-1.0-pc");
        let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        put(&game.join("Novel.sh"), b"#!/bin/sh\n");
        fs::set_permissions(game.join("Novel.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        put(&game.join("game/archive.rpa"), &big);
        put(&game.join("game/saves/1-1-LT1.save"), b"mine");
        put(&game.join("log.txt"), b"mine too");
        let mut sources = Vec::new();
        collect_without(&game, "game", &in_folder_save, &mut sources).unwrap();
        let (exported, moves) = moved(
            &a,
            &b,
            "renpy",
            "",
            Some("Novel-1.0-pc"),
            "Novel.sh",
            sources,
        );
        let (mut zip, manifest) = open_package(&exported.package).unwrap();
        assert_eq!(manifest.files.len(), 2);
        let start = zip.by_name("game/game/archive.rpa").unwrap().data_start();
        assert_eq!(start % BLOCK, 0);
        // Sharing depends on the filesystem; it must never change the contents.
        assert!(exported.shared_bytes <= big.len() as u64);
        let there = &moves[0].to;
        assert_eq!(fs::read(there.join("game/archive.rpa")).unwrap(), big);
        let mode = |name: &str| fs::metadata(there.join(name)).unwrap().permissions().mode();
        assert_ne!(mode("Novel.sh") & 0o111, 0);
        assert_eq!(mode("game/archive.rpa") & 0o111, 0);
        assert!(!there.join("game/saves").exists());
    }

    #[test]
    fn installed_ps3_games_updates_and_switch_add_ons_go_to_their_emulator() {
        let (a, b) = (library(), library());
        let source = a.dir.path().join("files");
        put(&source.join("one"), b"one");
        let at = |name: &str| (name.to_owned(), source.join("one"));
        let (_, moves) = moved(
            &a,
            &b,
            "ps3",
            "BCES00129",
            None,
            "Disc.iso",
            vec![at("game/Disc.iso"), at("update/USRDIR/EBOOT.BIN")],
        );
        assert_eq!(moves[1].to, ps3_hdd(&b.paths).join("BCES00129"));
        assert!(moves[1].to.join("USRDIR/EBOOT.BIN").is_file());
        let dlc = "Game [DLC] [01007EF00011F001][v0].nsp";
        let (_, moves) = moved(
            &a,
            &b,
            "switch",
            "",
            None,
            "Game [01007EF00011E800].xci",
            vec![
                at("game/Game [01007EF00011E800].xci"),
                at(&format!("extra/{dlc}")),
            ],
        );
        assert!(switch_content(&b.paths).join(dlc).is_file());
        assert_eq!(moves.len(), 2);
        assert!(same_switch_title(
            switch_id("x [01007EF00011E800]").unwrap(),
            switch_id(dlc).unwrap()
        ));
        assert!(!same_switch_title(
            0x0100_7EF0_0011_E000,
            0x0100_4230_0C4F_6000
        ));
    }

    #[test]
    fn an_archive_is_covered_only_when_every_game_file_is_packaged() {
        let (a, b) = (library(), library());
        let source = a.dir.path().join("files");
        put(&source.join("disc.iso"), b"disc contents");
        moved(
            &a,
            &b,
            "ps2",
            "",
            None,
            "disc.iso",
            vec![("game/disc.iso".into(), source.join("disc.iso"))],
        );
        let archive = |name: &str, extra: &[(&str, &[u8])]| {
            let path = a.dir.path().join(name);
            let mut zip = ZipWriter::new(File::create(&path).unwrap());
            let all: &[(&str, &[u8])] = &[("renamed.iso", b"disc contents")];
            for (member, contents) in all.iter().chain(extra) {
                zip.start_file(*member, SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(contents).unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let whole = archive("whole.zip", &[("Vimm's Lair.txt", b"note")]);
        let more = archive("more.zip", &[("update.pkg", b"not packaged")]);
        let report = package_coverage(&[whole, more], a.dir.path()).unwrap();
        assert!(report[0].covered);
        assert!(!report[1].covered);
        assert_eq!(report[1].missing, ["update.pkg"]);
    }

    #[test]
    fn cue_sheets_list_only_files_beside_them() {
        let dir = tempfile::tempdir().unwrap();
        let cue = dir.path().join("a.cue");
        fs::write(
            &cue,
            "FILE \"a (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\n",
        )
        .unwrap();
        assert_eq!(cue_files(&cue).unwrap(), ["a (Track 1).bin"]);
        fs::write(&cue, "FILE \"../secret\" BINARY\n").unwrap();
        assert!(cue_files(&cue).is_err());
    }

    #[test]
    fn a_game_folder_takes_the_name_of_its_title_folder() {
        for (path, name) in [
            ("/library/ps4/Stray [CUSA24899]/game", "Stray [CUSA24899]"),
            ("/library/ps4/Stray [CUSA24899]", "Stray [CUSA24899]"),
        ] {
            assert_eq!(game_folder_name(Path::new(path)).unwrap(), name);
        }
    }

    #[test]
    fn a_ps3_disc_folder_moves_to_a_library_folder() {
        let (a, b) = (library(), library());
        let source = a.dir.path().join("files");
        put(&source.join("one"), b"one");
        let at = |name: &str| (name.to_owned(), source.join("one"));
        let (_, moves) = moved(
            &a,
            &b,
            "ps3",
            "BCUS00000",
            Some("Game [BCUS00000]"),
            PS3_DISC_ENTRY,
            vec![
                at("game/PS3_DISC.SFB"),
                at("game/PS3_GAME/USRDIR/EBOOT.BIN"),
            ],
        );
        // Not RPCS3's own folder, which is only for installed games.
        assert_eq!(moves[0].to, b.dir.path().join("roms/Test [BCUS00000]/game"));
        assert!(is_ps3_disc_eboot(&moves[0].to.join(PS3_DISC_ENTRY)));
        assert!(!is_ps3_disc_eboot(Path::new(
            "/hdd/NPUB00000/USRDIR/EBOOT.BIN"
        )));
    }

    #[test]
    fn links_are_not_packaged() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/etc/hostname", dir.path().join("link")).unwrap();
        assert!(collect(dir.path(), "game", &mut Vec::new()).is_err());
    }
}
