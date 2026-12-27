//! Immediate intake, from an archive or from files on disk. Durable jobs use the
//! same shared ArchivePlan.
use crate::catalog;
use crate::error::{AppError, Result};
use crate::Core;
pub use marquee_media::archive::*;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;
const FREE_MARGIN: u64 = 256 * 1024 * 1024;
/// A game's description file is a few kilobytes.
const MAX_MARKER: u64 = 1024 * 1024;
/// Consoles a bare disc image can turn out to belong to.
const DISC_SYSTEMS: &[&str] = &["saturn", "ps2", "ps1", "psp", "gamecube", "ps3"];

/// Where the files being added come from.
#[derive(Debug, Clone)]
pub(crate) enum Source {
    Archive(Kind),
    /// Loose files or a folder; each entry's `raw` is its path under this one.
    Disk(PathBuf),
}

impl Source {
    pub(crate) fn extract(
        &self,
        path: &Path,
        wanted: &[(Entry, PathBuf)],
        staging: &Path,
    ) -> Result<()> {
        match self {
            Source::Archive(kind) => extract(path, *kind, wanted, staging),
            Source::Disk(base) => {
                for (entry, rel_out) in wanted {
                    let from = base.join(&entry.raw);
                    if !fs::symlink_metadata(&from)?.is_file() {
                        return Err(unsafe_entry(&entry.raw));
                    }
                    let to = staging.join(rel_out);
                    if let Some(parent) = to.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    if fs::copy(&from, &to)? != entry.size {
                        return Err(AppError::new(
                            "INTAKE_CHANGED",
                            format!("{} changed while it was copied", from.display()),
                        ));
                    }
                }
                Ok(())
            }
        }
    }
}

/// The largest cartridge a `.md` file is read as, and how many are looked at.
const MAX_MD_ROM: u64 = 16 * 1024 * 1024;
const MAX_MD_CHECKS: usize = 64;

/// Whether a file carries the Mega Drive cartridge header.
pub(crate) fn is_genesis_rom(path: &Path) -> Result<bool> {
    let mut head = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(fs::File::open(path)?, 0x110),
        &mut head,
    )?;
    Ok(head
        .get(0x100..0x110)
        .is_some_and(|id| id.windows(4).any(|w| w == b"SEGA")))
}

/// Leave out files that only look like games by their name: `.md` is also a
/// Markdown note, kept only with a cartridge header, and a `.sh` script is a
/// Ren'Py game's only beside Ren'Py's own files.
pub(crate) fn without_lookalikes(
    path: &Path,
    source: &Source,
    entries: &[Entry],
) -> Result<Vec<Entry>> {
    let tmp = tempfile::tempdir()?;
    let mut checked = 0;
    let mut kept = Vec::new();
    let renpy = entries
        .iter()
        .any(|e| matches!(ext_of(&e.rel).as_str(), "rpa" | "rpyc" | "rpy"));
    for entry in entries {
        if ext_of(&entry.rel) == "sh" && !renpy {
            continue;
        }
        if ext_of(&entry.rel) == "md" {
            if !(0x110..=MAX_MD_ROM).contains(&entry.size) || checked >= MAX_MD_CHECKS {
                continue;
            }
            checked += 1;
            let name = PathBuf::from(format!("{checked}.md"));
            source.extract(path, &[(entry.clone(), name.clone())], tmp.path())?;
            let rom = is_genesis_rom(&tmp.path().join(&name))?;
            fs::remove_file(tmp.path().join(&name))?;
            if !rom {
                continue;
            }
        }
        kept.push(entry.clone());
    }
    Ok(kept)
}

/// What a game folder says it is.
#[derive(Debug, Clone)]
pub(crate) struct GameInfo {
    pub system: &'static str,
    pub title: String,
    pub title_id: String,
}

/// Read the description inside a game folder, wherever the folder is.
pub(crate) fn identify_game(
    path: &Path,
    source: &Source,
    entries: &[Entry],
    game: &GameRoot,
) -> Result<GameInfo> {
    let refuse = |message: String| AppError::new("INTAKE_PLATFORM", message);
    let marker = entries
        .iter()
        .find(|e| e.rel == game.marker)
        .filter(|e| e.size <= MAX_MARKER)
        .ok_or_else(|| refuse("The game's description file is missing or too large.".into()))?;
    let tmp = tempfile::tempdir()?;
    let json = marker
        .rel
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    let name = if json {
        "sce_sys/param.json"
    } else {
        "sce_sys/param.sfo"
    };
    source.extract(path, &[(marker.clone(), name.into())], tmp.path())?;
    let ps3 = marker.rel.components().any(|c| {
        c.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("PS3_GAME")
    });
    let meta = if json {
        crate::library::ps5_param(&tmp.path().join("eboot.bin"))
            .ok_or_else(|| refuse("param.json does not describe a PS5 game.".into()))?
    } else {
        crate::ps3::parse_sfo(&fs::read(tmp.path().join(name))?)?
    };
    let system = if json {
        "ps5"
    } else if ps3 {
        "ps3"
    } else if meta.title_id.starts_with("PCS") {
        return Err(refuse(format!(
            "{} is a Vita game folder. Vita games are installed in Vita3K.",
            meta.title
        )));
    } else {
        "ps4"
    };
    if system == "ps4" && meta.category == "gp" {
        return Err(refuse(format!(
            "{} is a PS4 update. Updates are not added on their own yet.",
            meta.title
        )));
    }
    Ok(GameInfo {
        system,
        title: meta.title,
        title_id: meta.title_id,
    })
}

/// A dump padded with zeros has no program: refuse it before unpacking it all.
fn require_program(path: &Path) -> Result<()> {
    require_program_start(fs::File::open(path)?)
}

fn require_program_start(reader: impl std::io::Read) -> Result<()> {
    let mut head = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(reader, 4), &mut head)?;
    if head.len() < 4 || head == [0; 4] {
        return Err(AppError::new(
            "INTAKE_DAMAGED",
            "The game's program file is empty or starts with zeros: the download is damaged. Nothing was added.",
        ));
    }
    Ok(())
}

/// The same check before anything is added, where reading the start of one
/// file is cheap: a folder or a ZIP. Other archives are checked while added.
pub(crate) fn check_program_in_place(
    path: &Path,
    source: &Source,
    entries: &[Entry],
    game: &GameRoot,
) -> Result<()> {
    let Some(program) = entries.iter().find(|e| e.rel == game.program) else {
        return Ok(());
    };
    match source {
        Source::Disk(base) => require_program(&base.join(&program.raw)),
        Source::Archive(Kind::Zip) => {
            let bad = |e: zip::result::ZipError| {
                AppError::new("INTAKE_FORMAT", format!("Invalid ZIP: {e}"))
            };
            let mut zip = zip::ZipArchive::new(fs::File::open(path)?).map_err(bad)?;
            let file = zip.by_index(program.index).map_err(bad)?;
            require_program_start(file)
        }
        Source::Archive(_) => Ok(()),
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Files were unpacked into the system's library folder.
    Imported,
    /// An arcade ZIP set was placed unchanged.
    KeptArchive,
    /// Files were stored, but Marquee has no emulator for this system yet.
    StoredNoEmulator,
    /// Everything was already in the library.
    AlreadyPresent,
    /// Nothing was changed.
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntakeReport {
    pub archive: PathBuf,
    pub outcome: Outcome,
    pub system: Option<String>,
    pub dest: Option<PathBuf>,
    pub files: Vec<String>,
    pub message: String,
    pub source_removed: bool,
}

/// A published disc whose data track carries the Saturn system ID.
fn is_saturn(dir: &Path, wanted: &[(Entry, PathBuf)]) -> bool {
    wanted.iter().any(|(_, rel)| {
        matches!(ext_of(rel).as_str(), "cue" | "iso")
            && marquee_media::saturn::identify(&dir.join(rel)).is_some()
    })
}

/// A Redump GD-ROM sheet: Dreamcast discs have a high-density area, which no
/// PlayStation or Saturn sheet has.
fn is_dreamcast(dir: &Path, wanted: &[(Entry, PathBuf)]) -> bool {
    wanted.iter().any(|(_, rel)| {
        ext_of(rel) == "cue"
            && fs::read(dir.join(rel)).is_ok_and(|bytes| {
                String::from_utf8_lossy(&bytes)
                    .to_ascii_uppercase()
                    .contains("HIGH-DENSITY AREA")
            })
    })
}

/// The system a disc filed as PlayStation really belongs to, when its files say so.
fn other_disc_system(dir: &Path, wanted: &[(Entry, PathBuf)]) -> Option<&'static str> {
    if is_saturn(dir, wanted) {
        Some("saturn")
    } else if is_dreamcast(dir, wanted) {
        Some("dreamcast")
    } else {
        None
    }
}

/// The folder name of a title: without site tags, disc numbers or characters
/// a file system dislikes. Matches `scripts/library-layout.py`.
pub(crate) fn folder_title(title: &str) -> String {
    let mut name = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(c) = rest.chars().next() {
        let skipped = ["(axekin.com)", "(Digital)"]
            .into_iter()
            .find(|tag| rest.starts_with(tag))
            .map(str::len)
            .or_else(|| {
                (c == '[')
                    .then(|| rest.find(']').map(|end| end + 1))
                    .flatten()
            })
            .or_else(|| {
                let number = rest.strip_prefix("(Disc ")?;
                let digits = number.find(|c: char| !c.is_ascii_digit())?;
                (digits > 0 && number[digits..].starts_with(')')).then_some(7 + digits)
            });
        if let Some(length) = skipped {
            rest = &rest[length..];
            continue;
        }
        match c {
            '™' | '®' => {}
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => name.push(' '),
            c => name.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    match name.trim_matches([' ', '.']) {
        "" => "game".into(),
        name => name.into(),
    }
}

/// Give a new set the BIOS another set already has beside it, as a hard link.
fn link_neogeo_bios(game: &Path) {
    let beside = game.join("neogeo.zip");
    let Some(root) = game.parent().and_then(Path::parent) else {
        return;
    };
    let bios = fs::read_dir(root).ok().and_then(|dirs| {
        dirs.filter_map(|d| d.ok())
            .map(|d| d.path().join("game/neogeo.zip"))
            .find(|bios| bios.is_file())
    });
    if let Some(bios) = bios.filter(|_| !beside.exists()) {
        // Without it the set is listed as incomplete, which says what to do.
        let _ = fs::hard_link(bios, beside);
    }
}

/// `Title [ID]`, or only the title when the game names no ID.
pub(crate) fn title_label(title: &str, title_id: &str) -> String {
    match title_id {
        "" => folder_title(title),
        id => format!("{} [{id}]", folder_title(title)),
    }
}

/// The title folder under `root` for these files (paths inside `game/`): the
/// one that already holds all of them, whatever it is called, else `name`.
fn title_folder(root: &Path, name: &str, files: &[(PathBuf, u64)]) -> String {
    let held = fs::read_dir(root).ok().and_then(|dirs| {
        dirs.filter_map(|d| d.ok()).find(|d| {
            let game = d.path().join("game");
            files
                .iter()
                .all(|(rel, size)| fs::metadata(game.join(rel)).is_ok_and(|m| m.len() == *size))
        })
    });
    match held.and_then(|d| d.file_name().into_string().ok()) {
        Some(held) => held,
        None => name.into(),
    }
}

/// Move published files to another system's folder, keeping their layout.
fn move_published(from: &Path, to: &Path, wanted: &[(Entry, PathBuf)]) -> Result<()> {
    if let Some((_, rel)) = wanted.iter().find(|(_, rel)| to.join(rel).exists()) {
        return Err(AppError::new(
            "INTAKE_EXISTS",
            format!(
                "{} already exists. The new files are left in {}.",
                to.join(rel).display(),
                from.display()
            ),
        ));
    }
    for (_, rel) in wanted {
        let target = to.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(from.join(rel), &target)?;
    }
    // Drop the now-empty archive folder; never anything that still holds files.
    for (_, rel) in wanted {
        let mut dir = rel.parent();
        while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
            let _ = fs::remove_dir(from.join(d));
            dir = d.parent();
        }
    }
    Ok(())
}

impl Core {
    /// Folder for a system's library files, creating and registering one when
    /// no root exists yet. Returns the path and whether the system is known.
    /// An existing, reachable root for a system, without creating one.
    fn existing_root(&self, system: &str) -> Result<Option<PathBuf>> {
        Ok(self
            .snapshot()?
            .roots
            .into_iter()
            .find(|r| r.system == system && r.path.is_dir())
            .map(|r| r.path))
    }

    pub(crate) fn intake_root(&self, system: &str) -> Result<PathBuf> {
        let snap = self.snapshot()?;
        // A prepared title's folder is receipt-owned, not a general destination
        // for unrelated archive imports (including after its parent relocates).
        let managed =
            marquee_platform::canonicalize(self.paths.data_dir.join("manager/installations")).ok();
        let general_root = |root: &&crate::model::LibraryRoot| {
            !managed.as_ref().is_some_and(|base| {
                marquee_platform::canonicalize(&root.path).is_ok_and(|path| path.starts_with(base))
            })
        };
        if let Some(root) = snap
            .roots
            .iter()
            .filter(general_root)
            .find(|r| r.system == system && r.path.is_dir())
        {
            return Ok(root.path.clone());
        }
        if let Some(collection) = self.collection_root()? {
            if !collection.is_dir() {
                return Err(AppError::new("STORAGE_OFFLINE", "The configured collection folder is unavailable. Reconnect it or change Storage settings before importing."));
            }
            let dir = collection.join("library").join(system);
            fs::create_dir_all(&dir)?;
            if catalog::by_id(system).is_ok() {
                self.add_root(system, dir.clone(), None)?;
            }
            return Ok(dir);
        }
        let base = snap
            .roots
            .iter()
            .filter(general_root)
            .find_map(|r| r.path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| self.paths.data_dir.join("roms"));
        let dir = base.join(system);
        fs::create_dir_all(&dir)?;
        if catalog::by_id(system).is_ok() {
            self.add_root(system, dir.clone(), None)?;
        }
        Ok(dir)
    }

    /// The library folder holding this title, if a game folder of it is there.
    pub(crate) fn installed_title(&self, system: &str, title_id: &str) -> Result<Option<PathBuf>> {
        let snapshot = self.snapshot()?;
        let editions: BTreeSet<&str> = snapshot
            .editions
            .iter()
            .filter(|e| e.system == system)
            .map(|e| e.id.as_str())
            .collect();
        Ok(snapshot
            .media
            .iter()
            .filter(|m| m.available && editions.contains(m.edition_id.as_str()))
            .find(|m| {
                let meta = match system {
                    "ps5" => crate::library::ps5_param(&m.path),
                    "ps4" => crate::library::ps4_param(&m.path),
                    "ps3" => crate::library::ps3_folder_param(&m.path),
                    _ => None,
                };
                meta.is_some_and(|meta| meta.title_id == title_id)
            })
            .map(|m| m.path.clone()))
    }

    /// Add a game that is a folder: keep every file under its own top folder.
    fn place_game(
        &self,
        archive: &Path,
        source: &Source,
        entries: &[Entry],
        game: &GameRoot,
        delete_source: bool,
    ) -> Result<IntakeReport> {
        let info = identify_game(archive, source, entries, game)?;
        let report = |outcome, dest: Option<PathBuf>, files, message: String| IntakeReport {
            archive: archive.to_path_buf(),
            outcome,
            system: Some(info.system.into()),
            dest,
            files,
            message,
            source_removed: false,
        };
        let label = format!("{} [{}]", info.title, info.title_id);
        if let Some(have) = self.installed_title(info.system, &info.title_id)? {
            return Ok(report(
                Outcome::AlreadyPresent,
                have.parent().map(Path::to_path_buf),
                vec![],
                format!("{label} is already in the library."),
            ));
        }
        let name = title_label(&info.title, &info.title_id);
        let inside: Vec<(Entry, PathBuf)> = entries
            .iter()
            .filter_map(|e| {
                let inside = e.rel.strip_prefix(&game.root).ok()?;
                (!e.rel.components().any(|c| c.as_os_str() == "__MACOSX"))
                    .then(|| (e.clone(), inside.to_path_buf()))
            })
            .collect();
        let wanted: Vec<(Entry, PathBuf)> = inside
            .into_iter()
            .map(|(e, rel)| (e, Path::new(&name).join("game").join(rel)))
            .collect();
        let outside = entries.len() - wanted.len();
        let root = self.intake_root(info.system)?;
        let dest = root.join(&name).join("game");
        if dest.exists() {
            let same = wanted
                .iter()
                .all(|(e, rel)| fs::metadata(root.join(rel)).is_ok_and(|m| m.len() == e.size));
            if same {
                return Ok(report(
                    Outcome::AlreadyPresent,
                    Some(dest),
                    vec![],
                    format!("{label} is already unpacked there."),
                ));
            }
            return Err(AppError::new(
                "INTAKE_EXISTS",
                format!(
                    "{} exists and differs. Nothing was changed.",
                    dest.display()
                ),
            ));
        }
        let need: u64 = wanted.iter().map(|(e, _)| e.size).sum();
        require_preparation_space(free_bytes(&root), need.saturating_add(FREE_MARGIN))?;
        let staging = root.join(format!(".marquee-intake-{}", Uuid::new_v4()));
        fs::create_dir_all(&staging)?;
        let result = (|| -> Result<()> {
            let (program, rest): (Vec<_>, Vec<_>) = wanted
                .iter()
                .cloned()
                .partition(|(e, _)| e.rel == game.program);
            source.extract(archive, &program, &staging)?;
            for (_, rel) in &program {
                require_program(&staging.join(rel))?;
            }
            source.extract(archive, &rest, &staging)?;
            fs::create_dir_all(root.join(&name))?;
            fs::rename(staging.join(&name).join("game"), &dest)?;
            Ok(())
        })();
        let _ = fs::remove_dir_all(&staging);
        result?;
        let mut message = format!("Added {label}: {} files.", wanted.len());
        if outside > 0 {
            message.push_str(&format!(
                " {outside} file(s) outside the game folder were left out."
            ));
        }
        let mut done = report(Outcome::Imported, Some(dest), vec![name.clone()], message);
        if delete_source && matches!(source, Source::Archive(_)) && outside == 0 {
            let verified = wanted
                .iter()
                .all(|(e, r)| fs::metadata(root.join(r)).is_ok_and(|m| m.len() == e.size));
            if verified {
                fs::remove_file(archive)?;
                done.source_removed = true;
            }
        }
        Ok(done)
    }

    /// Unpack one archive into the library. Does not rescan; call `scan` after.
    pub fn intake_archive(&self, archive: &Path, delete_source: bool) -> Result<IntakeReport> {
        let kind = kind_of(archive)?;
        let entries = list_entries_within(archive, kind, GAME_MAX_ENTRIES, GAME_MAX_TOTAL)?;
        self.place(archive, Source::Archive(kind), entries, delete_source)
    }

    /// The shared second half of every file import. `delete_source` only ever
    /// removes an archive.
    pub(crate) fn place(
        &self,
        archive: &Path,
        source: Source,
        entries: Vec<Entry>,
        delete_source: bool,
    ) -> Result<IntakeReport> {
        self.storage_move_ready()?;
        let _storage_gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
        self.storage_move_ready()?;
        let delete_source = delete_source && matches!(source, Source::Archive(_));
        let paths: Vec<&Path> = entries.iter().map(|e| e.rel.as_path()).collect();
        match game_roots(&paths).as_slice() {
            [] => require_disc_limits(&entries)?,
            [game] => return self.place_game(archive, &source, &entries, game, delete_source),
            several => {
                return Err(AppError::new(
                    "INTAKE_PLATFORM",
                    format!(
                        "This holds {} game folders. Add them one at a time.",
                        several.len()
                    ),
                ))
            }
        }
        let report = |outcome, system: Option<String>, dest, files, message: String| IntakeReport {
            archive: archive.to_path_buf(),
            outcome,
            system,
            dest,
            files,
            message,
            source_removed: false,
        };
        let stem = archive
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "game".into());
        let playable: Vec<Entry> = without_lookalikes(archive, &source, &entries)?
            .into_iter()
            .filter(|e| !is_junk(&e.rel))
            .collect();
        if playable.is_empty() {
            return Ok(report(
                Outcome::Skipped,
                None,
                None,
                vec![],
                "Nothing playable in this archive (only documents or images).".into(),
            ));
        }
        let has_cue = playable.iter().any(|e| ext_of(&e.rel) == "cue");
        let systems: BTreeSet<String> = playable
            .iter()
            .filter_map(|e| system_for(&e.rel, e.size, has_cue))
            .collect();

        // Arcade sets stay zipped.
        if systems.is_empty()
            && matches!(source, Source::Archive(Kind::Zip))
            && looks_like_neogeo_set(&stem, &playable)
        {
            let dest_dir = self.intake_root("neogeo")?;
            let name = archive
                .file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_else(|| "set.zip".into());
            let size = fs::metadata(archive)?.len();
            let title = title_folder(
                &dest_dir,
                &folder_title(&stem),
                &[(name.clone().into(), size)],
            );
            let dest_dir = dest_dir.join(title).join("game");
            let dest = dest_dir.join(&name);
            if dest.exists() {
                return Ok(report(
                    Outcome::AlreadyPresent,
                    Some("neogeo".into()),
                    Some(dest_dir),
                    vec![name.to_string_lossy().into_owned()],
                    "This set is already in the library.".into(),
                ));
            }
            fs::create_dir_all(&dest_dir)?;
            fs::copy(archive, &dest)?;
            link_neogeo_bios(&dest_dir);
            let mut rep = report(
                Outcome::KeptArchive,
                Some("neogeo".into()),
                Some(dest_dir),
                vec![name.to_string_lossy().into_owned()],
                "Arcade set kept as a ZIP. Its BIOS and parent sets must sit beside it.".into(),
            );
            if delete_source {
                fs::remove_file(archive)?;
                rep.source_removed = true;
            }
            return Ok(rep);
        }

        let system = match systems.len() {
            1 => systems.into_iter().next().unwrap(),
            0 => {
                return Ok(report(
                    Outcome::Skipped,
                    None,
                    None,
                    vec![],
                    "Could not tell which system this belongs to. If it is a BIOS pack use `marquee bios import`.".into(),
                ))
            }
            _ => {
                return Ok(report(
                    Outcome::Skipped,
                    None,
                    None,
                    vec![],
                    format!("Archive mixes systems ({}); unpack it by hand.", systems.into_iter().collect::<Vec<_>>().join(", ")),
                ))
            }
        };

        let supported = catalog::by_id(&system).is_ok();
        let dest_dir = if supported {
            self.intake_root(&system)?
        } else {
            let snap = self.snapshot()?;
            let base = snap
                .roots
                .iter()
                .find_map(|r| r.path.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| self.paths.data_dir.join("roms"));
            let dir = base.join(&system);
            fs::create_dir_all(&dir)?;
            dir
        };

        // Every game gets `<title>/game/`; a folder the archive already had at
        // the top is that title's folder.
        let common_top = playable[0].rel.components().next().filter(|f| {
            playable.len() > 1
                && playable.iter().all(|e| {
                    e.rel.components().count() > 1 && e.rel.components().next() == Some(*f)
                })
        });
        let inside: Vec<(PathBuf, u64)> = playable
            .iter()
            .map(|e| {
                let rel = match common_top {
                    Some(top) => e.rel.strip_prefix(top).unwrap_or(&e.rel).to_path_buf(),
                    None if playable.len() == 1 => e
                        .rel
                        .file_name()
                        .map(PathBuf::from)
                        .unwrap_or_else(|| e.rel.clone()),
                    None => e.rel.clone(),
                };
                (rel, e.size)
            })
            .collect();
        let name = common_top
            .map(|top| top.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_else(|| stem.clone());
        let title = title_folder(&dest_dir, &folder_title(&name), &inside);
        let wanted: Vec<(Entry, PathBuf)> = playable
            .iter()
            .zip(inside)
            .map(|(e, (rel, _))| (e.clone(), Path::new(&title).join("game").join(rel)))
            .collect();

        // .cue/.iso are only a guess until the disc is read, so an earlier import
        // may have filed these under another console.
        let guessed_disc = system == "ps1" || system == "ps2";
        if guessed_disc {
            for other in DISC_SYSTEMS.iter().filter(|other| **other != system) {
                let Some(folder) = self.existing_root(other)? else {
                    continue;
                };
                let present = wanted.iter().all(|(e, rel)| {
                    let path = folder.join(rel);
                    fs::metadata(&path).is_ok_and(|m| {
                        m.len() == e.size
                            || (ext_of(rel) == "cue" && crate::cue::manifest(&path).is_ok())
                    })
                });
                if present {
                    return Ok(report(
                        Outcome::AlreadyPresent,
                        Some((*other).into()),
                        Some(folder),
                        wanted
                            .iter()
                            .map(|(_, r)| marquee_platform::portable(r))
                            .collect(),
                        "Everything in this archive is already in the library.".into(),
                    ));
                }
            }
        }

        let need: u64 = wanted.iter().map(|(e, _)| e.size).sum();
        if let Some(free) = free_bytes(&dest_dir) {
            if free < need.saturating_add(FREE_MARGIN) {
                return Err(AppError::new(
                    "INTAKE_DISK",
                    format!(
                        "Not enough free space in {}: need about {} MiB, have {} MiB",
                        dest_dir.display(),
                        need / 1048576,
                        free / 1048576
                    ),
                ));
            }
        }

        let pending: Vec<&(Entry, PathBuf)> = wanted
            .iter()
            .filter(|(e, rel)| {
                let path = dest_dir.join(rel);
                let is_cue = ext_of(rel) == "cue";
                // A repaired sheet differs in size from the archive copy but resolves.
                fs::metadata(&path).map_or(true, |m| {
                    m.len() != e.size && !(is_cue && crate::cue::manifest(&path).is_ok())
                }) || (is_cue
                    && (!matches!(crate::cue::normalized_import(&path), Ok(None))
                        || !matches!(crate::cue::repair_track_files(&path), Ok(None))))
            })
            .collect();
        if pending.is_empty() {
            // An earlier import (or one that stopped before the move) left a
            // Saturn or Dreamcast disc among PlayStation files: move it now.
            if let Some(other) = (system == "ps1")
                .then(|| other_disc_system(&dest_dir, &wanted))
                .flatten()
            {
                let folder = self.intake_root(other)?;
                move_published(&dest_dir, &folder, &wanted)?;
                let name = if other == "saturn" {
                    "Saturn"
                } else {
                    "Dreamcast"
                };
                return Ok(report(
                    Outcome::Imported,
                    Some(other.into()),
                    Some(folder),
                    wanted
                        .iter()
                        .map(|(_, r)| marquee_platform::portable(r))
                        .collect(),
                    format!("Moved this {name} disc out of the PlayStation folder."),
                ));
            }
            return Ok(report(
                Outcome::AlreadyPresent,
                Some(system),
                Some(dest_dir),
                wanted
                    .iter()
                    .map(|(_, r)| marquee_platform::portable(r))
                    .collect(),
                "Everything in this archive is already in the library.".into(),
            ));
        }

        let staging = dest_dir.join(format!(".marquee-intake-{}", Uuid::new_v4()));
        fs::create_dir_all(&staging)?;
        let mut original_xbox = false;
        let mut read_from_disc: BTreeSet<&'static str> = BTreeSet::new();
        let mut serial: Option<String> = None;
        let result = (|| -> Result<()> {
            let todo: Vec<(Entry, PathBuf)> = pending.iter().map(|p| (*p).clone()).collect();
            source.extract(archive, &todo, &staging)?;
            // Repair provider CUE quoting before publishing any files. Replacing
            // the two delimiter bytes preserves archive size verification.
            for (_, rel) in &todo {
                if ext_of(rel) == "cue" {
                    let path = staging.join(rel);
                    if let Some(bytes) = crate::cue::normalized_import(&path)? {
                        fs::write(path, bytes)?;
                    }
                }
            }
            for (_, rel) in &todo {
                if ext_of(rel) != "iso" {
                    continue;
                }
                let path = staging.join(rel);
                // An original Xbox disc (default.xbe) is filed under Xbox; a redump
                // image is trimmed to the XISO game partition xemu boots.
                if let Some(offset) = marquee_media::xbox::game_partition(&path)? {
                    if offset > 0 {
                        let trimmed = path.with_extension("xiso.part");
                        marquee_media::xbox::write_xiso(&path, offset, &trimmed)?;
                        fs::rename(&trimmed, &path)?;
                    }
                    original_xbox = true;
                    continue;
                }
                if marquee_media::xbox360::has_partition(&path)? {
                    return Err(AppError::new("INTAKE_PLATFORM", "Xbox-family ISO detected. Use Downloads and archives with an explicit Xbox 360 review. Source retained."));
                }
            }
            if guessed_disc {
                for (_, rel) in &todo {
                    if !matches!(ext_of(rel).as_str(), "iso" | "bin") {
                        continue;
                    }
                    let path = staging.join(rel);
                    if let Some(found) = marquee_media::iso::disc_system(&path)? {
                        read_from_disc.insert(found);
                        if matches!(found, "ps1" | "ps2") && serial.is_none() {
                            let disc = marquee_media::iso::identify_disc_track(&path, 0, None)?;
                            serial = disc.serial.map(|id| match disc.region {
                                Some(region) => format!("{id}, {region}"),
                                None => id,
                            });
                        }
                    }
                }
            }
            for (_, rel) in &todo {
                let to = dest_dir.join(rel);
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::rename(staging.join(rel), &to)?;
            }
            // Track files are all in place now; point sheets at renamed tracks.
            for (_, rel) in &wanted {
                if ext_of(rel) == "cue" {
                    let path = dest_dir.join(rel);
                    if let Some(bytes) = crate::cue::repair_track_files(&path)? {
                        fs::write(path, bytes)?;
                    }
                }
            }
            Ok(())
        })();
        let _ = fs::remove_dir_all(&staging);
        result?;

        let on_disc = (read_from_disc.len() == 1)
            .then(|| read_from_disc.iter().next().copied())
            .flatten();
        let actual = if original_xbox {
            "xbox".to_string()
        } else if let Some(other) = guessed_disc
            .then(|| other_disc_system(&dest_dir, &wanted))
            .flatten()
        {
            other.to_string()
        } else {
            on_disc.map_or_else(|| system.clone(), str::to_string)
        };
        let (system, dest_dir, supported) = if actual == system {
            (system, dest_dir, supported)
        } else {
            let supported = catalog::by_id(&actual).is_ok();
            let folder = if supported {
                self.intake_root(&actual)?
            } else {
                dest_dir.with_file_name(&actual)
            };
            move_published(&dest_dir, &folder, &wanted)?;
            (actual, folder, supported)
        };

        let files: Vec<String> = wanted
            .iter()
            .map(|(_, r)| marquee_platform::portable(r))
            .collect();
        let (outcome, message) = if supported {
            (
                Outcome::Imported,
                format!("Unpacked {} file(s).", files.len()),
            )
        } else {
            (
                Outcome::StoredNoEmulator,
                format!(
                    "Stored {} file(s) under {system}, but Marquee has no emulator for it yet.",
                    files.len()
                ),
            )
        };
        let message = match &serial {
            Some(serial) => format!("{message} Disc {serial}."),
            None => message,
        };
        let message = match possible_duplicates(&dest_dir, &wanted) {
            d if d.is_empty() => message,
            d => format!("{message} Possible duplicate of: {}.", d.join(", ")),
        };
        let encrypted_3ds = system == "3ds"
            && wanted.iter().any(|(_, rel)| {
                matches!(ext_of(rel).as_str(), "3ds" | "cci")
                    && marquee_media::n3ds::decrypted(&dest_dir.join(rel)) == Some(false)
            });
        let message = if encrypted_3ds {
            format!(
                "{message} This 3DS dump is encrypted; Azahar needs a decrypted dump to boot it."
            )
        } else {
            message
        };
        let mut rep = report(
            outcome,
            Some(system),
            Some(dest_dir.clone()),
            files,
            message,
        );
        if delete_source {
            let verified = wanted
                .iter()
                .all(|(e, r)| fs::metadata(dest_dir.join(r)).is_ok_and(|m| m.len() == e.size));
            if verified {
                fs::remove_file(archive)?;
                rep.source_removed = true;
            }
        }
        Ok(rep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    fn core(dir: &Path) -> Core {
        Core::open(Some(dir.to_path_buf()), true).unwrap()
    }

    #[test]
    fn preparation_space_refuses_insufficient_or_unknown_capacity_before_writing() {
        assert_eq!(
            require_preparation_space(Some(99), 100).unwrap_err().code,
            "INTAKE_DISK"
        );
        assert_eq!(
            require_preparation_space(None, 100).unwrap_err().code,
            "INTAKE_DISK"
        );
        assert!(require_preparation_space(Some(100), 100).is_ok());
    }

    #[test]
    fn rejects_paths_that_escape() {
        assert!(safe_rel("../evil").is_none());
        assert!(safe_rel("a/../../evil").is_none());
        assert!(safe_rel("/etc/passwd").is_none());
        assert_eq!(safe_rel("a\\b.nds").unwrap(), PathBuf::from("a/b.nds"));
    }

    #[test]
    fn single_cartridge_lands_in_its_system_root_and_source_can_go() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let zip = tmp.path().join("Game (Spain).zip");
        make_zip(
            &zip,
            &[("Game (Spain).nds", b"nds-bytes"), ("readme.txt", b"hi")],
        );
        let r = c.intake_archive(&zip, true).unwrap();
        assert_eq!(r.outcome, Outcome::Imported);
        assert_eq!(r.system.as_deref(), Some("ds"));
        assert_eq!(r.files, vec!["Game (Spain)/game/Game (Spain).nds"]);
        let dest = r.dest.unwrap().join(&r.files[0]);
        assert_eq!(fs::read(dest).unwrap(), b"nds-bytes");
        assert!(r.source_removed && !zip.exists());
        // Second time: nothing to do.
        make_zip(&zip, &[("Game (Spain).nds", b"nds-bytes")]);
        let again = c.intake_archive(&zip, false).unwrap();
        assert_eq!(again.outcome, Outcome::AlreadyPresent);
    }

    #[test]
    fn multi_file_disc_gets_a_folder_and_leaves_no_staging() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let zip = tmp.path().join("Disc (USA).zip");
        make_zip(
            &zip,
            &[
                ("Disc (USA).cue", b"FILE \"Disc (USA).bin\" BINARY"),
                ("Disc (USA).bin", b"xx"),
            ],
        );
        let r = c.intake_archive(&zip, false).unwrap();
        assert_eq!(r.system.as_deref(), Some("ps1"));
        let dest = r.dest.unwrap();
        assert!(dest.join("Disc (USA)/game/Disc (USA).cue").is_file());
        assert!(fs::read_dir(&dest).unwrap().flatten().all(|e| !e
            .file_name()
            .to_string_lossy()
            .starts_with(".marquee-intake")));
        assert!(zip.exists());
    }

    #[test]
    fn a_title_folder_is_named_like_the_layout_script_names_it() {
        for (title, name) in [
            (
                "Final Fantasy VII (axekin.com) (Disc 2)",
                "Final Fantasy VII",
            ),
            ("MOTORSTORM®: PACIFIC RIFT", "MOTORSTORM PACIFIC RIFT"),
            ("Game [SLUS-00594] (Spain).", "Game (Spain)"),
            ("...", "game"),
        ] {
            assert_eq!(folder_title(title), name);
        }
    }

    #[test]
    fn a_disc_already_in_a_titled_folder_is_not_added_again() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let zip = tmp.path().join("Game.zip");
        make_zip(&zip, &[("Game.nds", b"nds-bytes")]);
        let first = c.intake_archive(&zip, false).unwrap();
        let root = first.dest.unwrap();
        fs::rename(root.join("Game"), root.join("Game [ABCD]")).unwrap();
        let again = c.intake_archive(&zip, false).unwrap();
        assert_eq!(again.outcome, Outcome::AlreadyPresent);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[test]
    fn arcade_set_stays_zipped() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let zip = tmp.path().join("kof98.zip");
        make_zip(&zip, &[("242-p1.p1", b"a"), ("242-c1.rom", b"b")]);
        let r = c.intake_archive(&zip, false).unwrap();
        assert_eq!(r.outcome, Outcome::KeptArchive);
        assert!(r.dest.unwrap().join("kof98.zip").is_file());
    }

    #[test]
    fn provider_cue_quotes_are_repaired_on_import_and_reimport() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let archive = tmp.path().join("Disc.zip");
        let cue = b"FILE 'Disc (Track 1).bin' BINARY\r\nTRACK 01 MODE2/2352\r\nINDEX 01 00:00:00\r\nFILE 'Disc (Track 2).bin' BINARY\r\nTRACK 02 AUDIO\r\nINDEX 01 00:00:00\r\n";
        make_zip(
            &archive,
            &[
                ("Disc.cue", cue),
                ("Disc (Track 1).bin", b"data"),
                ("Disc (Track 2).bin", b"audio"),
            ],
        );
        let report = c.intake_archive(&archive, false).unwrap();
        let imported = report.dest.unwrap().join("Disc/game/Disc.cue");
        assert_eq!(crate::cue::manifest(&imported).unwrap().tracks.len(), 2);
        assert_eq!(fs::read(&imported).unwrap().len(), cue.len());
        // Simulate a copy extracted by the old importer: same path and size.
        fs::write(&imported, cue).unwrap();
        assert_eq!(
            c.intake_archive(&archive, false).unwrap().outcome,
            Outcome::Imported
        );
        assert!(crate::cue::manifest(&imported).is_ok());
        assert_eq!(
            c.intake_archive(&archive, false).unwrap().outcome,
            Outcome::AlreadyPresent
        );
        assert!(archive.exists());
    }

    #[test]
    fn a_sheet_naming_renamed_tracks_is_pointed_at_them_once() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let archive = tmp.path().join("Moto.zip");
        let cue = b"FILE \"Moto (En,Fr) (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\nFILE \"Moto (En,Fr) (Track 2).bin\" BINARY\r\n  TRACK 02 AUDIO\r\n    INDEX 01 00:00:00\r\n";
        make_zip(
            &archive,
            &[
                ("Moto/Moto (site).cue", cue),
                ("Moto/Moto   (Track 1) (site).bin", b"data"),
                ("Moto/Moto   (Track 2) (site).bin", b"audio"),
            ],
        );
        let report = c.intake_archive(&archive, false).unwrap();
        assert_eq!(report.outcome, Outcome::Imported);
        let imported = report.dest.unwrap().join("Moto/game/Moto (site).cue");
        let sheet = crate::cue::manifest(&imported).unwrap();
        assert_eq!(sheet.tracks[0].file, "Moto   (Track 1) (site).bin");
        assert_eq!(sheet.tracks[1].file, "Moto   (Track 2) (site).bin");
        assert!(String::from_utf8(fs::read(&imported).unwrap())
            .unwrap()
            .contains("\r\n  TRACK 01"));
        let again = c.intake_archive(&archive, false).unwrap();
        assert_eq!(again.outcome, Outcome::AlreadyPresent);
        // A copy imported before this repair: the archive's sheet, unchanged.
        fs::write(&imported, cue).unwrap();
        c.intake_archive(&archive, false).unwrap();
        assert_eq!(
            crate::cue::manifest(&imported).unwrap().tracks[1].file,
            "Moto   (Track 2) (site).bin"
        );
    }

    #[test]
    fn an_original_xbox_disc_is_filed_under_xbox() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        // XDVDFS descriptor at sector 32 and a root holding default.xbe at 33.
        let mut iso = vec![0u8; 34 * 2048];
        let at = 32 * 2048;
        iso[at..at + 20].copy_from_slice(b"MICROSOFT*XBOX*MEDIA");
        iso[at + 20..at + 24].copy_from_slice(&33u32.to_le_bytes());
        iso[at + 24..at + 28].copy_from_slice(&2048u32.to_le_bytes());
        iso[33 * 2048 + 13] = 11;
        iso[33 * 2048 + 14..33 * 2048 + 25].copy_from_slice(b"default.xbe");
        let archive = tmp.path().join("Halo.zip");
        make_zip(&archive, &[("Halo.iso", &iso)]);
        let report = c.intake_archive(&archive, false).unwrap();
        assert_eq!(report.outcome, Outcome::Imported);
        assert_eq!(report.system.as_deref(), Some("xbox"));
        let dest = report.dest.unwrap();
        assert!(dest.ends_with("xbox"));
        assert!(dest.join("Halo/game/Halo.iso").is_file());
    }

    #[test]
    fn a_saturn_disc_is_filed_under_saturn_not_playstation() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let mut track = vec![0u8; 16];
        let mut id = vec![b' '; 0x100];
        id[..16].copy_from_slice(b"SEGA SEGASATURN ");
        id[0x20..0x28].copy_from_slice(b"MK-81088");
        track.extend(id);
        track.resize(2352 * 2, 0);
        let cue =
            b"FILE \"Nights (Track 1).bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n";
        let archive = tmp.path().join("Nights.zip");
        make_zip(
            &archive,
            &[("Nights.cue", cue), ("Nights (Track 1).bin", &track)],
        );
        let report = c.intake_archive(&archive, false).unwrap();
        assert_eq!(report.outcome, Outcome::Imported);
        assert_eq!(report.system.as_deref(), Some("saturn"));
        let dest = report.dest.unwrap();
        assert!(dest.ends_with("saturn"));
        assert!(dest.join("Nights/game/Nights.cue").is_file());
        let ps1 = c.existing_root("ps1").unwrap();
        assert!(ps1.is_none_or(|dir| !dir.join("Nights").exists()));
        let roots = c.snapshot().unwrap().roots;
        assert!(roots.iter().any(|r| r.system == "saturn" && r.path == dest));
        let again = c.intake_archive(&archive, false).unwrap();
        assert_eq!(again.outcome, Outcome::AlreadyPresent);
        assert_eq!(again.system.as_deref(), Some("saturn"));
        // A copy stranded in the PlayStation folder is moved on the next import.
        let ps1 = c.intake_root("ps1").unwrap();
        fs::rename(dest.join("Nights"), ps1.join("Nights")).unwrap();
        let moved = c.intake_archive(&archive, false).unwrap();
        assert_eq!(moved.system.as_deref(), Some("saturn"));
        assert!(dest.join("Nights/game/Nights.cue").is_file());
        assert!(!ps1.join("Nights").exists());

        let ps1_archive = tmp.path().join("Other.zip");
        let ps1_cue = b"FILE \"Other.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";
        make_zip(
            &ps1_archive,
            &[("Other.cue", ps1_cue), ("Other.bin", &[0u8; 4704])],
        );
        let other = c.intake_archive(&ps1_archive, false).unwrap();
        assert_eq!(other.system.as_deref(), Some("ps1"));
    }

    #[test]
    fn a_dreamcast_gd_rom_sheet_is_filed_under_dreamcast_not_playstation() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let cue = b"REM SINGLE-DENSITY AREA\nFILE \"VP (Track 1).bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\nREM HIGH-DENSITY AREA\nFILE \"VP (Track 3).bin\" BINARY\n  TRACK 03 MODE1/2352\n    INDEX 01 00:00:00\n";
        let archive = tmp.path().join("VP.zip");
        make_zip(
            &archive,
            &[
                ("VP.cue", cue),
                ("VP (Track 1).bin", &[0u8; 4704]),
                ("VP (Track 3).bin", &[0u8; 4704]),
            ],
        );
        let report = c.intake_archive(&archive, false).unwrap();
        assert_eq!(report.outcome, Outcome::Imported);
        assert_eq!(report.system.as_deref(), Some("dreamcast"));
        let dest = report.dest.unwrap();
        assert!(dest.ends_with("dreamcast"));
        assert!(dest.join("VP/game/VP.cue").is_file());
        // A copy stranded in the PlayStation folder is moved on the next import.
        let ps1 = c.intake_root("ps1").unwrap();
        fs::rename(dest.join("VP"), ps1.join("VP")).unwrap();
        let moved = c.intake_archive(&archive, false).unwrap();
        assert_eq!(moved.system.as_deref(), Some("dreamcast"));
        assert!(dest.join("VP/game/VP.cue").is_file());
        assert!(!ps1.join("VP").exists());
    }

    #[test]
    fn hostile_archive_is_refused_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let zip = tmp.path().join("evil.zip");
        make_zip(&zip, &[("../escape.nds", b"x")]);
        let err = c.intake_archive(&zip, false).unwrap_err();
        assert_eq!(err.code, "INTAKE_UNSAFE");
        assert!(!tmp.path().join("escape.nds").exists());
    }

    #[test]
    fn bios_pack_and_documents_are_skipped_not_guessed() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let bios = tmp.path().join("bios.zip");
        make_zip(&bios, &[("SCPH-70012.bin", b"b")]);
        assert_eq!(
            c.intake_archive(&bios, false).unwrap().outcome,
            Outcome::Skipped
        );
        let docs = tmp.path().join("docs.zip");
        make_zip(&docs, &[("readme.txt", b"b")]);
        assert_eq!(
            c.intake_archive(&docs, false).unwrap().outcome,
            Outcome::Skipped
        );
    }

    #[test]
    fn corrupt_rar_is_detected_by_content_and_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let f = tmp.path().join("x.zip");
        fs::write(&f, b"Rar!\x1a\x07\x00 not a zip").unwrap();
        assert_eq!(
            c.intake_archive(&f, false).unwrap_err().code,
            "INTAKE_FORMAT"
        );
    }

    #[test]
    fn stored_rar4_and_rar5_import_real_bytes_and_preserve_sources() {
        for fixture in ["regular4.rar", "regular5.rar"] {
            let tmp = tempfile::tempdir().unwrap();
            let c = core(&tmp.path().join("data"));
            // Content detection must work independently of the extension.
            let source = tmp.path().join("download.zip");
            fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/rar")
                    .join(fixture),
                &source,
            )
            .unwrap();
            let before = fs::read(&source).unwrap();
            let report = c.intake_archive(&source, false).unwrap();
            assert_eq!(report.outcome, Outcome::Imported);
            assert_eq!(report.system.as_deref(), Some("ds"));
            assert_eq!(
                fs::read(report.dest.unwrap().join("download/game/Game.nds")).unwrap(),
                b"synthetic cartridge bytes\n"
            );
            assert_eq!(fs::read(&source).unwrap(), before);
        }
    }

    #[test]
    fn rar_links_and_traversal_are_refused_before_extraction() {
        for fixture in [
            "symlink4.rar",
            "symlink5.rar",
            "hardlink5.rar",
            "filecopy5.rar",
            "directory-link5.rar",
            "traversal5.rar",
            "unknown-link5.rar",
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let c = core(&tmp.path().join("data"));
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/rar")
                .join(fixture);
            let copy = tmp.path().join(fixture);
            fs::copy(&source, &copy).unwrap();
            let error = c.intake_archive(&copy, true).unwrap_err();
            assert_eq!(error.code, "INTAKE_UNSAFE", "{fixture}: {error}");
            assert!(source.exists());
            assert!(!tmp.path().join("outside.nds").exists());
            assert!(!c.paths.data_dir.join("roms").exists());
        }
    }

    #[test]
    fn a_long_rar_name_is_read_whole() {
        use marquee_media::archive::{list_entries, Kind};
        let archive =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rar/longname5.rar");
        let entries = list_entries(&archive, Kind::Rar).unwrap();
        // A cut name would be a different path.
        assert_eq!(entries[0].raw, vec!["a".repeat(200); 6].join("/"));
    }

    #[test]
    fn one_volume_of_a_set_is_refused_even_when_its_file_is_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let source = tmp.path().join("part.rar");
        fs::write(&source, include_bytes!("../tests/fixtures/rar/volume5.rar")).unwrap();
        let error = c.intake_archive(&source, true).unwrap_err();
        assert_eq!(error.code, "INTAKE_FORMAT", "{error}");
        assert!(error.message.contains("multi-volume"), "{error}");
    }

    #[test]
    fn damaged_rar_payload_leaves_no_partial_game_and_preserves_source() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(&tmp.path().join("data"));
        let mut bytes = include_bytes!("../tests/fixtures/rar/regular5.rar").to_vec();
        let offset = bytes.windows(9).position(|v| v == b"synthetic").unwrap();
        bytes[offset] ^= 1; // Keep valid headers, break the payload's CRC.
        let source = tmp.path().join("damaged.rar");
        fs::write(&source, bytes).unwrap();
        assert_eq!(
            c.intake_archive(&source, true).unwrap_err().code,
            "INTAKE_FORMAT"
        );
        assert!(source.exists());
        let root = c.paths.data_dir.join("roms/ds");
        assert!(fs::read_dir(root).unwrap().next().is_none());
    }
}
