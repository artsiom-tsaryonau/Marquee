//! Read-only PS3 discovery. Never extracts, installs, decrypts or registers games.
use crate::error::{AppError, Result};
use crate::sessions::EventSink;
use marquee_media::archive::{ext_of, kind_of, list_entries};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_SFO: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
const MAX_ITEMS: usize = 200;
const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Metadata {
    pub title: String,
    pub title_id: String,
    pub category: String,
    pub app_version: Option<String>,
    pub system_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub path: PathBuf,
    pub kind: String,
    pub bytes: Option<u64>,
    pub metadata: Option<Metadata>,
    pub boot_file_present: bool,
    pub artwork_present: bool,
    pub status: String,
    pub next_action: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Inspection {
    pub source: PathBuf,
    pub source_kind: String,
    pub source_bytes: Option<u64>,
    pub archive_unpacked_bytes: Option<u64>,
    pub inspected_entries: usize,
    pub truncated: bool,
    pub items: Vec<Candidate>,
    pub diagnostics: Vec<String>,
    /// Discovery cannot confer readiness, even for a complete-looking folder.
    pub playable: bool,
}

impl Inspection {
    fn note(&mut self, message: String) {
        if self.diagnostics.len() < 100 {
            self.diagnostics.push(message);
        } else {
            self.truncated = true;
        }
    }
}

fn invalid(message: &str) -> AppError {
    AppError::new("PS3_METADATA", message)
}
fn u32_at(b: &[u8], offset: usize) -> Result<usize> {
    let bytes = b
        .get(offset..offset + 4)
        .ok_or_else(|| invalid("Truncated PARAM.SFO"))?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
}

/// Original bounded PSF reader, based on format fields checked against RPCS3's
/// Loader/PSF.cpp. Only text identity fields are retained; no upstream code copied.
pub fn parse_sfo(b: &[u8]) -> Result<Metadata> {
    if b.len() > MAX_SFO || b.get(..4) != Some(b"\0PSF") || u32_at(b, 4)? != 0x101 {
        return Err(invalid("Invalid or oversized PARAM.SFO"));
    }
    let keys = u32_at(b, 8)?;
    let data = u32_at(b, 12)?;
    let count = u32_at(b, 16)?;
    if count > 512 || keys < 20 + count * 16 || keys > data || data > b.len() {
        return Err(invalid("Invalid PARAM.SFO table bounds"));
    }
    let mut fields = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for i in 0..count {
        let entry = 20 + i * 16;
        let key_offset = u16::from_le_bytes(b[entry..entry + 2].try_into().unwrap()) as usize;
        let format = u16::from_le_bytes(b[entry + 2..entry + 4].try_into().unwrap());
        let len = u32_at(b, entry + 4)?;
        let max = u32_at(b, entry + 8)?;
        let offset = u32_at(b, entry + 12)?;
        let key_bytes = b
            .get(keys + key_offset..data)
            .ok_or_else(|| invalid("Invalid PARAM.SFO key offset"))?;
        let end = key_bytes
            .iter()
            .position(|v| *v == 0)
            .ok_or_else(|| invalid("Unterminated PARAM.SFO key"))?;
        if end == 0
            || end > 128
            || !key_bytes[..end]
                .iter()
                .all(|v| v.is_ascii_alphanumeric() || *v == b'_')
        {
            return Err(invalid("Invalid PARAM.SFO key"));
        }
        let key = std::str::from_utf8(&key_bytes[..end])
            .map_err(|_| invalid("Invalid PARAM.SFO key encoding"))?;
        if !seen.insert(key)
            || len > max
            || max > MAX_SFO
            || offset > b.len() - data
            || max > b.len() - data - offset
        {
            return Err(invalid("Invalid or duplicate PARAM.SFO value"));
        }
        let value = &b[data + offset..data + offset + len];
        match format {
            0x0204 => {
                if value.last() != Some(&0) {
                    return Err(invalid("Unterminated PARAM.SFO string"));
                }
                if matches!(
                    key,
                    "TITLE" | "TITLE_ID" | "CATEGORY" | "APP_VER" | "PS3_SYSTEM_VER"
                ) {
                    let text = std::str::from_utf8(&value[..value.len() - 1])
                        .map_err(|_| invalid("Invalid PARAM.SFO text encoding"))?;
                    let text = if key == "TITLE" {
                        one_line(text)
                    } else {
                        text.to_string()
                    };
                    if text.len() > 1024 || text.chars().any(char::is_control) {
                        return Err(invalid("Invalid PARAM.SFO identity text"));
                    }
                    fields.insert(key, text);
                }
            }
            0x0404 if len == 4 => {}
            0x0004 => {}
            _ => return Err(invalid("Unsupported PARAM.SFO value format")),
        }
    }
    let required = |key| {
        fields
            .get(key)
            .cloned()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("PARAM.SFO lacks title, title ID or category"))
    };
    let title_id = required("TITLE_ID")?;
    if title_id.len() != 9
        || !title_id.as_bytes()[..4]
            .iter()
            .all(|v| v.is_ascii_uppercase())
        || !title_id.as_bytes()[4..].iter().all(|v| v.is_ascii_digit())
    {
        return Err(invalid("Invalid title ID in PARAM.SFO"));
    }
    let category = required("CATEGORY")?;
    if category.len() != 2 || !category.bytes().all(|v| v.is_ascii_alphanumeric()) {
        return Err(invalid("Invalid PARAM.SFO category"));
    }
    Ok(Metadata {
        title: required("TITLE")?,
        title_id,
        category,
        app_version: fields.get("APP_VER").filter(|v| !v.is_empty()).cloned(),
        system_version: fields
            .get("PS3_SYSTEM_VER")
            .filter(|v| !v.is_empty())
            .cloned(),
    })
}

/// Long titles are stored wrapped over two lines.
fn one_line(title: &str) -> String {
    title
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn plain_file(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    let mut current = root.to_path_buf();
    for part in relative.components() {
        current.push(part);
        let Ok(meta) = fs::symlink_metadata(&current) else {
            return false;
        };
        if meta.file_type().is_symlink() {
            return false;
        }
    }
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

fn folder(root: &Path, sfo: &Path) -> Result<Candidate> {
    if !plain_file(root, sfo) {
        return Err(invalid("PARAM.SFO is missing or uses a symbolic link"));
    }
    let mut file = File::open(sfo)?;
    if file.metadata()?.len() > MAX_SFO as u64 {
        return Err(invalid("PARAM.SFO exceeds the 1 MiB limit"));
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(MAX_SFO as u64 + 1)
        .read_to_end(&mut bytes)?;
    let metadata = parse_sfo(&bytes)?;
    let content = sfo.parent().unwrap();
    let disc = metadata.category == "DG";
    let kind = match metadata.category.as_str() {
        "DG" => "disc_folder",
        "HG" => "digital_folder",
        "GD" => "game_data",
        _ => "other_content",
    };
    let boot_file_present = plain_file(root, &content.join("USRDIR/EBOOT.BIN"));
    let has_sfb = !disc
        || content.file_name().is_some_and(|n| n == "PS3_GAME")
            && plain_file(root, &content.parent().unwrap().join("PS3_DISC.SFB"));
    let status = if !matches!(kind, "disc_folder" | "digital_folder") {
        "Not identified as a base game"
    } else if metadata.system_version.is_none() {
        "PS3 platform evidence incomplete"
    } else if !boot_file_present || !has_sfb {
        "Game layout incomplete"
    } else {
        "Needs RPCS3 setup and launch validation"
    };
    Ok(Candidate {
        path: content.to_path_buf(),
        kind: kind.into(),
        bytes: None,
        metadata: Some(metadata),
        boot_file_present,
        artwork_present: plain_file(root, &content.join("ICON0.PNG")),
        status: status.into(),
        next_action: if matches!(kind, "disc_folder" | "digital_folder") {
            "Review firmware, boot target and save paths before adding to Games"
        } else {
            "Keep separate from the base game; review content role before installation"
        }
        .into(),
    })
}

fn file_candidate(path: &Path, bytes: u64) -> Option<Candidate> {
    let (kind, status, next) = match ext_of(path).as_str() {
        "zip" | "7z" | "rar" => (
            "archive",
            "Archive contents not inspected in this folder scan",
            "Select this archive with Inspect a file to read its headers",
        ),
        "iso" => (
            "disc_image",
            "Disc identity and encryption are unverified",
            "Inspect the disc filesystem and identify the title before preparation",
        ),
        "pkg" => (
            "package",
            "Package platform and content role are unverified",
            "Validate package metadata; distinguish base game, update and extra content",
        ),
        "pup" => (
            "firmware",
            "Firmware candidate; contents unverified",
            "Validate the firmware source and install through the managed RPCS3 workflow",
        ),
        _ => return None,
    };
    Some(Candidate {
        path: path.to_path_buf(),
        kind: kind.into(),
        bytes: Some(bytes),
        metadata: None,
        boot_file_present: false,
        artwork_present: false,
        status: status.into(),
        next_action: next.into(),
    })
}

pub fn inspect(path: &Path) -> Result<Inspection> {
    if !path.is_absolute() {
        return Err(AppError::new(
            "PATH",
            "Choose an absolute path on the Marquee computer",
        ));
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_dir() && !meta.is_file() {
        return Err(AppError::new(
            "PATH",
            "Choose a regular file or folder, not a symbolic link or device",
        ));
    }
    let mut report = Inspection {
        source: path.to_path_buf(),
        source_kind: if meta.is_dir() { "folder" } else { "file" }.into(),
        source_bytes: meta.is_file().then_some(meta.len()),
        archive_unpacked_bytes: None,
        inspected_entries: 0,
        truncated: false,
        items: vec![],
        diagnostics: vec![],
        playable: false,
    };
    if meta.is_file() && matches!(ext_of(path).as_str(), "zip" | "7z" | "rar") {
        report.source_kind = "archive".into();
        let entries = list_entries(path, kind_of(path)?)?;
        report.inspected_entries = entries.len();
        report.archive_unpacked_bytes = Some(entries.iter().map(|e| e.size).sum());
        for entry in &entries {
            if report.items.len() == MAX_ITEMS {
                report.truncated = true;
                break;
            }
            if let Some(item) = file_candidate(&entry.rel, entry.size) {
                report.items.push(item);
            }
        }
        for entry in entries.iter().filter(|e| {
            e.rel
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("PARAM.SFO"))
        }) {
            if report.items.len() == MAX_ITEMS {
                report.truncated = true;
                break;
            }
            report.items.push(Candidate {
                path: entry.rel.clone(),
                kind: "archived_metadata".into(),
                bytes: Some(entry.size),
                metadata: None,
                boot_file_present: false,
                artwork_present: false,
                status: "Archived metadata has not been validated".into(),
                next_action:
                    "Review archive preparation before reading title identity or registering a game"
                        .into(),
            });
        }
        report.note("Archive headers only. Inner filenames are hints; no payload was extracted, hashed or decrypted".into());
    } else if meta.is_file() {
        if path.file_name().is_some_and(|n| n == "PARAM.SFO") {
            report.items.push(folder(path.parent().unwrap(), path)?);
        } else if let Some(item) = file_candidate(path, meta.len()) {
            report.items.push(item);
        } else {
            return Err(AppError::new(
                "PS3_FORMAT",
                "Choose a PS3 game folder, PARAM.SFO, archive, ISO, PKG or firmware file",
            ));
        }
        report.inspected_entries = 1;
    } else {
        let mut stack = vec![(path.to_path_buf(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            if report.inspected_entries >= MAX_ENTRIES || report.items.len() >= MAX_ITEMS {
                report.truncated = true;
                break;
            }
            let mut recognized = false;
            for sfo in [dir.join("PS3_GAME/PARAM.SFO"), dir.join("PARAM.SFO")] {
                if plain_file(path, &sfo) {
                    report.inspected_entries += 1;
                    match folder(path, &sfo) {
                        Ok(item) => report.items.push(item),
                        Err(e) => report.note(format!("{}: {}", sfo.display(), e.message)),
                    }
                    recognized = true;
                    break;
                }
            }
            if recognized {
                continue;
            }
            let entries = fs::read_dir(&dir)?;
            let mut children = vec![];
            for entry in entries {
                report.inspected_entries += 1;
                if report.inspected_entries > MAX_ENTRIES {
                    report.truncated = true;
                    break;
                }
                let entry = entry?;
                let ty = entry.file_type()?;
                if ty.is_symlink() {
                    report.note(format!("Skipped symbolic link: {}", entry.path().display()));
                    continue;
                }
                if ty.is_dir() {
                    if depth < MAX_DEPTH {
                        children.push((entry.path(), depth + 1));
                    } else {
                        report.truncated = true;
                    }
                } else if ty.is_file() {
                    if let Some(item) = file_candidate(&entry.path(), entry.metadata()?.len()) {
                        report.items.push(item);
                        if report.items.len() >= MAX_ITEMS {
                            report.truncated = true;
                            break;
                        }
                    }
                }
            }
            children.sort();
            stack.extend(children.into_iter().rev());
        }
    }
    if report.items.is_empty() {
        report.note("No supported content candidate found. Nothing was added to Games".into());
    }
    if report.truncated {
        report.note("Inspection limit reached; select a smaller folder or inspect remaining inputs separately".into());
    }
    Ok(report)
}

/// RPCS3 decrypts a disc image while reading it when `<image>.dkey` or
/// `<image>.key` is beside it. Only the file's shape is checked here (32 hex
/// digits, or 16 raw bytes); RPCS3 refuses a key that belongs to another disc.
fn has_disc_key(image: &Path) -> bool {
    ["dkey", "key"].iter().any(|extension| {
        let key = image.with_extension(extension);
        if !fs::metadata(&key).is_ok_and(|m| m.is_file() && m.len() <= 64) {
            return false;
        }
        fs::read(&key).is_ok_and(|bytes| {
            let text = bytes.trim_ascii();
            bytes.len() == 16 || (text.len() == 32 && text.iter().all(u8::is_ascii_hexdigit))
        })
    })
}

/// Resolve a disc title through bounded ISO directory reads; no key access.
pub fn inspect_disc_metadata(path: &Path) -> Result<Metadata> {
    let (mut reader, size) = crate::game_media::disc_member(path, "/PS3_GAME/PARAM.SFO")?;
    if size > MAX_SFO as u64 {
        return Err(invalid("Disc metadata exceeds its limit"));
    }
    let mut bytes = vec![];
    reader.read_to_end(&mut bytes)?;
    let metadata = parse_sfo(&bytes)?;
    if metadata.category != "DG" {
        return Err(invalid("Only a base disc title can be registered"));
    }
    let (mut boot, _) = crate::game_media::disc_member(path, "/PS3_GAME/USRDIR/EBOOT.BIN")?;
    let mut magic = [0; 4];
    boot.read_exact(&mut magic)?;
    if magic != *b"SCE\0" && !has_disc_key(path) {
        return Err(invalid(
            "This disc image is encrypted. Put its key file beside it, named like the image with .dkey or .key",
        ));
    }
    let (mut sfb, _) = crate::game_media::disc_member(path, "/PS3_DISC.SFB")?;
    sfb.read_exact(&mut magic)?;
    if magic != *b".SFB" {
        return Err(invalid("Disc manifest header is not valid"));
    }
    Ok(metadata)
}
fn firmware_number(raw: &str) -> Result<u32> {
    let (major, minor) = raw
        .trim()
        .split_once('.')
        .ok_or_else(|| invalid("Invalid firmware version"))?;
    if minor.is_empty() || minor.len() > 4 || !minor.bytes().all(|c| c.is_ascii_digit()) {
        return Err(invalid("Invalid firmware version"));
    }
    let minor = minor.trim_end_matches('0');
    let minor = format!("{minor:0<3}");
    if major.is_empty()
        || !major.bytes().all(|c| c.is_ascii_digit())
        || minor.len() > 3
        || !minor.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(invalid("Invalid firmware version"));
    }
    let major: u32 = major
        .parse()
        .map_err(|_| invalid("Invalid firmware version"))?;
    major
        .checked_mul(1000)
        .and_then(|v| v.checked_add(minor.parse::<u32>().ok()?))
        .ok_or_else(|| invalid("Invalid firmware version"))
}
impl crate::Core {
    /// Revalidate the current disc and installed firmware before creating a session.
    pub(crate) fn prepare_ps3_launch(&self, edition_id: &str) -> Result<()> {
        let media = self.with_db(|db| {
            let edition = db.edition_by_id(edition_id)?;
            if edition.is_none_or(|e| e.system != "ps3") {
                return Ok(None);
            }
            crate::library::find_media_for_edition(db, edition_id)
        })?;
        let Some(media) = media else {
            return Ok(());
        };
        self.require_ps3_setup_idle("rpcs3")?;
        let version = marquee_manager::ps3_firmware::installed_version(&self.paths.data_dir)?
            .ok_or_else(|| {
                crate::AppError::new(
                    "PS3_FIRMWARE_MISSING",
                    "Install PS3 firmware through Tools → RPCS3 → Firmware setup before playing",
                )
            })?;
        // A disc image, or a game installed in RPCS3 (its identity is beside it).
        let metadata = if media.kind == crate::model::MediaKind::Ps3Iso {
            inspect_disc_metadata(&media.path)?
        } else {
            crate::library::ps3_folder_param(&media.path)
                .ok_or_else(|| invalid("Installed game files changed; rescan before playing"))?
        };
        if media.serial.as_deref() != Some(metadata.title_id.as_str()) {
            return Err(invalid(
                "Disc identity changed; rescan this game before playing",
            ));
        }
        if let Some(required) = metadata.system_version.as_deref() {
            if firmware_number(&version)? < firmware_number(required)? {
                return Err(crate::AppError::new(
                    "PS3_FIRMWARE_OLD",
                    format!("Game requires firmware {required}; installed version is {version}"),
                ));
            }
        }
        for dir in ["xdg-config", "xdg-data", "xdg-cache"] {
            fs::create_dir_all(self.paths.data_dir.join("rpcs3").join(dir))?;
        }
        Ok(())
    }
    pub fn import_ps3_disc(&self, path: &Path) -> Result<String> {
        let metadata = inspect_disc_metadata(path)?;
        let path = marquee_platform::canonicalize(path)?;
        let id = self.with_db(|db| {
            let mut report = crate::model::ScanReport::default();
            let descriptor = crate::catalog::by_id("ps3")?;
            crate::library::ingest_ps3_disc(db, &path, &descriptor, &mut report)?;
            let media = db
                .media_by_path(&path)?
                .ok_or_else(|| invalid("Disc registration failed"))?;
            db.set_display_title(&media.edition_id, Some(&metadata.title))?;
            Ok(media.edition_id)
        })?;
        self.events.emit(crate::CoreEvent::LibraryChanged);
        Ok(id)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn a_title_wrapped_over_two_lines_reads_as_one() {
        assert_eq!(
            super::one_line("Among Thieves\r\n 1.10"),
            "Among Thieves 1.10"
        );
        assert_eq!(super::one_line("Journey"), "Journey");
    }

    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::Write;

    pub(crate) fn sfo(fields: &[(&str, &str)]) -> Vec<u8> {
        let mut keys = vec![];
        let mut data = vec![];
        let mut table = vec![];
        for (key, value) in fields {
            table.extend_from_slice(&(keys.len() as u16).to_le_bytes());
            table.extend_from_slice(&0x0204_u16.to_le_bytes());
            let len = value.len() as u32 + 1;
            table.extend_from_slice(&len.to_le_bytes());
            table.extend_from_slice(&len.to_le_bytes());
            table.extend_from_slice(&(data.len() as u32).to_le_bytes());
            keys.extend_from_slice(key.as_bytes());
            keys.push(0);
            data.extend_from_slice(value.as_bytes());
            data.push(0);
        }
        let mut out = b"\0PSF".to_vec();
        out.extend_from_slice(&0x101_u32.to_le_bytes());
        out.extend_from_slice(&(20_u32 + table.len() as u32).to_le_bytes());
        out.extend_from_slice(&(20_u32 + table.len() as u32 + keys.len() as u32).to_le_bytes());
        out.extend_from_slice(&(fields.len() as u32).to_le_bytes());
        out.extend(table);
        out.extend(keys);
        out.extend(data);
        out
    }
    #[test]
    fn the_library_lists_only_installed_ps3_games_by_their_eboot() {
        let dir = tempfile::tempdir().unwrap();
        let games = dir.path().join("game");
        let folders = [("NPEB00001", "HG"), ("BCUS98111", "GD"), ("PS3_GAME", "DG")];
        for (id, category) in folders {
            fs::create_dir_all(games.join(id).join("USRDIR")).unwrap();
            fs::write(games.join(id).join("PARAM.SFO"), metadata(category)).unwrap();
            fs::write(games.join(id).join("USRDIR/EBOOT.BIN"), b"x").unwrap();
            fs::write(games.join(id).join("USRDIR/data.bin"), b"x").unwrap();
        }
        let db = crate::db::Db::open_in_memory().unwrap();
        db.upsert_root("root", &games, "folder", "ps3", None)
            .unwrap();
        let report = crate::library::scan_root(&db, None).unwrap();
        assert_eq!(report.added, 1);
        let snap = crate::library::snapshot(&db).unwrap();
        assert_eq!(snap.editions[0].title, "Example PS3 title");
        assert!(snap.media[0].path.ends_with("NPEB00001/USRDIR/EBOOT.BIN"));
    }

    #[test]
    fn a_dumped_disc_folder_is_one_game_when_its_disc_file_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let disc = dir.path().join("Example [BCUS98111]");
        tree(&disc, "DG");
        let db = crate::db::Db::open_in_memory().unwrap();
        db.upsert_root("root", dir.path(), "folder", "ps3", None)
            .unwrap();
        assert_eq!(crate::library::scan_root(&db, None).unwrap().added, 1);
        let snap = crate::library::snapshot(&db).unwrap();
        assert!(snap.media[0].path.ends_with("PS3_GAME/USRDIR/EBOOT.BIN"));
        let eboot = disc.join("PS3_GAME/USRDIR/EBOOT.BIN");
        assert!(crate::library::ps3_folder_param(&eboot).is_some());
        fs::remove_file(disc.join("PS3_DISC.SFB")).unwrap();
        assert!(crate::library::ps3_folder_param(&eboot).is_none());
    }

    fn metadata(category: &str) -> Vec<u8> {
        sfo(&[
            ("TITLE", "Example PS3 title"),
            ("TITLE_ID", "BCUS98111"),
            ("CATEGORY", category),
            ("APP_VER", "02.00"),
            ("PS3_SYSTEM_VER", "03.5500"),
        ])
    }
    fn tree(root: &Path, category: &str) {
        let content = if category == "DG" {
            root.join("PS3_GAME")
        } else {
            root.to_path_buf()
        };
        fs::create_dir_all(content.join("USRDIR")).unwrap();
        fs::write(content.join("PARAM.SFO"), metadata(category)).unwrap();
        fs::write(content.join("USRDIR/EBOOT.BIN"), "fixture; not executable").unwrap();
        fs::write(content.join("ICON0.PNG"), "fixture; not decoded").unwrap();
        if category == "DG" {
            fs::write(root.join("PS3_DISC.SFB"), "fixture; not parsed").unwrap();
        }
    }

    fn disc_iso(path: &Path, category: &str) {
        fn dual(n: u32) -> Vec<u8> {
            [n.to_le_bytes(), n.to_be_bytes()].concat()
        }
        fn record(name: &[u8], sector: u32, size: u32, flags: u8) -> Vec<u8> {
            let len = 33 + name.len() + usize::from(name.len().is_multiple_of(2));
            let mut b = vec![0; len];
            b[0] = len as u8;
            b[2..10].copy_from_slice(&dual(sector));
            b[10..18].copy_from_slice(&dual(size));
            b[25] = flags;
            b[32] = name.len() as u8;
            b[33..33 + name.len()].copy_from_slice(name);
            b
        }
        let sfo = metadata(category);
        let mut bytes = vec![0; 64 * 2048];
        let p = &mut bytes[16 * 2048..17 * 2048];
        p[..7].copy_from_slice(b"\x01CD001\x01");
        p[80..88].copy_from_slice(&dual(64));
        p[128..132].copy_from_slice(&[0, 8, 8, 0]);
        p[156..190].copy_from_slice(&record(&[0], 20, 2048, 2));
        for (sector, entries) in [
            (
                20,
                vec![
                    record(&[0], 20, 2048, 2),
                    record(&[1], 20, 2048, 2),
                    record(b"PS3_GAME", 21, 2048, 2),
                    record(b"PS3_DISC.SFB;1", 33, 4, 0),
                ],
            ),
            (
                21,
                vec![
                    record(&[0], 21, 2048, 2),
                    record(&[1], 20, 2048, 2),
                    record(b"PARAM.SFO;1", 30, sfo.len() as u32, 0),
                    record(b"USRDIR", 22, 2048, 2),
                ],
            ),
            (
                22,
                vec![
                    record(&[0], 22, 2048, 2),
                    record(&[1], 21, 2048, 2),
                    record(b"EBOOT.BIN;1", 32, 4, 0),
                ],
            ),
        ] {
            let data = entries.concat();
            bytes[sector * 2048..sector * 2048 + data.len()].copy_from_slice(&data);
        }
        bytes[30 * 2048..30 * 2048 + sfo.len()].copy_from_slice(&sfo);
        bytes[32 * 2048..32 * 2048 + 4].copy_from_slice(b"SCE\0");
        bytes[33 * 2048..33 * 2048 + 4].copy_from_slice(b".SFB");
        fs::write(path, bytes).unwrap();
    }
    #[test]
    fn an_encrypted_disc_needs_a_well_formed_key_file_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("Game [BCUS98111].iso");
        disc_iso(&image, "DG");
        let mut bytes = fs::read(&image).unwrap();
        bytes[32 * 2048..32 * 2048 + 4].copy_from_slice(&[0x47, 0xaf, 0xd1, 0x23]);
        fs::write(&image, bytes).unwrap();
        let refused = inspect_disc_metadata(&image).unwrap_err();
        assert!(refused.message.contains("encrypted"), "{}", refused.message);
        let key = image.with_extension("dkey");
        for bad in ["", "not a key", "0123456789abcdef"] {
            fs::write(&key, bad).unwrap();
            if bad.len() != 16 {
                assert!(inspect_disc_metadata(&image).is_err(), "{bad:?}");
            }
        }
        fs::write(&key, "0123456789ABCDEF0123456789abcdef\n").unwrap();
        assert_eq!(inspect_disc_metadata(&image).unwrap().title_id, "BCUS98111");
    }

    #[test]
    fn firmware_comparison_and_rpc3_launch_recipe() {
        assert!(firmware_number("4.93").unwrap() > firmware_number("04.2100").unwrap());
        for invalid in ["4.", "bad", "4.abc", "4.9999"] {
            assert!(firmware_number(invalid).is_err());
        }
        let def = crate::emulators::find("rpcs3").unwrap();
        assert_eq!(def.kind.as_deref(), Some("emulator"));
        let runner = crate::model::Runner {
            titles: Vec::new(),
            keyboard: None,
            id: crate::emulators::runner_id("rpcs3"),
            kind: crate::model::RunnerKind::Emulator,
            display_name: "RPCS3".into(),
            command: vec!["/RPCS3/AppRun".into()],
            bios_state: crate::model::BiosState::Unverified,
            bios_hint: None,
            source: "marquee".into(),
            available: true,
            systems: vec!["ps3".into()],
        };
        assert!(crate::runners::compatible(&runner, "ps3"));
        assert!(!crate::runners::compatible(&runner, "ps2"));
        assert_eq!(
            crate::runners::launch_argv(
                &runner,
                Path::new("/games/God of War III.iso"),
                &[],
                false
            )
            .unwrap(),
            ["/RPCS3/AppRun", "--no-gui", "/games/God of War III.iso"]
        );
        assert!(
            crate::runners::launch_argv(&runner, Path::new("/game.iso"), &[], true)
                .unwrap()
                .contains(&"--fullscreen".into())
        );
    }
    #[test]
    fn ps3_disc_registration_is_idempotent_and_requires_installed_firmware() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("disc.iso");
        disc_iso(&p, "DG");
        let core = crate::Core::open_isolated(Some(t.path().join("data")), true).unwrap();
        let id = core.import_ps3_disc(&p).unwrap();
        assert_eq!(core.import_ps3_disc(&p).unwrap(), id);
        let snap = core.snapshot().unwrap();
        assert_eq!(snap.editions.len(), 1);
        assert!(snap
            .runners
            .iter()
            .all(|r| !r.systems.contains(&"ps3".to_string())));
        assert_eq!(snap.editions[0].system, "ps3");
        assert_eq!(snap.editions[0].title, "Example PS3 title");
        assert!(!snap.editions[0].missing);
        assert_eq!(snap.editions[0].serial.as_deref(), Some("BCUS98111"));
        assert_eq!(snap.media[0].kind, crate::model::MediaKind::Ps3Iso);
        assert_eq!(
            core.launch(&id, &[], core.hub()).unwrap_err().code,
            "PS3_FIRMWARE_MISSING"
        );
        let collection = core.media_create("Extras", None).unwrap();
        core.media_link(&collection, &id, true).unwrap();
        assert_eq!(core.media_collections(Some(&id)).unwrap().len(), 1);
        let mut f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        use std::io::{Seek, SeekFrom};
        f.seek(SeekFrom::Start(32 * 2048)).unwrap();
        f.write_all(b"bad!").unwrap();
        assert!(core.import_ps3_disc(&p).is_err());
        assert_eq!(core.snapshot().unwrap().editions.len(), 1);
        let update = t.path().join("update.iso");
        disc_iso(&update, "GD");
        assert!(core.import_ps3_disc(&update).is_err());
        assert_eq!(core.snapshot().unwrap().editions.len(), 1);
    }
    #[test]
    fn bounded_psf_identity_parser_rejects_bad_offsets_duplicates_and_unicode_ids() {
        let bytes = metadata("DG");
        let parsed = parse_sfo(&bytes).unwrap();
        assert_eq!(parsed.title_id, "BCUS98111");
        assert_eq!(parsed.app_version.as_deref(), Some("02.00"));
        for len in 0..bytes.len() {
            assert!(parse_sfo(&bytes[..len]).is_err(), "truncation at {len}");
        }
        let mut corrupt = bytes.clone();
        corrupt[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_sfo(&corrupt).is_err());
        let mut corrupt = bytes.clone();
        corrupt[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_sfo(&corrupt).is_err());
        assert!(parse_sfo(&vec![0; MAX_SFO + 1]).is_err());
        assert!(parse_sfo(&sfo(&[("TITLE", "a"), ("TITLE", "b")])).is_err());
        for id in ["ééé123", "AB€1234", "ABCD1234", "ABCD123456", "abcd12345"] {
            assert!(parse_sfo(&sfo(&[
                ("TITLE", "Test"),
                ("TITLE_ID", id),
                ("CATEGORY", "DG")
            ]))
            .is_err());
        }
    }

    #[test]
    fn folder_inspection_preserves_sources_and_separates_base_candidates_from_game_data() {
        let t = tempfile::tempdir().unwrap();
        for (name, cat) in [
            ("disc", "DG"),
            ("digital", "HG"),
            ("update", "GD"),
            ("other", "AC"),
        ] {
            tree(&t.path().join(name), cat);
        }
        let file = t.path().join("disc/PS3_GAME/PARAM.SFO");
        let before = Sha256::digest(fs::read(&file).unwrap());
        let report = inspect(t.path()).unwrap();
        assert_eq!(report.items.len(), 4);
        assert!(!report.playable);
        assert_eq!(
            report
                .items
                .iter()
                .filter(|i| i.kind == "game_data")
                .count(),
            1
        );
        let disc = report
            .items
            .iter()
            .find(|i| i.kind == "disc_folder")
            .unwrap();
        assert!(disc.boot_file_present && disc.artwork_present);
        assert_eq!(disc.status, "Needs RPCS3 setup and launch validation");
        assert_eq!(
            report
                .items
                .iter()
                .find(|i| i.kind == "game_data")
                .unwrap()
                .status,
            "Not identified as a base game"
        );
        assert_eq!(Sha256::digest(fs::read(file).unwrap()), before);
        fs::remove_file(t.path().join("disc/PS3_GAME/USRDIR/EBOOT.BIN")).unwrap();
        assert_eq!(
            inspect(&t.path().join("disc")).unwrap().items[0].status,
            "Game layout incomplete"
        );
        assert!(!t.path().join("library.db").exists());
    }

    #[test]
    fn archive_headers_never_infer_identity_or_extract_payloads_and_unsafe_paths_fail() {
        let t = tempfile::tempdir().unwrap();
        let archive = t.path().join("Alleged title.dec.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        zip.start_file(
            "Alleged title.dec.iso",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"not an ISO").unwrap();
        zip.start_file("Vimm's Lair.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"not read by discovery").unwrap();
        zip.finish().unwrap();
        let before = Sha256::digest(fs::read(&archive).unwrap());
        let report = inspect(&archive).unwrap();
        assert_eq!(report.inspected_entries, 2);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].kind, "disc_image");
        assert!(report.items[0].metadata.is_none());
        assert_eq!(report.archive_unpacked_bytes, Some(31));
        assert_eq!(Sha256::digest(fs::read(&archive).unwrap()), before);
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 1);
        let collection = inspect(t.path()).unwrap();
        assert_eq!(collection.items[0].kind, "archive");
        let mut zip = zip::ZipWriter::new(File::create(t.path().join("unsafe.zip")).unwrap());
        zip.start_file("../outside.iso", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        assert!(inspect(&t.path().join("unsafe.zip")).is_err());
    }

    #[test]
    fn linked_metadata_and_devices_are_not_read_and_scan_depth_is_bounded() {
        let t = tempfile::tempdir().unwrap();
        let outside = t.path().join("outside");
        tree(&outside, "HG");
        let root = t.path().join("root");
        fs::create_dir(&root).unwrap();
        let linked_file =
            marquee_platform::plant_link(outside.join("PARAM.SFO"), root.join("PARAM.SFO"));
        marquee_platform::symlink(&outside, root.join("linked")).unwrap();
        if linked_file {
            assert!(inspect(&root.join("PARAM.SFO")).is_err());
        }
        assert!(inspect(&root).unwrap().items.is_empty());
        assert!(inspect(Path::new("/dev/null")).is_err());
        assert!(inspect(Path::new("relative.iso")).is_err());
        let deep = root.join("a/b/c/d/e/f/g/h/i/j");
        fs::create_dir_all(&deep).unwrap();
        tree(&deep, "HG");
        let report = inspect(&root).unwrap();
        assert!(report.truncated);
        assert!(report.items.is_empty());
    }
}
