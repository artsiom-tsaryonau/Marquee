//! Emulators Marquee installs and owns, described by `catalog/emulators/*.json`.
//!
//! Everything lives under Marquee's data folder: the program in
//! `runners/<id>/current`, and the emulator's own settings, BIOS, memory cards and
//! save states in `<id>/xdg-config`. Updating replaces the program only. Removing
//! the program keeps the user data until that is removed on purpose.
//!
//! Package managers (Flatpak and friends) are an advanced alternative: the
//! catalogue lists the command so it can be shown, but Marquee never runs it.

use crate::db::Db;
use crate::error::{AppError, Result};
use crate::http;
use crate::model::{BiosState, CoreEvent};
use crate::paths::Paths;
use crate::sessions::EventSink;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

const CATALOGUE: &[&str] = &[
    include_str!("../../../catalog/emulators/renpy.json"),
    include_str!("../../../catalog/emulators/windows.json"),
    include_str!("../../../catalog/emulators/order1886.json"),
    include_str!("../../../catalog/emulators/shadps4-ngs2.json"),
    include_str!("../../../catalog/emulators/rpcs3-fixed.json"),
    include_str!("../../../catalog/emulators/kyty-demons-souls.json"),
    include_str!("../../../catalog/emulators/xenia.json"),
    include_str!("../../../catalog/emulators/ymir.json"),
    include_str!("../../../catalog/emulators/blastem.json"),
    include_str!("../../../catalog/emulators/duckstation.json"),
    include_str!("../../../catalog/emulators/pcsx2.json"),
    include_str!("../../../catalog/emulators/flycast.json"),
    include_str!("../../../catalog/emulators/cemu.json"),
    include_str!("../../../catalog/emulators/rpcs3.json"),
    include_str!("../../../catalog/emulators/ppsspp.json"),
    include_str!("../../../catalog/emulators/vita3k.json"),
    include_str!("../../../catalog/emulators/dolphin.json"),
    include_str!("../../../catalog/emulators/eden.json"),
    include_str!("../../../catalog/emulators/xemu.json"),
    include_str!("../../../catalog/emulators/azahar.json"),
    include_str!("../../../catalog/emulators/mgba.json"),
    include_str!("../../../catalog/emulators/mesen.json"),
    include_str!("../../../catalog/emulators/rmg.json"),
    include_str!("../../../catalog/emulators/melonds.json"),
    include_str!("../../../catalog/emulators/fbneo.json"),
    include_str!("../../../catalog/emulators/shadps4.json"),
    include_str!("../../../catalog/emulators/kytyps5.json"),
];

/// A file Marquee writes into an emulator's config folder before it starts, only
/// when it is missing, so the emulator skips its first-run wizard.
#[derive(Debug, Clone, Deserialize)]
pub struct SeedFile {
    /// Relative to the emulator's `XDG_CONFIG_HOME`, or its `XDG_DATA_HOME` when
    /// `root` is `data` (the sibling `xdg-data` folder).
    pub path: String,
    pub contents: String,
    #[serde(default)]
    pub root: Option<String>,
}

/// A whole INI section written once: only when the file has no `[section]` yet, so
/// whatever the owner later sets there (another layout, a controller) is kept.
#[derive(Debug, Clone, Deserialize)]
pub struct SeedSection {
    pub path: String,
    #[serde(default)]
    pub root: Option<String>,
    pub section: String,
    /// The section's lines, without its `[header]`.
    pub contents: String,
}

/// One `key = value` in an INI or flat TOML file under the emulator's folders.
#[derive(Debug, Clone, Deserialize)]
pub struct EnforcedSetting {
    pub path: String,
    #[serde(default)]
    pub root: Option<String>,
    pub section: String,
    pub key: String,
    pub value: String,
}

/// The emulator's `XDG_CONFIG_HOME`, or the sibling `xdg-data` for `root: data`.
fn seed_base(home: &Path, root: Option<&str>) -> Option<PathBuf> {
    match root {
        None | Some("config") => Some(home.to_path_buf()),
        Some("data") => home.parent().map(|parent| parent.join("xdg-data")),
        Some(_) => None,
    }
}

/// Re-apply the entry's enforced settings; the file is rewritten only on change.
fn apply_settings(def: &EmulatorDef, home: &Path) {
    let mut by_file: Vec<(PathBuf, Vec<&EnforcedSetting>)> = Vec::new();
    for setting in &def.settings {
        let rel = Path::new(&setting.path);
        if !rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        let Some(base) = seed_base(home, setting.root.as_deref()) else {
            continue;
        };
        let target = base.join(rel);
        match by_file.iter_mut().find(|(path, _)| *path == target) {
            Some((_, list)) => list.push(setting),
            None => by_file.push((target, vec![setting])),
        }
    }
    for (target, settings) in by_file {
        let before = fs::read_to_string(&target).unwrap_or_default();
        let after = settings.iter().fold(before.clone(), |text, s| {
            let value = match seed_base(home, Some("data")) {
                Some(data) if s.value.contains("{xdg-data}") => {
                    s.value.replace("{xdg-data}", &data.to_string_lossy())
                }
                _ => s.value.clone(),
            };
            crate::bios::set_ini_value(&text, &s.section, &s.key, &value)
        });
        write_if_changed(&target, &before, &after);
    }
}

/// Write the entry's seed files under `home` unless they already exist, then
/// re-apply its enforced settings.
pub fn seed_config(def: &EmulatorDef, home: &Path) {
    // Flycast and others make only the last folder of the path their saves go to.
    for folder in [None, Some("data")] {
        if let Some(folder) = seed_base(home, folder) {
            let _ = fs::create_dir_all(folder);
        }
    }
    crate::pads::after_stream(&def.id, home);
    write_seeds(def, home);
    write_seed_sections(def, home);
    apply_settings(def, home);
    match def.id.as_str() {
        "rmg" => add_controller(&home.join("RMG/mupen64plus.cfg"), crate::pads::rmg),
        "dolphin" => add_controller(&home.join("dolphin-emu/GCPadNew.ini"), crate::pads::dolphin),
        "melonds" => add_controller(&home.join("melonDS/melonDS.toml"), crate::pads::melonds),
        "cemu" => add_controller(
            &home.join("Cemu/controllerProfiles/controller0.xml"),
            crate::pads::cemu,
        ),
        _ => {}
    }
}

fn add_controller(target: &Path, with: fn(&str) -> String) {
    let before = fs::read_to_string(target).unwrap_or_default();
    write_if_changed(target, &before, &with(&before));
}

/// Settings are a convenience: a file that cannot be written must not stop the game.
fn write_if_changed(target: &Path, before: &str, after: &str) {
    let Some(parent) = target.parent().filter(|_| after != before) else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    if let Ok(mut tmp) = tempfile::NamedTempFile::new_in(parent) {
        if std::io::Write::write_all(&mut tmp, after.as_bytes()).is_ok() {
            let _ = tmp.persist(target);
        }
    }
}

fn write_seed_sections(def: &EmulatorDef, home: &Path) {
    for seed in &def.seed_sections {
        let rel = Path::new(&seed.path);
        if !rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
            || seed.section.contains([']', '\n'])
        {
            continue;
        }
        let Some(base) = seed_base(home, seed.root.as_deref()) else {
            continue;
        };
        let target = base.join(rel);
        let before = fs::read_to_string(&target).unwrap_or_default();
        let header = format!("[{}]", seed.section);
        if before.lines().any(|line| line.trim() == header) {
            continue;
        }
        let mut after = before.clone();
        if !after.is_empty() && !after.ends_with('\n') {
            after.push('\n');
        }
        if !after.is_empty() {
            after.push('\n');
        }
        after.push_str(&header);
        after.push_str("\n\n");
        after.push_str(seed.contents.trim_end());
        after.push('\n');
        write_if_changed(&target, &before, &after);
    }
}

fn write_seeds(def: &EmulatorDef, home: &Path) {
    for seed in &def.seed {
        let rel = Path::new(&seed.path);
        let safe = rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if !safe {
            continue;
        }
        let Some(base) = seed_base(home, seed.root.as_deref()) else {
            continue;
        };
        let target = base.join(rel);
        if target.exists() {
            continue;
        }
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        // `{xdg-data}` is the emulator's data root, for configs that need absolute
        // paths (xemu's BIOS and hard disk). Quotes in it would break TOML strings.
        let contents = match seed_base(home, Some("data")) {
            Some(data) if seed.contents.contains("{xdg-data}") => {
                let data = data.to_string_lossy();
                if data.contains(['\'', '"']) {
                    continue;
                }
                seed.contents.replace("{xdg-data}", &data)
            }
            _ => seed.contents.clone(),
        };
        let _ = fs::write(&target, contents);
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// An icon fetched at install time for emulators that ship no image file.
fn fetch_icon(paths: &Paths, def: &EmulatorDef) {
    let Some(icon) = &def.icon_download else {
        return;
    };
    let dir = paths.cache_dir.join("art");
    let target = dir.join(format!("emulator-{}.png", def.id));
    if target.is_file() {
        return;
    }
    let Ok(bytes) = http::get_bytes(&icon.url) else {
        return;
    };
    if hex_sha256(&bytes) == icon.sha256.to_ascii_lowercase() && fs::create_dir_all(&dir).is_ok() {
        let _ = fs::write(&target, bytes);
    }
}

/// A firmware or BIOS file an emulator reads, from the emulator's own source.
#[derive(Debug, Clone, Deserialize)]
pub struct FirmwareDef {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub required: bool,
    /// Exact size in bytes, when the emulator checks one.
    #[serde(default)]
    pub size: Option<u64>,
    /// Known-good dumps. A file of the right size with one of these SHA-256s is
    /// accepted under any name and stored as `name`.
    #[serde(default)]
    pub sha256: Vec<String>,
    /// `config` or `data`: which isolated XDG folder holds the file.
    #[serde(default = "default_root")]
    pub root: String,
    /// Folder under that root.
    pub dir: String,
    #[serde(default)]
    pub note: String,
}

fn default_root() -> String {
    "config".into()
}

#[derive(Debug, Clone, Serialize)]
pub struct FirmwareStatus {
    pub name: String,
    pub required: bool,
    pub present: bool,
    pub path: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IconDownload {
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DirectDownload {
    pub url: String,
    pub sha256: String,
    pub version: String,
    /// Folder inside the archive that holds the program, when it is wrapped in one.
    #[serde(default)]
    pub archive_root: Option<String>,
    /// AppImage member inside a verified ZIP, unpacked before publication.
    #[serde(default)]
    pub appimage: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EmulatorDef {
    pub id: String,
    pub name: String,
    /// A start script shipped with Marquee (`catalog/launchers/<name>.sh`),
    /// written into the program folder as `binary` when the download lacks one.
    #[serde(default)]
    pub launcher: Option<String>,
    /// Title IDs this runner is for. It is the default for them and runs
    /// nothing else.
    #[serde(default)]
    pub titles: Vec<String>,
    /// Runner kind this emulator registers as (`duckstation`). Without one the
    /// emulator can be installed and opened, but library games do not launch
    /// through it yet.
    #[serde(default)]
    pub kind: Option<String>,
    pub systems: Vec<String>,
    /// GitHub `owner/repo` whose latest release carries the download. Leave empty
    /// and give `download` instead to use a direct link.
    #[serde(default)]
    pub github: String,
    #[serde(default)]
    pub asset_suffix: String,
    /// A direct link to an archive (`.AppImage`, `.zip`, `.tar.gz`, `.tar.xz`) with its pinned
    /// SHA-256. Changing the link or checksum in the catalogue file is how an
    /// emulator is updated.
    #[serde(default)]
    pub download: Option<DirectDownload>,
    #[serde(default)]
    pub asset_excludes: Vec<String>,
    /// When set, pick a GitHub release asset whose name contains this (case-insensitive).
    #[serde(default)]
    pub asset_contains: Option<String>,
    /// AppImage member inside a verified `.zip` when it is not a direct `download.appimage`.
    #[serde(default)]
    pub archive_appimage: Option<String>,
    /// The release keeps one tag forever, so the asset checksum identifies a version.
    #[serde(default)]
    pub rolling: bool,
    /// Launcher inside the extracted AppImage.
    pub binary: String,
    /// Folder under `XDG_CONFIG_HOME` that holds the emulator's user data.
    pub config_subdir: String,
    pub bios_subdir: Option<String>,
    pub bios_system: Option<String>,
    pub requirement: String,
    /// The keys Marquee's default setup gives a game, shown beside Play.
    #[serde(default)]
    pub keyboard: Option<String>,
    /// Takes the controller of a TV or phone without any setup; checked with a game.
    /// Games of the others are not offered there.
    #[serde(default)]
    pub gamepad: bool,
    /// Added when a game plays on the private screen, for an emulator that takes either
    /// the keyboard or one named controller.
    #[serde(default)]
    pub stream_args: Vec<String>,
    /// Arguments that start a game, with `{rom}` standing for the image path and
    /// `{folder}` for the name of the folder holding it.
    /// Used by systems that run through this emulator (`kind` = `emulator`).
    #[serde(default = "default_launch")]
    pub launch: Vec<String>,
    /// Arguments required to open the emulator's own UI, without a game.
    #[serde(default)]
    pub open_args: Vec<String>,
    /// Extra `NAME=value` environment for every start (for example a locale).
    #[serde(default)]
    pub env: Vec<String>,
    /// Added before the launch arguments when games open fullscreen.
    #[serde(default)]
    pub fullscreen_args: Vec<String>,
    /// Added when games open in a window (for emulators that remember fullscreen).
    #[serde(default)]
    pub windowed_args: Vec<String>,
    /// Config files written before launch when missing (skips first-run wizards).
    #[serde(default)]
    pub seed: Vec<SeedFile>,
    /// INI-style keys Marquee re-applies before every launch (window chrome,
    /// prompts). Everything else in the file stays the emulator's.
    #[serde(default)]
    pub settings: Vec<EnforcedSetting>,
    /// INI sections written once when absent (default input layouts).
    #[serde(default)]
    pub seed_sections: Vec<SeedSection>,
    /// Icon to fetch at install time when the download holds no image.
    #[serde(default)]
    pub icon_download: Option<IconDownload>,
    /// Firmware or BIOS files this emulator reads, checked and filled from the inbox.
    #[serde(default)]
    pub firmware: Vec<FirmwareDef>,
}

fn default_launch() -> Vec<String> {
    vec!["{rom}".into()]
}

/// What the user can change per emulator.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    /// Extra command-line arguments, one value each, added before any disc.
    #[serde(default)]
    pub args: Vec<String>,
}

pub fn config_key(id: &str) -> String {
    format!("emulator.{id}.config")
}

pub fn config(db: &Db, id: &str) -> Result<Config> {
    Ok(db
        .get_setting(&config_key(id))?
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

/// Trim, drop empty values and refuse anything that could not be one plain argument.
pub fn clean_args(args: &[String]) -> Result<Vec<String>> {
    let cleaned: Vec<String> = args
        .iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    if cleaned.len() > 16
        || cleaned
            .iter()
            .any(|a| a.len() > 512 || a.contains(['\0', '\n', '\r']))
    {
        return Err(AppError::new(
            "BAD_REQUEST",
            "Use up to 16 arguments of at most 512 characters, one per field",
        ));
    }
    Ok(cleaned)
}

pub(crate) fn validate_managed_args(id: &str, args: &[String]) -> Result<()> {
    if id == "xenia"
        && args.iter().any(|arg| {
            [
                "storage_root",
                "content_root",
                "cache_root",
                "config",
                "portable",
                "log_file",
            ]
            .iter()
            .any(|name| arg.trim_start_matches('-').split('=').next() == Some(name))
        })
    {
        return Err(AppError::new(
            "BAD_REQUEST",
            "Marquee manages Xenia storage and configuration paths",
        ));
    }
    Ok(())
}

pub fn set_config(db: &Db, id: &str, args: &[String]) -> Result<Config> {
    let mut args = clean_args(args)?;
    validate_managed_args(id, &args)?;
    if id == "mgba" {
        let mut count = 0;
        for arg in &mut args {
            if let Some(folder) = arg.strip_prefix("--marquee-games=") {
                count += 1;
                let folder = marquee_platform::canonicalize(folder)
                    .map_err(|_| AppError::new("PATH", "Select an existing game folder"))?;
                let home = marquee_platform::home_dir()
                    .and_then(|h| marquee_platform::canonicalize(h).ok());
                if !folder.is_dir()
                    || folder.parent().is_none()
                    || home.as_ref() == Some(&folder)
                    || folder.to_string_lossy().contains(':')
                {
                    return Err(AppError::new("PATH", "Select a specific game folder, not your home or filesystem root, without a colon in its path"));
                }
                *arg = format!("--marquee-games={}", folder.display());
            }
        }
        if count > 1 {
            return Err(AppError::new("BAD_REQUEST", "Select one mGBA game folder"));
        }
    }
    let cfg = Config { args };
    db.set_setting(&config_key(id), &serde_json::to_string(&cfg)?)?;
    Ok(cfg)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
    pub bin: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmulatorSetupBuild {
    pub system: String,
    pub title_id: String,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmulatorInfo {
    /// A bundled launcher whose executable is supplied by the title setup workflow.
    pub setup_build: Option<EmulatorSetupBuild>,
    /// Firmware files this emulator reads and whether each is in place.
    pub firmware: Vec<FirmwareStatus>,
    pub launch_presentation: String,
    pub source_build: bool,
    pub source_receipt: Option<serde_json::Value>,
    pub can_rollback: bool,
    pub id: String,
    pub name: String,
    pub systems: Vec<String>,
    /// True when games in the library launch through this emulator.
    pub integrated: bool,
    pub upstream: String,
    pub requirement: String,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    /// `not_installed`, `ready` or `update`.
    pub status: String,
    /// Where the program lives (when installed).
    pub program_dir: Option<PathBuf>,
    /// Where settings, saves and BIOS live.
    pub data_dir: PathBuf,
    pub bios_dir: Option<PathBuf>,
    /// The emulator's own icon, copied out of the install so the UI can show it.
    pub icon: Option<PathBuf>,
    /// Extra launch arguments the user configured.
    pub args: Vec<String>,
}

pub fn catalogue() -> Result<Vec<EmulatorDef>> {
    CATALOGUE
        .iter()
        .map(|raw| Ok(serde_json::from_str(raw)?))
        .collect()
}

pub fn find(id: &str) -> Result<EmulatorDef> {
    catalogue()?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| AppError::new("EMULATOR_UNKNOWN", format!("unknown emulator: {id}")))
}

pub fn setting_key(id: &str) -> String {
    format!("emulator.{id}")
}

pub fn latest_key(id: &str) -> String {
    format!("emulator.{id}.latest")
}

pub fn runner_id(id: &str) -> String {
    format!("runner.{id}.marquee")
}

pub fn program_dir(paths: &Paths, id: &str) -> PathBuf {
    paths.data_dir.join("runners").join(id).join("current")
}

/// The emulator's isolated `XDG_CONFIG_HOME`.
fn bundled_launcher(name: &str) -> Option<&'static str> {
    match name {
        "kyty" | "kyty-demons-souls" => Some(include_str!(
            "../../../catalog/launchers/kyty-demons-souls.sh"
        )),
        "order1886" => Some(include_str!("../../../catalog/launchers/order1886.sh")),
        "renpy" => Some(include_str!("../../../catalog/launchers/renpy.sh")),
        "shadps4-ngs2" => Some(include_str!("../../../catalog/launchers/shadps4-ngs2.sh")),
        "rpcs3-fixed" => Some(include_str!("../../../catalog/launchers/rpcs3-fixed.sh")),
        "windows" => Some(include_str!("../../../catalog/launchers/windows.py")),
        _ => None,
    }
}

fn write_launcher(target: &Path, name: &str) -> Result<()> {
    let script = bundled_launcher(name)
        .ok_or_else(|| AppError::new("SPAWN_FAILED", format!("unknown launcher: {name}")))?;
    // Never follow a link the downloaded archive may have put there.
    if target.symlink_metadata().is_ok() {
        fs::remove_file(target)?;
    }
    fs::write(target, script)?;
    marquee_platform::set_mode(target, 0o755)?;
    Ok(())
}

pub fn config_home(paths: &Paths, id: &str) -> PathBuf {
    paths.data_dir.join(id).join("xdg-config")
}

pub fn bios_dir(paths: &Paths, def: &EmulatorDef) -> Option<PathBuf> {
    def.bios_subdir
        .as_ref()
        .map(|sub| config_home(paths, &def.id).join(sub))
}

pub fn installed(db: &Db, id: &str) -> Result<Option<Installed>> {
    Ok(db
        .get_setting(&setting_key(id))?
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| serde_json::from_str(&raw).ok()))
}

/// The icon shipped inside the unpacked AppImage, copied into the art cache once.
fn ensure_icon(paths: &Paths, def: &EmulatorDef) -> Option<PathBuf> {
    let dir = paths.cache_dir.join("art");
    for ext in ["png", "svg"] {
        let cached = dir.join(format!("emulator-{}.{ext}", def.id));
        if cached.is_file() {
            return Some(cached);
        }
    }
    let mut found: Vec<(u8, PathBuf)> = fs::read_dir(program_dir(paths, &def.id))
        .ok()?
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            if !path.is_file() || !matches!(ext.as_str(), "png" | "svg") || name.starts_with('.') {
                return None;
            }
            let rank = if name.contains(&def.id) { 0 } else { 1 };
            Some((rank, path))
        })
        .collect();
    found.sort();
    let (_, source) = found.into_iter().next()?;
    if fs::metadata(&source).ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    let ext = source.extension()?.to_str()?.to_ascii_lowercase();
    fs::create_dir_all(&dir).ok()?;
    let target = dir.join(format!("emulator-{}.{ext}", def.id));
    fs::copy(&source, &target).ok()?;
    Some(target)
}

pub fn info(
    paths: &Paths,
    def: &EmulatorDef,
    installed: Option<&Installed>,
    latest: Option<&str>,
    cfg: &Config,
) -> EmulatorInfo {
    let setup_build = if is_local(def) {
        crate::setup::builds()
            .unwrap_or_default()
            .into_iter()
            .find(|build| build.emulator == def.id && build.required)
    } else {
        None
    };
    let build_ready = setup_build
        .as_ref()
        .is_none_or(|build| build.built(&paths.data_dir));
    let present = build_ready
        && installed.is_some_and(|i| program_dir(paths, &def.id).join(&i.bin).is_file());
    let status = match (present, installed, latest) {
        (false, _, _) | (_, None, _) => "not_installed",
        (_, Some(i), Some(l)) if i.version != l => "update",
        _ => "ready",
    };
    EmulatorInfo {
        setup_build: setup_build.as_ref().and_then(|build| build.titles.first().map(|title_id| EmulatorSetupBuild {
            system: build.system.clone(), title_id: title_id.clone(), ready: build_ready,
        })),
        launch_presentation: match def.id.as_str() {
            "melonds" => "Library Play boots a DS cartridge directly. Mouse controls the touch screen. Source builds keep saves and states in Marquee's isolated data folders; DSi is not configured.",
            "blastem" => "Library Play boots a Genesis cartridge directly. No BIOS is needed. Arrows move; A/S/D are A/B/C; Enter is Start; Esc opens the menu. Config, saves and states stay in Marquee’s isolated folders.",
            "fbneo" => "Library Play passes a zipped Neo Geo ROM set to the SDL2 frontend. A matching BIOS and any parent sets must be beside the game. F12 exits; Tab opens in-game controls. A display is required.",
            "duckstation" => "Library Play hides the main window with -nogui and shows the game fullscreen. A display is still required.",
            "mgba" => "Open uses Qt. To launch only the game window, add --marquee-sdl, -f, then an absolute game path as separate arguments. GB/GBC library Play uses Qt with the selected game. SDL is an optional game-only frontend; neither is displayless emulation.",
            "rpcs3" => "Library Play uses --no-gui with a verified base-disc ISO and the managed firmware/save profile. Tools opens RPCS3 configuration separately.",
            "rpcs3-fixed" => "Library Play starts an installed PS3 game with Marquee's fixed RPCS3. Set up builds the required pinned revision before registering the launcher. Firmware, installed games, saves and settings are shared with the released RPCS3 profile.",
            "shadps4-ngs2" => "Library Play starts a prepared PS4 game directly with Marquee's patched shadPS4. Set up builds the required pinned revision before registering the launcher. Saves, settings and shader cache are shared with the released shadPS4 profile.",
            "shadps4" => "Experimental. Library Play passes -g and the prepared eboot or game folder. Tools still opens Big Picture. Config, saves and shader cache stay under Marquee's isolated XDG folders. Package extraction and a PS4 system descriptor remain separate.",
            "xenia" => "Experimental native Linux runner. Library Play starts a verified Xbox 360 ISO directly using Vulkan and keyboard controller emulation. Enter is Start; WASD moves, arrows look, and J/K/U/I are A/B/X/Y. Saves, content, config and cache stay inside Marquee. Game compatibility still requires live validation.",
            "kytyps5" => "Experimental. Library Play starts a decrypted PS5 game folder in a sandbox. Saves and the shader cache stay inside Marquee. Each game needs its own live test.",
            _ => "Marquee currently opens this emulator’s own interface. Direct game launch and displayless execution need a separate verified adapter; no generic headless flag is applied.",
        }.into(),
        source_build: crate::source_builds::supported(&def.id),
        source_receipt: fs::read(program_dir(paths, &def.id).join("source-build.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok()),
        can_rollback: program_dir(paths, &def.id)
            .with_file_name("previous")
            .join("installed.json")
            .is_file(),
        id: def.id.clone(),
        name: def.name.clone(),
        systems: def.systems.clone(),
        integrated: def.kind.is_some(),
        firmware: firmware_status(paths, def),
        upstream: def
            .download
            .as_ref()
            .map_or_else(|| def.github.clone(), |d| d.url.clone()),
        requirement: def.requirement.clone(),
        installed_version: installed.filter(|_| present).map(|i| i.version.clone()),
        latest_version: latest.map(str::to_string),
        status: status.into(),
        program_dir: present.then(|| program_dir(paths, &def.id)),
        data_dir: config_home(paths, &def.id),
        bios_dir: bios_dir(paths, def),
        icon: if present {
            ensure_icon(paths, def)
        } else {
            None
        },
        args: cfg.args.clone(),
    }
}

struct Release {
    version: String,
    name: String,
    url: String,
    sha256: String,
}

fn pick(def: &EmulatorDef, release: &serde_json::Value) -> Result<Release> {
    let tag = release
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::new("NETWORK", "GitHub release has no tag"))?;
    let suffix = def.asset_suffix.to_ascii_lowercase();
    let contains = def.asset_contains.as_deref().map(str::to_ascii_lowercase);
    let asset = release
        .get("assets")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .find(|a| {
            a.get("name").and_then(|n| n.as_str()).is_some_and(|n| {
                let lower = n.to_ascii_lowercase();
                let matches = if let Some(needle) = &contains {
                    lower.contains(needle)
                } else {
                    lower.ends_with(&suffix)
                };
                matches && !def.asset_excludes.iter().any(|x| lower.contains(x))
            })
        })
        .ok_or_else(|| {
            AppError::new(
                "NETWORK",
                format!(
                    "{} {tag} has no download named *{}",
                    def.name, def.asset_suffix
                ),
            )
        })?;
    let text = |key: &str| asset.get(key).and_then(|v| v.as_str());
    let sha256 = text("digest")
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| {
            AppError::new(
                "NETWORK",
                format!(
                    "{} publishes no checksum, so Marquee will not install it",
                    def.name
                ),
            )
        })?;
    let version = if def.rolling {
        format!("{tag}-{}", &sha256[..sha256.len().min(8)])
    } else {
        tag.to_string()
    };
    Ok(Release {
        version,
        name: text("name").unwrap_or("emulator.AppImage").to_string(),
        url: {
            let url = text("browser_download_url")
                .ok_or_else(|| AppError::new("NETWORK", "download has no URL"))?
                .to_string();
            if !http::github_release_asset(&url, &def.github) {
                return Err(AppError::new(
                    "NETWORK",
                    "release asset URL is not on the recipe repository",
                ));
            }
            url
        },
        sha256,
    })
}

/// A runner that is only a script shipped with Marquee: nothing to download.
pub(crate) fn is_local(def: &EmulatorDef) -> bool {
    def.download.is_none() && def.github.is_empty() && def.launcher.is_some()
}

/// Its version follows the script, so an updated Marquee offers the update.
fn local_version(def: &EmulatorDef) -> String {
    use sha2::{Digest, Sha256};
    let script = def.launcher.as_deref().and_then(bundled_launcher);
    let digest = format!("{:x}", Sha256::digest(script.unwrap_or_default()));
    format!("bundled-{}", &digest[..12])
}

fn latest(def: &EmulatorDef) -> Result<Release> {
    if is_local(def) {
        return Ok(Release {
            version: local_version(def),
            name: String::new(),
            url: String::new(),
            sha256: String::new(),
        });
    }
    if let Some(d) = &def.download {
        let sha256 = d.sha256.to_ascii_lowercase();
        if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(AppError::new(
                "NETWORK",
                format!(
                    "{} has no valid pinned SHA-256 in its catalogue file",
                    def.name
                ),
            ));
        }
        let name = d.url.rsplit('/').next().unwrap_or("emulator").to_string();
        return Ok(Release {
            version: d.version.clone(),
            name,
            url: d.url.clone(),
            sha256,
        });
    }
    let json = http::get_json(&format!(
        "https://api.github.com/repos/{}/releases/latest",
        def.github
    ))?;
    pick(def, &json)
}

/// Ask GitHub which version is newest, without downloading anything.
pub fn latest_version(def: &EmulatorDef) -> Result<String> {
    if crate::source_builds::supported(&def.id) {
        return crate::source_builds::version(&def.id);
    }
    Ok(latest(def)?.version)
}

fn say(sink: &Arc<dyn EventSink>, id: &str, message: impl Into<String>) {
    sink.emit(CoreEvent::ToolInstallProgress {
        tool_id: id.into(),
        message: message.into(),
    });
}

/// Download, verify against the published checksum, unpack into a staging folder
/// and only then swap it in, so a failed update leaves the working install alone.
fn install_local(paths: &Paths, def: &EmulatorDef) -> Result<Installed> {
    let current = program_dir(paths, &def.id);
    fs::create_dir_all(&current)?;
    let name = def.launcher.as_deref().unwrap_or_default();
    write_launcher(&current.join(&def.binary), name)?;
    fs::create_dir_all(config_home(paths, &def.id))?;
    Ok(Installed {
        version: local_version(def),
        bin: def.binary.clone(),
    })
}

pub fn install(paths: &Paths, def: &EmulatorDef, sink: &Arc<dyn EventSink>) -> Result<Installed> {
    crate::needs_linux(&def.name)?;
    if crate::source_builds::supported(&def.id) {
        return Err(AppError::new(
            "SOURCE_BUILD_REQUIRED",
            "Use Build from source for this emulator",
        ));
    }
    if is_local(def) {
        if crate::setup::builds()?.into_iter().any(|build| {
            build.emulator == def.id && build.required && !build.built(&paths.data_dir)
        }) {
            return Err(AppError::new(
                "SETUP_REQUIRED",
                "Set up this emulator from its game page or Tools to build the required version",
            ));
        }
        return install_local(paths, def);
    }
    say(sink, &def.id, format!("Looking up {}…", def.name));
    let release = latest(def)?;
    let prefix = paths.data_dir.join("runners").join(&def.id);
    fs::create_dir_all(&prefix)?;
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(&prefix)?;
    let part = work.path().join(format!(
        "download-{}",
        release.name.replace(['/', '\\'], "_")
    ));
    say(sink, &def.id, format!("Downloading {}…", release.name));
    let mut last = 0u64;
    let rule = if def.download.is_some() {
        http::UrlRule::Exact(release.url.as_str())
    } else {
        http::UrlRule::GithubRelease(def.github.as_str())
    };
    http::download_verified(
        &release.url,
        &release.sha256,
        &rule,
        &part,
        http::APPIMAGE_MAX_BYTES,
        Duration::from_secs(900),
        |n| {
            if n.saturating_sub(last) >= 8 * 1024 * 1024 {
                last = n;
                say(sink, &def.id, format!("Downloaded {} MiB…", n / 1_048_576));
            }
            Ok(())
        },
    )
    .map_err(|error| {
        if error.code == "CHECKSUM" {
            AppError::new(
                "NETWORK",
                "download did not match its published or pinned checksum",
            )
        } else {
            error
        }
    })?;
    say(sink, &def.id, "Unpacking…");
    let lower = release.name.to_ascii_lowercase();
    let root = if lower.ends_with(".zip")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
    {
        let out = work.path().join("extracted");
        fs::create_dir_all(&out)?;
        if lower.ends_with(".zip") {
            crate::ports::extract_zip(&part, &out)?;
        } else if lower.ends_with(".tar.xz") {
            crate::ports::extract_tar_xz(&part, &out)?;
        } else {
            crate::ports::extract_tar_gz(&part, &out)?;
        }
        let root = match def
            .download
            .as_ref()
            .and_then(|d| d.archive_root.as_deref())
        {
            Some(sub) if !sub.contains("..") && !sub.starts_with('/') => out.join(sub),
            _ => out,
        };
        let appimage_member = def
            .download
            .as_ref()
            .and_then(|d| d.appimage.as_deref())
            .or(def.archive_appimage.as_deref());
        let root = if let Some(member) = appimage_member {
            let path = Path::new(member);
            if path.is_absolute()
                || path
                    .components()
                    .any(|c| !matches!(c, std::path::Component::Normal(_)))
            {
                return Err(AppError::new("NETWORK", "Invalid AppImage member path"));
            }
            unpack_appimage(&root.join(path), work.path(), &def.binary)?
        } else {
            root
        };
        if let Some(name) = def.launcher.as_deref() {
            write_launcher(&root.join(&def.binary), name)?;
        }
        if !root.join(&def.binary).is_file() {
            return Err(AppError::new(
                "SPAWN_FAILED",
                format!(
                    "the archive has no {} (check `binary`/`archive_root`)",
                    def.binary
                ),
            ));
        }
        root
    } else {
        unpack_appimage(&part, work.path(), &def.binary)?
    };
    crate::snapshots::create(paths, &format!("emulator:{}", def.id), &[])?;
    let current = prefix.join("current");
    let old = prefix.join(format!(".old-{}", uuid::Uuid::new_v4()));
    let had_previous = current.exists();
    if had_previous {
        fs::rename(&current, &old)?;
    }
    if let Err(err) = fs::rename(&root, &current) {
        if had_previous {
            let _ = fs::rename(&old, &current);
        }
        return Err(err.into());
    }
    if had_previous {
        let _ = fs::remove_dir_all(&old);
    }
    fs::create_dir_all(config_home(paths, &def.id))?;
    fetch_icon(paths, def);
    Ok(Installed {
        version: release.version,
        bin: def.binary.clone(),
    })
}

fn unpack_appimage(part: &Path, work: &Path, binary: &str) -> Result<PathBuf> {
    marquee_platform::make_executable(part)?;
    let output = Command::new(part)
        .arg("--appimage-extract")
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| AppError::new("SPAWN_FAILED", format!("could not unpack: {e}")))?;
    // Some AppImages extract to a symlink (`squashfs-root -> ./AppDir`). Use the real
    // folder, and only if it stays inside the staging area.
    let root = marquee_platform::canonicalize(work.join("squashfs-root"))
        .ok()
        .filter(|real| real.starts_with(marquee_platform::canonicalize(work).unwrap_or_default()))
        .unwrap_or_else(|| work.join("squashfs-root"));
    if !output.status.success() || !root.join(binary).is_file() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::new(
            "SPAWN_FAILED",
            format!(
                "unpacking failed: {}",
                stderr.lines().rev().take(4).collect::<Vec<_>>().join(" | ")
            ),
        ));
    }
    Ok(root)
}

/// Delete the program. Settings, saves and BIOS stay unless `purge_data` is set.
pub fn uninstall(paths: &Paths, def: &EmulatorDef, purge_data: bool) -> Result<()> {
    let prefix = paths.data_dir.join("runners").join(&def.id);
    if prefix.exists() {
        fs::remove_dir_all(&prefix)?;
    }
    if purge_data {
        let data = paths.data_dir.join(&def.id);
        if data.exists() {
            fs::remove_dir_all(&data)?;
        }
    }
    Ok(())
}

/// `env XDG_*=… <program>`: the isolation travels with the command, so every
/// way of starting the emulator (library launch, Open button) is contained.
fn launch_command(
    paths: &Paths,
    id: &str,
    env: &str,
    extra_env: &[String],
    bin: &Path,
    args: &[String],
) -> Vec<String> {
    let root = paths.data_dir.join(id);
    let mut command = vec![
        env.to_string(),
        format!("XDG_CONFIG_HOME={}", config_home(paths, id).display()),
        format!("XDG_DATA_HOME={}", root.join("xdg-data").display()),
        format!("XDG_CACHE_HOME={}", root.join("xdg-cache").display()),
    ];
    if crate::source_builds::supported(id) {
        for name in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
            let value = std::env::var(name).ok();
            command.push(format!(
                "MARQUEE_HOST_{name}_SET={}",
                u8::from(value.is_some())
            ));
            if let Some(value) = value {
                command.push(format!("MARQUEE_HOST_{name}={value}"));
            }
        }
    }
    command.extend(extra_env.iter().cloned());
    command.push(bin.to_string_lossy().into_owned());
    command.extend(args.iter().cloned());
    if id == "xenia" {
        // Xenia does not use XDG for these paths. Pin every writable root
        // explicitly rather than allowing its portable/executable-directory fallback.
        for (flag, path) in [
            ("storage_root", root.join("xdg-data")),
            ("content_root", root.join("xdg-data/content")),
            ("cache_root", root.join("xdg-cache")),
            ("config", root.join("xdg-config/xenia-canary.config.toml")),
            ("log_file", root.join("xdg-cache/xenia.log")),
        ] {
            command.push(format!("--{flag}={}", path.display()));
        }
    }
    command
}

/// Start the emulator's own window (not a game), contained in its own folders.
pub fn open(paths: &Paths, def: &EmulatorDef, installed: &Installed, cfg: &Config) -> Result<()> {
    let bin = program_dir(paths, &def.id).join(&installed.bin);
    if !bin.is_file() {
        return Err(AppError::new(
            "RUNNER_MISSING",
            format!("{} is not installed", def.name),
        ));
    }
    crate::source_builds::require_runtime(paths, &def.id)?;
    for dir in ["xdg-config", "xdg-data", "xdg-cache"] {
        fs::create_dir_all(paths.data_dir.join(&def.id).join(dir))?;
    }
    let env = if Path::new("/usr/bin/env").is_file() {
        "/usr/bin/env"
    } else {
        "env"
    };
    seed_config(def, &config_home(paths, &def.id));
    let mut open_args: Vec<_> = def
        .open_args
        .iter()
        .filter(|arg| {
            !(cfg.args.contains(arg)
                || (def.id == "shadps4"
                    && arg.as_str() == "-b"
                    && cfg
                        .args
                        .iter()
                        .any(|v| matches!(v.as_str(), "-b" | "--big-picture"))))
        })
        .cloned()
        .collect();
    open_args.extend(cfg.args.iter().cloned());
    let command = launch_command(paths, &def.id, env, &def.env, &bin, &open_args);
    let (program, args) = command.split_first().expect("command is never empty");
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AppError::new("SPAWN_FAILED", format!("could not open {}: {e}", def.name)))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Make each installed emulator available as a launcher, run under its own
/// isolated config home. The launch command is `env XDG_CONFIG_HOME=… <program>`
/// so the isolation travels with the runner and the launch code needs no special case.
fn firmware_dir(paths: &Paths, def: &EmulatorDef, fw: &FirmwareDef) -> PathBuf {
    let root = if fw.root == "data" {
        paths.data_dir.join(&def.id).join("xdg-data")
    } else {
        config_home(paths, &def.id)
    };
    root.join(&fw.dir)
}

/// A file named like the entry, or else one whose bytes are a listed dump.
fn pick_firmware<'a>(fw: &FirmwareDef, files: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let sized = |p: &&PathBuf| {
        fw.size
            .is_none_or(|s| fs::metadata(p).is_ok_and(|m| m.len() == s))
    };
    let named = files.iter().filter(sized).find(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| name_matches(fw, n))
    });
    // Hashing is reserved for exact-size files of entries that list dumps.
    named.or_else(|| {
        files.iter().filter(sized).find(|p| {
            fw.size.is_some()
                && !fw.sha256.is_empty()
                && fs::read(p).is_ok_and(|bytes| {
                    let digest = hex_sha256(&bytes);
                    fw.sha256.iter().any(|h| h.eq_ignore_ascii_case(&digest))
                })
        })
    })
}

fn name_matches(fw: &FirmwareDef, file: &str) -> bool {
    std::iter::once(&fw.name)
        .chain(fw.aliases.iter())
        .any(|n| n.eq_ignore_ascii_case(file))
}

/// Which of an emulator's firmware files are in its folder.
pub fn firmware_status(paths: &Paths, def: &EmulatorDef) -> Vec<FirmwareStatus> {
    if def.id == "rpcs3" {
        let version = marquee_manager::ps3_firmware::installed_version(&paths.data_dir)
            .ok()
            .flatten();
        return vec![FirmwareStatus { name: "PS3 firmware".into(), required: true, present: version.is_some(),
            path: version.as_ref().map(|_| marquee_manager::ps3_firmware::flash_path(&paths.data_dir).to_string_lossy().into_owned()),
            note: version.map_or_else(|| "A stored PUP is not an installed firmware. Use RPCS3 firmware setup.".into(), |v| format!("Installed firmware files detected: {v}. Game compatibility is not yet tested.")) }];
    }

    def.firmware
        .iter()
        .map(|fw| {
            let dir = firmware_dir(paths, def, fw);
            let found = fs::read_dir(&dir).ok().and_then(|entries| {
                entries.flatten().map(|e| e.path()).find(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| name_matches(fw, n))
                        && fw
                            .size
                            .is_none_or(|s| fs::metadata(p).is_ok_and(|m| m.len() == s))
                })
            });
            FirmwareStatus {
                name: fw.name.clone(),
                required: fw.required,
                present: found.is_some(),
                path: found.map(|p| p.to_string_lossy().into_owned()),
                note: fw.note.clone(),
            }
        })
        .collect()
}

/// Copy any file under `source` (up to 3 levels deep) that an emulator's catalogue
/// entry names as firmware into that emulator's folder. Returns the names added.
/// Existing files are never overwritten.
pub fn import_firmware(paths: &Paths, source: &Path) -> Vec<String> {
    let Ok(defs) = catalogue() else {
        return Vec::new();
    };
    let mut files = Vec::new();
    collect(source, 3, &mut files);
    let mut added = Vec::new();
    for def in &defs {
        for fw in &def.firmware {
            let Some(src) = pick_firmware(fw, &files) else {
                continue;
            };
            let dir = firmware_dir(paths, def, fw);
            let target = dir.join(&fw.name);
            if target.exists() || fs::create_dir_all(&dir).is_err() {
                continue;
            }
            if fs::copy(src, &target).is_ok() {
                added.push(format!("{} ({})", fw.name, def.name));
            }
        }
    }
    added
}

fn collect(root: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_file() => out.push(path),
            Ok(t) if t.is_dir() && depth > 0 => collect(&path, depth - 1, out),
            _ => {}
        }
    }
}

/// An install made before this emulator moved into the catalogue (or by hand into
/// Marquee's own folder) is adopted as-is, so nothing is downloaded twice.
fn adopt_existing(db: &Db, paths: &Paths, def: &EmulatorDef) -> Result<()> {
    if installed(db, &def.id)?.is_none() && program_dir(paths, &def.id).join(&def.binary).is_file()
    {
        db.set_setting(
            &setting_key(&def.id),
            &serde_json::to_string(&Installed {
                version: "adopted".into(),
                bin: def.binary.clone(),
            })?,
        )?;
    }
    Ok(())
}

/// A launcher script ships inside Marquee, so an installed copy follows the
/// running build without reinstalling the emulator.
fn refresh_bundled_launcher(paths: &Paths, def: &EmulatorDef) -> Result<()> {
    let Some(name) = def.launcher.as_deref() else {
        return Ok(());
    };
    let target = program_dir(paths, &def.id).join(&def.binary);
    match (bundled_launcher(name), fs::read(&target)) {
        (Some(script), Ok(old)) if old != script.as_bytes() => write_launcher(&target, name),
        _ => Ok(()),
    }
}

/// The newest source whose launcher scripts have been written to this library.
const LAUNCHERS_FROM: &str = "launchers.source_time";

/// Whether a build from source of this age may rewrite installed launchers: an
/// older program opening the library later must not put older scripts back.
fn may_refresh_launchers(db: &Db, source_time: u64) -> Result<bool> {
    let newest = db
        .get_setting(LAUNCHERS_FROM)?
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    if source_time < newest {
        return Ok(false);
    }
    if source_time > newest {
        db.set_setting(LAUNCHERS_FROM, &source_time.to_string())?;
    }
    Ok(true)
}

pub fn sync_runners(db: &Db, paths: &Paths) -> Result<()> {
    let refresh = may_refresh_launchers(db, crate::build::source_time())?;
    for def in catalogue()? {
        adopt_existing(db, paths, &def)?;
        crate::source_builds::refresh_launcher(paths, &def.id)?;
        if refresh {
            refresh_bundled_launcher(paths, &def)?;
        }
        let Some(kind) = def.kind.as_deref() else {
            continue;
        };
        let Some(found) = installed(db, &def.id)? else {
            continue;
        };
        let bin = program_dir(paths, &def.id).join(&found.bin);
        if !bin.is_file() {
            continue;
        }
        if def.id == "xenia" {
            for name in ["xdg-config", "xdg-data", "xdg-cache"] {
                fs::create_dir_all(paths.data_dir.join(&def.id).join(name))?;
            }
        }
        let env = if Path::new("/usr/bin/env").is_file() {
            "/usr/bin/env"
        } else {
            "env"
        };
        let has_bios = bios_dir(paths, &def).is_some_and(|dir| {
            fs::read_dir(dir).is_ok_and(|mut e| e.any(|f| f.is_ok_and(|f| f.path().is_file())))
        });
        let (state, hint) = if has_bios || bios_dir(paths, &def).is_none() {
            (BiosState::Unverified, None)
        } else {
            (
                BiosState::Missing,
                bios_dir(paths, &def).map(|d| d.to_string_lossy().into_owned()),
            )
        };
        db.upsert_runner(
            &runner_id(&def.id),
            kind,
            &format!("{} (Marquee)", def.name),
            &launch_command(
                paths,
                &def.id,
                env,
                &def.env,
                &bin,
                &config(db, &def.id)?.args,
            ),
            state,
            hint.as_deref(),
            "marquee",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn patched_launcher_requires_its_current_build_before_install_or_ready_status() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(tmp.path().to_path_buf())).unwrap();
        let def = find("shadps4-ngs2").unwrap();
        let current = program_dir(&paths, &def.id);
        fs::create_dir_all(&current).unwrap();
        fs::write(current.join(&def.binary), b"launcher").unwrap();
        let installed = Installed {
            version: local_version(&def),
            bin: def.binary.clone(),
        };
        let cfg = Config { args: vec![] };
        let missing = info(&paths, &def, Some(&installed), None, &cfg);
        assert_eq!(missing.status, "not_installed");
        let target = missing.setup_build.unwrap();
        assert_eq!(target.system, "ps4");
        assert!(!target.ready);
        assert!(missing
            .launch_presentation
            .contains("starts a prepared PS4 game directly"));
        let sink: Arc<dyn EventSink> = Arc::new(crate::NoopSink);
        assert_eq!(
            install(&paths, &def, &sink).unwrap_err().code,
            "SETUP_REQUIRED"
        );
        let build = crate::setup::builds()
            .unwrap()
            .into_iter()
            .find(|b| b.emulator == def.id)
            .unwrap();
        let program = paths.data_dir.join(&build.program);
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(&program, b"program").unwrap();
        fs::write(program.with_file_name("revision"), "outdated").unwrap();
        assert_eq!(
            info(&paths, &def, Some(&installed), None, &cfg).status,
            "not_installed"
        );
        fs::write(program.with_file_name("revision"), build.revision.unwrap()).unwrap();
        assert!(install(&paths, &def, &sink).is_ok());
        let ready = info(&paths, &def, Some(&installed), None, &cfg);
        assert_eq!(ready.status, "ready");
        assert!(ready.setup_build.unwrap().ready);
    }

    #[test]
    fn an_older_build_does_not_put_older_launchers_back() {
        let db = Db::open_in_memory().unwrap();
        assert!(may_refresh_launchers(&db, 200).unwrap());
        assert!(may_refresh_launchers(&db, 200).unwrap());
        assert!(!may_refresh_launchers(&db, 100).unwrap());
        assert!(may_refresh_launchers(&db, 300).unwrap());
        assert!(!may_refresh_launchers(&db, 200).unwrap());
    }

    #[test]
    fn an_installed_launcher_follows_the_running_build() {
        let temp = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(temp.path().join("data"))).unwrap();
        let def = find("kyty-demons-souls").unwrap();
        let target = program_dir(&paths, &def.id).join(&def.binary);
        // Nothing is created for an emulator that is not installed.
        refresh_bundled_launcher(&paths, &def).unwrap();
        assert!(!target.exists());
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, "old").unwrap();
        refresh_bundled_launcher(&paths, &def).unwrap();
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            bundled_launcher("kyty-demons-souls").unwrap()
        );
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn xenia_keyboard_seed_has_unique_bindings_and_preserves_existing_settings() {
        let def = find("xenia").unwrap();
        assert!(def.env.contains(&"GDK_BACKEND=x11".into()));
        let mut tokens = std::collections::BTreeSet::new();
        for line in def.seed[0]
            .contents
            .lines()
            .filter(|l| l.starts_with("keybind_"))
        {
            let (_, value) = line.split_once('=').unwrap();
            for token in value.trim().trim_matches('"').split_whitespace() {
                assert!(tokens.insert(token), "conflicting keyboard token {token}");
            }
        }
        let temp = tempfile::tempdir().unwrap();
        seed_config(&def, temp.path());
        let path = temp.path().join("xenia-canary.config.toml");
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("keyboard_mode = 1"));
        fs::write(&path, "# user settings\n[HID]\nkeyboard_mode = 0\n").unwrap();
        seed_config(&def, temp.path());
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("keyboard_mode = 0"));
    }

    #[test]
    fn rmg_gets_a_keyboard_controller_once_and_keeps_the_owners_layout() {
        let def = find("rmg").unwrap();
        let seed = &def.seed_sections[0];
        let mut codes = std::collections::BTreeSet::new();
        for line in seed.contents.lines().filter(|l| l.contains("_Data = ")) {
            let code = line.split('"').nth(1).unwrap();
            assert!(codes.insert(code.to_string()), "key {code} bound twice");
        }
        assert_eq!(codes.len(), 18);
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("RMG/mupen64plus.cfg");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "[Core]\n\nOnScreenDisplay = True\n").unwrap();
        seed_config(&def, temp.path());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(
            "[Core]\n\nOnScreenDisplay = True\n\n[Rosalie's Mupen GUI - Input Plugin Profile 0]\n"
        ));
        // The first controller plays beside the keys, and is added only once.
        for line in [
            "DeviceType = 2",
            "A_InputType = \"-1;0\"",
            "A_Data = \"13;0\"",
            "ZTrigger_InputType = \"-1;1\"",
            "AnalogStickDown_ExtraData = \"0;1\"",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}");
        }
        seed_config(&def, temp.path());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        let owner =
            "[Rosalie's Mupen GUI - Input Plugin Profile 0]\n\nPluggedIn = True\nDeviceType = 4\n";
        fs::write(&path, owner).unwrap();
        seed_config(&def, temp.path());
        // The owner's layout stays as it was; only the update check, which
        // blocks every launch, is added after it.
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(owner));
        assert_eq!(
            &text[owner.len()..],
            "\n[Rosalie's Mupen GUI]\nCheckForUpdates = False\n"
        );
    }

    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn xemu_config_points_at_the_imported_bios_with_absolute_paths() {
        let def = find("xemu").unwrap();
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("xemu/xdg-config");
        seed_config(&def, &home);
        let toml =
            fs::read_to_string(temp.path().join("xemu/xdg-data/xemu/xemu/xemu.toml")).unwrap();
        let data = temp.path().join("xemu/xdg-data");
        assert!(toml.contains("show_welcome = false"));
        assert!(toml.contains(&format!(
            "flashrom_path = '{}/xemu/xemu/Complex_4627.bin'",
            data.display()
        )));
        assert!(!toml.contains("{xdg-data}"));
        let flash = def
            .firmware
            .iter()
            .find(|f| f.name == "Complex_4627.bin")
            .unwrap();
        assert!(flash.aliases.iter().any(|a| a == "Complex_4627v1.03.bin"));
    }

    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn xenia_pins_linux_build_and_keeps_writable_paths_in_managed_data() {
        let temp = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(temp.path().join("library with spaces"))).unwrap();
        let def = find("xenia").unwrap();
        assert_eq!(def.kind.as_deref(), Some("emulator"));
        let pin = def.download.unwrap();
        assert_eq!(
            pin.sha256,
            "56ec0ff5d629912aa0e95c6248176dcf6b9521611f98a777766e1d89d7bbcbaf"
        );
        let args = launch_command(
            &paths,
            "xenia",
            "/usr/bin/env",
            &[],
            Path::new("/program/AppRun"),
            &[],
        );
        for (flag, suffix) in [
            ("storage_root", "xenia/xdg-data"),
            ("content_root", "xenia/xdg-data/content"),
            ("cache_root", "xenia/xdg-cache"),
            ("config", "xenia/xdg-config/xenia-canary.config.toml"),
            ("log_file", "xenia/xdg-cache/xenia.log"),
        ] {
            assert!(args.contains(&format!(
                "--{flag}={}",
                paths.data_dir.join(suffix).display()
            )));
        }
        let db = Db::open(&paths).unwrap();
        for flag in [
            "--storage_root=/tmp/outside",
            "--content_root",
            "--cache_root=/",
            "--config=/tmp/config",
            "--portable",
            "--log_file=/tmp/outside",
        ] {
            assert!(set_config(&db, "xenia", &[flag.into()]).is_err());
        }
        assert!(set_config(&db, "xenia", &["--gpu=vulkan".into()]).is_ok());
    }

    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn firmware_is_reported_and_filled_from_a_folder_without_overwriting() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(t.path().join("data"))).unwrap();
        let def = find("flycast").unwrap();
        assert!(!firmware_status(&paths, &def)[0].present);
        let inbox = t.path().join("pack/dc");
        fs::create_dir_all(&inbox).unwrap();
        fs::write(inbox.join("DC_BIOS.BIN"), vec![0u8; 2_097_152]).unwrap();
        fs::write(inbox.join("wrong-size.bin"), b"x").unwrap();
        let added = import_firmware(&paths, &t.path().join("pack"));
        assert_eq!(added, ["dc_boot.bin (Flycast)"]);
        let st = &firmware_status(&paths, &def)[0];
        assert!(st.present && !st.required);
        assert!(st
            .path
            .as_deref()
            .unwrap()
            .ends_with("xdg-data/flycast/dc_boot.bin"));
        assert!(import_firmware(&paths, &t.path().join("pack")).is_empty());
        // A file of the wrong size under the right name is not accepted.
        let other = t.path().join("bad");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("dc_boot.bin"), b"tiny").unwrap();
        let fresh = Paths::resolve(Some(t.path().join("data2"))).unwrap();
        assert!(import_firmware(&fresh, &other).is_empty());
        let xemu = find("xemu").unwrap();
        assert_eq!(
            firmware_status(&paths, &xemu)
                .iter()
                .filter(|f| f.required)
                .count(),
            3
        );
    }

    #[test]
    fn seed_files_are_written_once_and_cannot_escape_the_config_folder() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("cfg");
        let mut def = find("mesen").unwrap();
        seed_config(&def, &home);
        let file = home.join("Mesen2/settings.json");
        assert!(fs::read_to_string(&file)
            .unwrap()
            .contains("\"Select\":4106"));
        fs::write(&file, "mine").unwrap();
        seed_config(&def, &home);
        assert_eq!(fs::read_to_string(&file).unwrap(), "mine");
        def.seed = vec![SeedFile {
            path: "../escape.json".into(),
            contents: "x".into(),
            root: None,
        }];
        seed_config(&def, &home);
        assert!(!t.path().join("escape.json").exists());
        // Ymir's profile is in the sibling data folder; its update prompt is marked seen.
        let ymir = find("ymir").unwrap();
        let config = t.path().join("ymir/xdg-config");
        seed_config(&ymir, &config);
        assert!(t
            .path()
            .join("ymir/xdg-data/StrikerX3/Ymir/state/updates/.onboarded")
            .is_file());
        assert!(!config.join("StrikerX3").exists());
    }

    #[test]
    fn a_direct_link_uses_its_pinned_checksum_and_version() {
        let mut def = find("duckstation").unwrap();
        def.download = Some(DirectDownload {
            url: "https://example.invalid/dl/Emu-1.2.tar.gz".into(),
            sha256: "A".repeat(64),
            version: "1.2".into(),
            archive_root: Some("Emu-1.2".into()),
            appimage: None,
        });
        let r = latest(&def).unwrap();
        assert_eq!(r.name, "Emu-1.2.tar.gz");
        assert_eq!(r.version, "1.2");
        assert_eq!(r.sha256, "a".repeat(64));
        def.download.as_mut().unwrap().sha256 = "not-a-hash".into();
        assert_eq!(latest(&def).err().unwrap().code, "NETWORK");
    }

    #[test]
    fn catalogue_parses_and_rolling_releases_are_identified_by_checksum() {
        let def = find("duckstation").unwrap();
        let release = json!({
            "tag_name": "latest",
            "assets": [
                {"name": "DuckStation-x64-SSE2.AppImage", "browser_download_url": "https://github.com/stenzek/duckstation/releases/download/latest/sse2", "digest": "sha256:aaaa1111bbbb"},
                {"name": "DuckStation-arm64.AppImage", "browser_download_url": "https://github.com/other/duckstation/releases/download/latest/arm", "digest": "sha256:cccc"},
                {"name": "DuckStation-x64.AppImage", "browser_download_url": "https://github.com/stenzek/duckstation/releases/download/latest/DuckStation-x64.AppImage", "digest": "sha256:C5E6F045F6A2"}
            ]
        });
        let picked = pick(&def, &release).unwrap();
        assert_eq!(
            picked.url,
            "https://github.com/stenzek/duckstation/releases/download/latest/DuckStation-x64.AppImage"
        );
        assert_eq!(picked.sha256, "c5e6f045f6a2");
        assert_eq!(picked.version, "latest-c5e6f045");
    }

    #[test]
    fn github_assets_can_be_picked_by_substring() {
        let def = find("shadps4").unwrap();
        let release = json!({
            "tag_name": "v.0.20.0",
            "assets": [
                {"name": "shadps4-macos-sdl-0.20.0.zip", "browser_download_url": "https://github.com/shadps4-emu/shadPS4/releases/download/v.0.20.0/mac.zip", "digest": "sha256:aaaa"},
                {"name": "shadps4-linux-sdl-0.20.0.zip", "browser_download_url": "https://github.com/shadps4-emu/shadPS4/releases/download/v.0.20.0/linux.zip", "digest": "sha256:bbbbccccdddd"}
            ]
        });
        let picked = pick(&def, &release).unwrap();
        assert_eq!(
            picked.url,
            "https://github.com/shadps4-emu/shadPS4/releases/download/v.0.20.0/linux.zip"
        );
        assert_eq!(picked.sha256, "bbbbccccdddd");
    }

    #[test]
    fn shadps4_open_starts_big_picture_and_preserves_user_arguments() {
        let temp = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(temp.path().join("data"))).unwrap();
        let mut def = find("shadps4").unwrap();
        let dir = program_dir(&paths, &def.id);
        fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("AppRun");
        fs::write(
            &bin,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$MARQUEE_TEST_ARGS\"\n",
        )
        .unwrap();
        marquee_platform::set_mode(&bin, 0o755).unwrap();
        let installed = Installed {
            version: "test".into(),
            bin: "AppRun".into(),
        };
        for (index, (args, expected)) in [
            (vec![], "-b\n"),
            (vec!["--show-fps".into()], "-b\n--show-fps\n"),
            (vec!["--big-picture".into()], "--big-picture\n"),
            (vec!["-b".into()], "-b\n"),
        ]
        .into_iter()
        .enumerate()
        {
            let capture = temp.path().join(format!("args-{index}"));
            def.env = vec![format!("MARQUEE_TEST_ARGS={}", capture.display())];
            open(&paths, &def, &installed, &Config { args }).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            loop {
                if fs::read_to_string(&capture).ok().as_deref() == Some(expected) {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "missing/wrong argv: {:?}",
                    fs::read_to_string(&capture)
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    #[test]
    fn the_general_ps5_runner_pins_its_download_and_takes_other_titles() {
        let def = find("kytyps5").unwrap();
        assert_eq!(def.kind.as_deref(), Some("emulator"));
        assert!(def.titles.is_empty());
        let pin = def.download.as_ref().unwrap();
        assert_eq!(pin.sha256.len(), 64);
        assert!(pin.url.contains(&pin.version));
        assert_eq!(latest(&def).unwrap().sha256, pin.sha256);
    }

    #[test]
    fn azahar_window_chrome_is_switched_off_before_every_launch() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("azahar/xdg-config");
        let ini = home.join("azahar-emu/qt-config.ini");
        fs::create_dir_all(ini.parent().unwrap()).unwrap();
        fs::write(
            &ini,
            "[UI]\nshowStatusBar=true\nshowStatusBar\\default=true\ntheme=dark\n[Audio]\nvolume=1\n",
        )
        .unwrap();
        let def = find("azahar").unwrap();
        seed_config(&def, &home);
        let text = fs::read_to_string(&ini).unwrap();
        for line in [
            "showStatusBar = false",
            "showStatusBar\\default = false",
            "confirmClose = false",
            "displayTitleBars = false",
        ] {
            assert!(text.contains(line), "{line} missing in {text}");
        }
        assert!(text.contains("theme=dark") && text.contains("[Audio]\nvolume=1"));
        let modified = fs::metadata(&ini).unwrap().modified().unwrap();
        seed_config(&def, &home);
        assert_eq!(fs::metadata(&ini).unwrap().modified().unwrap(), modified);
    }

    #[test]
    fn firmware_is_recognised_by_its_dump_hash_under_any_name() {
        let t = tempfile::tempdir().unwrap();
        let dump = t.path().join("SAT_1.00-(U+E).bin");
        fs::write(&dump, [7u8; 16]).unwrap();
        let wrong = t.path().join("other.bin");
        fs::write(&wrong, [8u8; 16]).unwrap();
        let mut fw: FirmwareDef = serde_json::from_value(serde_json::json!({
            "name": "mpr-17933.bin", "size": 16, "dir": "ipl",
            "sha256": [hex_sha256(&[7u8; 16])]
        }))
        .unwrap();
        let files = vec![wrong.clone(), dump.clone()];
        assert_eq!(pick_firmware(&fw, &files), Some(&dump));
        fw.sha256.clear();
        assert_eq!(pick_firmware(&fw, &files), None);
    }

    #[test]
    fn ymir_always_uses_its_isolated_user_profile_and_takes_saturn_ipl_roms() {
        let def = find("ymir").unwrap();
        assert_eq!(def.kind.as_deref(), Some("emulator"));
        assert_eq!(def.systems, ["saturn"]);
        // Without -u Ymir asks on first run and "Portable" writes into the cwd.
        assert_eq!(def.launch, ["-u", "{rom}"]);
        assert_eq!(def.open_args, ["-u"]);
        let pin = def.download.as_ref().unwrap();
        assert!(pin.url.ends_with("ymir-linux-x86_64-AVX2-v0.4.1.tar.xz"));
        assert_eq!(pin.sha256.len(), 64);
        let names: Vec<_> = def.firmware.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["mpr-17933.bin", "sega_101.bin", "sega_100.bin"]);
        assert!(def.firmware.iter().all(|f| f.sha256.len() == 1));
        assert!(def
            .firmware
            .iter()
            .all(|f| f.size == Some(524_288) && f.dir == "StrikerX3/Ymir/roms/ipl"));
    }

    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn shadps4_becomes_a_runner_with_isolated_xdg_and_a_prepared_game_path() {
        let def = find("shadps4").unwrap();
        assert_eq!(def.kind.as_deref(), Some("emulator"));
        assert_eq!(def.launch, ["-g", "{rom}"]);
        assert_eq!(def.fullscreen_args, ["-f", "true"]);
        assert_eq!(def.windowed_args, ["-f", "false"]);
        assert_eq!(def.open_args, ["-b"]);
        let temp = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(temp.path().join("data"))).unwrap();
        let db = Db::open_in_memory().unwrap();
        let bin = program_dir(&paths, "shadps4").join(&def.binary);
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&bin, "x").unwrap();
        db.set_setting(
            &setting_key("shadps4"),
            &serde_json::to_string(&Installed {
                version: "v".into(),
                bin: def.binary.clone(),
            })
            .unwrap(),
        )
        .unwrap();
        sync_runners(&db, &paths).unwrap();
        let runner = crate::runners::snapshot(&db)
            .unwrap()
            .into_iter()
            .find(|row| row.id == runner_id("shadps4"))
            .unwrap();
        assert!(runner
            .command
            .iter()
            .any(|arg| arg.starts_with("XDG_CONFIG_HOME=") && arg.contains("shadps4/xdg-config")));
        assert!(runner
            .command
            .iter()
            .any(|arg| arg.starts_with("XDG_DATA_HOME=") && arg.contains("shadps4/xdg-data")));
        assert!(runner
            .command
            .iter()
            .any(|arg| arg.starts_with("XDG_CACHE_HOME=") && arg.contains("shadps4/xdg-cache")));
        let game = Path::new("/games/CUSA08809/eboot.bin");
        let argv = crate::runners::launch_argv(&runner, game, &[], false).unwrap();
        let tail = &argv[argv.len() - 4..];
        assert_eq!(tail, ["-f", "false", "-g", "/games/CUSA08809/eboot.bin"]);
        let full = crate::runners::launch_argv(&runner, game, &[], true).unwrap();
        assert_eq!(
            &full[full.len() - 4..],
            ["-f", "true", "-g", "/games/CUSA08809/eboot.bin"]
        );
    }

    #[test]
    fn a_download_without_a_published_checksum_is_refused() {
        let def = find("duckstation").unwrap();
        let release = json!({
            "tag_name": "latest",
            "assets": [{"name": "DuckStation-x64.AppImage", "browser_download_url": "u"}]
        });
        assert_eq!(pick(&def, &release).err().unwrap().code, "NETWORK");
    }

    #[test]
    fn status_follows_what_is_on_disk_and_the_latest_known_version() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(t.path().join("data"))).unwrap();
        let def = find("duckstation").unwrap();
        let record = Installed {
            version: "latest-aaaa".into(),
            bin: "AppRun".into(),
        };
        // Recorded but the files are gone (deleted by hand): not installed.
        assert_eq!(
            info(&paths, &def, Some(&record), None, &Config::default()).status,
            "not_installed"
        );
        fs::create_dir_all(program_dir(&paths, "duckstation")).unwrap();
        fs::write(program_dir(&paths, "duckstation").join("AppRun"), "x").unwrap();
        assert_eq!(
            info(&paths, &def, Some(&record), None, &Config::default()).status,
            "ready"
        );
        assert_eq!(
            info(
                &paths,
                &def,
                Some(&record),
                Some("latest-bbbb"),
                &Config::default()
            )
            .status,
            "update"
        );
        assert_eq!(
            info(&paths, &def, None, None, &Config::default()).status,
            "not_installed"
        );
    }

    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn runner_runs_under_the_isolated_home_and_missing_bios_is_reported() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(t.path().join("data"))).unwrap();
        let db = Db::open_in_memory().unwrap();
        let def = find("duckstation").unwrap();
        fs::create_dir_all(program_dir(&paths, "duckstation")).unwrap();
        fs::write(program_dir(&paths, "duckstation").join("AppRun"), "x").unwrap();
        db.set_setting(
            &setting_key("duckstation"),
            &serde_json::to_string(&Installed {
                version: "v".into(),
                bin: "AppRun".into(),
            })
            .unwrap(),
        )
        .unwrap();
        sync_runners(&db, &paths).unwrap();
        let row = db
            .list_runners()
            .unwrap()
            .into_iter()
            .find(|r| r.id == runner_id("duckstation"))
            .unwrap();
        let command: Vec<String> = serde_json::from_str(&row.command_json).unwrap();
        assert!(command[1].starts_with("XDG_CONFIG_HOME="));
        assert!(command[1].contains("duckstation/xdg-config"));
        assert!(command[2].starts_with("XDG_DATA_HOME="));
        assert!(command[3].starts_with("XDG_CACHE_HOME="));
        assert_eq!(row.bios_state, "missing");
        let bios = bios_dir(&paths, &def).unwrap();
        assert_eq!(bios, paths.duckstation_bios_dir());
        fs::create_dir_all(&bios).unwrap();
        fs::write(bios.join("scph5501.bin"), "x").unwrap();
        sync_runners(&db, &paths).unwrap();
        let row = db
            .list_runners()
            .unwrap()
            .into_iter()
            .find(|r| r.id == runner_id("duckstation"))
            .unwrap();
        assert_eq!(row.bios_state, "unverified");
    }

    #[test]
    fn every_catalogue_entry_parses_and_only_integrated_ones_become_runners() {
        let all = catalogue().unwrap();
        assert!(all.len() >= 7);
        let ids: std::collections::HashSet<_> = all.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids.len(), all.len(), "ids are unique");
        let t = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(t.path().join("data"))).unwrap();
        let db = Db::open_in_memory().unwrap();
        for def in &all {
            let bin = program_dir(&paths, &def.id).join(&def.binary);
            fs::create_dir_all(bin.parent().unwrap()).unwrap();
            fs::write(&bin, "x").unwrap();
            db.set_setting(
                &setting_key(&def.id),
                &serde_json::to_string(&Installed {
                    version: "v".into(),
                    bin: def.binary.clone(),
                })
                .unwrap(),
            )
            .unwrap();
        }
        sync_runners(&db, &paths).unwrap();
        let rows = db.list_runners().unwrap();
        let mut kinds: Vec<_> = rows.iter().map(|r| r.kind.as_str()).collect();
        kinds.sort();
        assert_eq!(
            kinds,
            [
                "duckstation",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "emulator",
                "pcsx2"
            ],
            "only emulators with a library integration become runners"
        );
        for def in all.iter().filter(|d| d.kind.is_none()) {
            assert!(rows.iter().all(|r| r.id != runner_id(&def.id)));
        }
    }

    #[test]
    fn arguments_are_cleaned_saved_and_added_to_the_runner_command() {
        assert_eq!(
            clean_args(&["  -foo ".into(), "".into(), "bar".into()]).unwrap(),
            vec!["-foo", "bar"]
        );
        assert!(clean_args(&["a\nb".into()]).is_err());
        assert!(clean_args(&vec!["x".to_string(); 17]).is_err());
        let t = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(t.path().join("data"))).unwrap();
        let db = Db::open_in_memory().unwrap();
        set_config(&db, "duckstation", &["-nofullscreen-test".into()]).unwrap();
        assert_eq!(
            config(&db, "duckstation").unwrap().args,
            vec!["-nofullscreen-test"]
        );
        let cmd = launch_command(
            &paths,
            "duckstation",
            "env",
            &[],
            Path::new("/p/AppRun"),
            &["--x".into()],
        );
        assert_eq!(cmd.last().unwrap(), "--x");
        assert_eq!(cmd[cmd.len() - 2], "/p/AppRun");
    }

    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn source_game_folder_is_explicit_and_invalid_changes_keep_saved_settings() {
        let t = tempfile::tempdir().unwrap();
        let folder = t.path().join("Game collection");
        fs::create_dir(&folder).unwrap();
        let db = Db::open_in_memory().unwrap();
        let arg = format!("--marquee-games={}", folder.display());
        let saved = set_config(&db, "mgba", std::slice::from_ref(&arg)).unwrap();
        assert!(set_config(&db, "mgba", &["--marquee-games=/".into()]).is_err());
        assert!(set_config(&db, "mgba", &[arg.clone(), arg]).is_err());
        assert_eq!(config(&db, "mgba").unwrap(), saved);
    }

    #[test]
    fn the_emulators_own_icon_is_copied_to_the_art_cache() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(t.path().join("data"))).unwrap();
        let def = find("flycast").unwrap();
        let dir = program_dir(&paths, "flycast");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("other.png"), "x").unwrap();
        fs::write(dir.join("flycast.png"), "icon").unwrap();
        let icon = ensure_icon(&paths, &def).unwrap();
        assert!(icon.ends_with("art/emulator-flycast.png"));
        assert_eq!(fs::read_to_string(icon).unwrap(), "icon");
    }

    #[test]
    fn uninstall_keeps_user_data_unless_asked() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(t.path().join("data"))).unwrap();
        let def = find("duckstation").unwrap();
        fs::create_dir_all(program_dir(&paths, "duckstation")).unwrap();
        let save = config_home(&paths, "duckstation").join("duckstation/memcards");
        fs::create_dir_all(&save).unwrap();
        uninstall(&paths, &def, false).unwrap();
        assert!(!program_dir(&paths, "duckstation").exists());
        assert!(save.exists());
        uninstall(&paths, &def, true).unwrap();
        assert!(!save.exists());
    }
}
