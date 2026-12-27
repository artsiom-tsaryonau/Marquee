//! One way to add games: take any path, say what it is without changing
//! anything, then hand it to the importer that handles that kind.
use crate::error::{AppError, Result};
use crate::intake::{
    ext_of, game_roots, identify_game, kind_of, list_entries_within, system_for, Entry,
    IntakeReport, Outcome, Source, GAME_MAX_ENTRIES, GAME_MAX_TOTAL,
};
use crate::setup::Need;
use crate::Core;
use serde::Serialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Files one folder game or download folder may hold before it is refused.
const MAX_WALK: usize = GAME_MAX_ENTRIES;
/// Names browsers and download tools give unfinished files.
const PARTIAL: &[&str] = &["part", "crdownload", "partial", "!qb", "aria2", "download"];

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// Unpack an archive into the library.
    Unpack,
    /// Copy a game folder into the library.
    CopyGame,
    /// Copy a disc image or cartridge into the library.
    CopyFiles,
    /// Import a `.marquee` package.
    ImportPackage,
    /// Install a PS3 package into RPCS3.
    InstallPs3,
    /// Unpack a PS4 or PS5 package, or an archive holding one, into the library.
    UnpackPkg,
    /// Add an Xbox 360 Arcade package.
    Xbox360Arcade,
    /// Already inside a library folder: a scan lists it.
    InLibrary,
    /// Marquee cannot add this; `note` says why.
    Refused,
    /// Not a game file Marquee recognises.
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub path: PathBuf,
    pub route: Route,
    /// None when only the disc inside an archive can tell.
    pub system: Option<String>,
    pub title: Option<String>,
    /// A title ID or disc serial read from the contents.
    pub id: Option<String>,
    pub bytes: u64,
    /// It runs an installer, so adding it needs `allow_install`.
    pub needs_confirmation: bool,
    /// What the game still lacks to play: Marquee sets up the automatic ones.
    pub setup: Vec<Need>,
    pub note: String,
}

#[derive(Debug, Clone, Default)]
pub struct AddOptions {
    /// Remove an archive after it unpacked and verified. Nothing else is ever
    /// removed.
    pub delete_source: bool,
    pub allow_install: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AddReport {
    pub plan: Plan,
    /// The library may have changed, so it needs a scan.
    pub changed: bool,
    pub message: String,
    pub source_removed: bool,
}

impl Plan {
    pub(crate) fn new(path: &Path, route: Route, note: impl Into<String>) -> Self {
        Plan {
            path: path.to_path_buf(),
            route,
            system: None,
            title: None,
            id: None,
            bytes: fs::metadata(path).map_or(0, |m| if m.is_file() { m.len() } else { 0 }),
            needs_confirmation: false,
            setup: Vec::new(),
            note: note.into(),
        }
    }

    pub(crate) fn system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }

    /// Whether adding it would do something.
    pub fn actionable(&self) -> bool {
        !matches!(
            self.route,
            Route::InLibrary | Route::Refused | Route::Unknown
        )
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Why a file is an unfinished download, if it is one.
fn unfinished(path: &Path, size: u64) -> Option<&'static str> {
    if PARTIAL.contains(&ext_of(path).as_str()) {
        return Some("The download is not finished.");
    }
    let mut partner = path.as_os_str().to_os_string();
    partner.push(".part");
    if Path::new(&partner).exists() {
        return Some("The download is not finished (a .part file sits beside it).");
    }
    (size == 0).then_some("The file is empty; a download may not have finished.")
}

/// Regular files under `base`, with paths relative to it. Links are refused.
pub(crate) fn walk(base: &Path) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        for child in fs::read_dir(base.join(&dir))? {
            let child = child?;
            let rel = dir.join(child.file_name());
            let kind = child.file_type()?;
            if kind.is_dir() {
                pending.push(rel);
                continue;
            }
            if !kind.is_file() {
                return Err(AppError::new(
                    "INTAKE_UNSAFE",
                    format!("{} is a link or special file", rel.display()),
                ));
            }
            if out.len() >= MAX_WALK {
                return Err(AppError::new(
                    "INTAKE_LIMIT",
                    "The folder has too many files",
                ));
            }
            let raw = rel
                .to_str()
                .ok_or_else(|| AppError::new("INTAKE_UNSAFE", "A file name is not Unicode"))?
                .to_string();
            out.push(Entry {
                raw,
                size: child.metadata()?.len(),
                index: out.len(),
                crc32: None,
                rel,
            });
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

/// A folder that is itself a game, judged by its markers only.
fn is_game_folder(dir: &Path) -> bool {
    let has =
        |marker: &str, program: &str| dir.join(marker).is_file() && dir.join(program).is_file();
    has("sce_sys/param.json", "eboot.bin")
        || has("sce_sys/param.sfo", "eboot.bin")
        || has("PS3_GAME/PARAM.SFO", "PS3_GAME/USRDIR/EBOOT.BIN")
}

/// The files a loose disc image or cartridge is made of: a sheet and its tracks,
/// or the one file.
fn loose_files(path: &Path) -> Result<Vec<Entry>> {
    let base = path.parent().unwrap_or(Path::new("."));
    let mut names = vec![PathBuf::from(name_of(path))];
    if ext_of(path) == "cue" {
        for track in crate::cue::manifest(path)?.tracks {
            let name = crate::intake::safe_rel(&track.file)
                .ok_or_else(|| crate::intake::unsafe_entry(&track.file))?;
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
        .into_iter()
        .enumerate()
        .map(|(index, rel)| {
            Ok(Entry {
                raw: marquee_platform::portable(&rel),
                size: fs::metadata(base.join(&rel))?.len(),
                index,
                crc32: None,
                rel,
            })
        })
        .collect()
}

impl Core {
    /// What each thing at `path` is and how it would be added. A folder that is
    /// not itself a game is looked through one level deep. Changes nothing.
    pub fn identify_add(&self, path: &Path) -> Result<Vec<Plan>> {
        let path = marquee_platform::canonicalize(path)?;
        if !path.is_dir() || is_game_folder(&path) {
            return Ok(vec![self.plan(&path)]);
        }
        let mut children: Vec<PathBuf> = fs::read_dir(&path)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| !name_of(p).starts_with('.'))
            .collect();
        children.sort();
        // A sheet speaks for its tracks.
        let has_sheet = children.iter().any(|p| ext_of(p) == "cue");
        Ok(children
            .iter()
            .filter(|p| !(has_sheet && ext_of(p) == "bin"))
            .filter(|p| !p.is_dir() || is_game_folder(p))
            .map(|p| self.plan(p))
            .filter(|plan| plan.route != Route::Unknown)
            .collect())
    }

    /// One file or game folder. A problem reading it is a refusal, not an error,
    /// so one bad download never hides the rest.
    fn plan(&self, path: &Path) -> Plan {
        let mut plan = self.try_plan(path).unwrap_or_else(|e| {
            let note = match e.code.as_str() {
                "INTAKE_FORMAT" => format!("Damaged or incomplete archive: {}", e.message),
                _ => e.message,
            };
            Plan::new(path, Route::Refused, note)
        });
        if !matches!(plan.route, Route::Refused | Route::Unknown) {
            if let (Some(system), Some(id)) = (&plan.system, &plan.id) {
                // A disc serial carries its region in brackets.
                let id = id.split(' ').next().unwrap_or(id);
                if let Ok(setup) = self.title_setup(system, id) {
                    plan.setup = setup.needs.into_iter().filter(|n| !n.ready).collect();
                }
            }
        }
        plan
    }

    fn in_library(&self, path: &Path) -> Result<bool> {
        Ok(self
            .snapshot()?
            .roots
            .iter()
            .filter_map(|r| marquee_platform::canonicalize(&r.path).ok())
            .any(|root| path.starts_with(root)))
    }

    fn try_plan(&self, path: &Path) -> Result<Plan> {
        if path.is_dir() {
            if !is_game_folder(path) {
                return Ok(Plan::new(path, Route::Unknown, "Not a game folder."));
            }
            return self.plan_listing(path, &Source::Disk(path.into()), walk(path)?);
        }
        let size = fs::metadata(path)?.len();
        if let Some(why) = unfinished(path, size) {
            return Ok(Plan::new(path, Route::Refused, why));
        }
        let ext = ext_of(path);
        if ext == "marquee" {
            let report = self.import_package(path, None, true)?;
            let mut plan = Plan::new(path, Route::ImportPackage, report.warnings.join(" "))
                .system(report.platform);
            plan.title = Some(report.title);
            plan.id = Some(report.title_id).filter(|id| !id.is_empty());
            plan.bytes = report.bytes;
            return Ok(plan);
        }
        let mut head = [0u8; 8];
        let read = fs::File::open(path)?.read(&mut head)?;
        let head = &head[..read];
        if let Some(console) = crate::console_pkg::Console::of(head) {
            return self.plan_package(path, console);
        }
        if head.starts_with(b"\x7fPKG") {
            let header = crate::ps3_packages::read_header(path).map_err(|_| {
                AppError::new(
                    "INTAKE_PLATFORM",
                    "A PSP or Vita package, or a PS3 package Marquee cannot read.",
                )
            })?;
            let mut plan = Plan::new(
                path,
                Route::InstallPs3,
                "Installs into RPCS3. A game goes in before its updates and add-ons.",
            )
            .system("ps3");
            plan.id = Some(header.content_id);
            plan.needs_confirmation = true;
            return Ok(plan);
        }
        if [&b"LIVE"[..], b"PIRS", b"CON "]
            .iter()
            .any(|magic| head.starts_with(magic))
        {
            return Ok(Plan::new(path, Route::Xbox360Arcade, "").system("xbox360"));
        }
        if let Ok(kind) = kind_of(path) {
            let entries = list_entries_within(path, kind, GAME_MAX_ENTRIES, GAME_MAX_TOTAL)?;
            return self.plan_listing(path, &Source::Archive(kind), entries);
        }
        if self.in_library(path)? {
            return Ok(Plan::new(
                path,
                Route::InLibrary,
                "Already in a library folder; a scan lists it.",
            ));
        }
        if ext == "exe" {
            return Ok(Plan::new(
                path,
                Route::Refused,
                "A Windows program. Add it with `marquee windows add`.",
            )
            .system("windows"));
        }
        if ext == "iso" {
            return self.plan_disc(path);
        }
        if ext == "md" && !crate::intake::is_genesis_rom(path)? {
            return Ok(Plan::new(
                path,
                Route::Unknown,
                "A text note, not a cartridge.",
            ));
        }
        match system_for(Path::new(&name_of(path)), size, false) {
            // A script is only part of a Ren'Py game, which is a folder.
            Some(system) if system != "renpy" && crate::catalog::by_id(&system).is_ok() => {
                let entries = loose_files(path)?;
                let mut plan = Plan::new(path, Route::CopyFiles, "").system(system);
                plan.bytes = entries.iter().map(|e| e.size).sum();
                if ext == "cue" {
                    let track = entries.iter().find(|e| ext_of(&e.rel) == "bin");
                    if let Some(track) = track {
                        let image = path.with_file_name(&track.rel);
                        if let Some(found) = marquee_media::iso::disc_system(&image)? {
                            plan.system = Some(found.into());
                            plan.id = disc_serial(&image);
                        } else if marquee_media::saturn::identify(path).is_some() {
                            plan.system = Some("saturn".into());
                        }
                    }
                }
                Ok(plan)
            }
            _ => Ok(Plan::new(
                path,
                Route::Unknown,
                "Not a game file Marquee recognises.",
            )),
        }
    }

    fn plan_disc(&self, path: &Path) -> Result<Plan> {
        if marquee_media::xbox::game_partition(path)?.is_some() {
            return Ok(Plan::new(path, Route::CopyFiles, "").system("xbox"));
        }
        if marquee_media::xbox360::has_partition(path)? {
            return Ok(Plan::new(
                path,
                Route::Refused,
                "An Xbox 360 disc. Use Downloads and archives and choose Xbox 360.",
            )
            .system("xbox360"));
        }
        let found = if marquee_media::saturn::identify(path).is_some() {
            Some("saturn")
        } else {
            marquee_media::iso::disc_system(path)?
        };
        let Some(system) = found else {
            return Ok(Plan::new(
                path,
                Route::Refused,
                "The disc does not say which console it is for. Put it in that console's library folder and scan.",
            ));
        };
        if crate::catalog::by_id(system).is_err() {
            return Ok(Plan::new(
                path,
                Route::Refused,
                "Marquee has no library for this console.",
            )
            .system(system));
        }
        let mut plan = Plan::new(path, Route::CopyFiles, "").system(system);
        plan.id = disc_serial(path);
        Ok(plan)
    }

    /// An archive or a game folder, from its list of files.
    fn plan_listing(&self, path: &Path, source: &Source, entries: Vec<Entry>) -> Result<Plan> {
        let route = match source {
            Source::Archive(_) => Route::Unpack,
            Source::Disk(_) => Route::CopyGame,
        };
        let mut plan = Plan::new(path, route, "");
        plan.bytes = entries.iter().map(|e| e.size).sum();
        let paths: Vec<&Path> = entries.iter().map(|e| e.rel.as_path()).collect();
        match game_roots(&paths).as_slice() {
            [game] => {
                let info = identify_game(path, source, &entries, game)?;
                plan.system = Some(info.system.into());
                if let Some(have) = self.installed_title(info.system, &info.title_id)? {
                    plan.route = Route::InLibrary;
                    plan.note = format!("Already in the library at {}.", have.display());
                } else if matches!(source, Source::Disk(_)) && self.in_library(path)? {
                    plan.route = Route::InLibrary;
                    plan.note = "Already in a library folder; a scan lists it.".into();
                }
                plan.title = Some(info.title);
                plan.id = Some(info.title_id);
                if plan.route != Route::InLibrary {
                    if let Err(damaged) =
                        crate::intake::check_program_in_place(path, source, &entries, game)
                    {
                        plan.route = Route::Refused;
                        plan.note = damaged.message;
                    }
                }
            }
            [] => {
                crate::intake::require_disc_limits(&entries)?;
                let packages = entries.iter().filter(|e| ext_of(&e.rel) == "pkg").count();
                let entries = crate::intake::without_lookalikes(path, source, &entries)?;
                let has_cue = entries.iter().any(|e| ext_of(&e.rel) == "cue");
                let mut systems: Vec<String> = entries
                    .iter()
                    .filter(|e| !crate::intake::is_junk(&e.rel))
                    .filter_map(|e| system_for(&e.rel, e.size, has_cue))
                    .collect();
                systems.sort();
                systems.dedup();
                let disc = entries
                    .iter()
                    .any(|e| matches!(ext_of(&e.rel).as_str(), "iso" | "cue"));
                match systems.as_slice() {
                    // The size or extension is only a guess for a disc.
                    [_] if disc => {
                        plan.note = "The console is read from the disc once unpacked.".into()
                    }
                    [one] => plan.system = Some(one.clone()),
                    [] if crate::intake::looks_like_neogeo_set(
                        &path.file_stem().unwrap_or_default().to_string_lossy(),
                        &entries,
                    ) =>
                    {
                        plan.system = Some("neogeo".into())
                    }
                    [] if packages == 1 && matches!(source, Source::Archive(_)) => {
                        plan.route = Route::UnpackPkg;
                        plan.note = "Holds one package; it is identified once unpacked.".into();
                    }
                    [] if packages > 0 => {
                        plan.route = Route::Refused;
                        plan.note =
                            "It holds several packages. Unpack it and add the game's own package."
                                .into();
                    }
                    [] => {
                        plan.route = Route::Unknown;
                        plan.note = "No game Marquee recognises is inside. For a BIOS pack use `marquee bios import`.".into();
                    }
                    several => {
                        plan.route = Route::Refused;
                        plan.note = format!(
                            "It mixes consoles ({}); unpack it by hand.",
                            several.join(", ")
                        );
                    }
                }
            }
            several => {
                plan.route = Route::Refused;
                plan.note = format!(
                    "It holds {} game folders. Add them one at a time.",
                    several.len()
                );
            }
        }
        Ok(plan)
    }

    /// Add one file or game folder. Sources stay unless `delete_source` removes
    /// a verified archive. Does not rescan; call `scan` after a change.
    pub fn add_path(&self, path: &Path, options: &AddOptions) -> Result<AddReport> {
        let path = marquee_platform::canonicalize(path)?;
        // Look again: what was identified earlier may have changed.
        let plan = self.plan(&path);
        let done = |plan: Plan, changed, message: String, source_removed| AddReport {
            plan,
            changed,
            message,
            source_removed,
        };
        let from_intake = |plan: Plan, report: IntakeReport| {
            let changed = !matches!(report.outcome, Outcome::Skipped);
            done(plan, changed, report.message, report.source_removed)
        };
        match plan.route {
            Route::InLibrary | Route::Refused | Route::Unknown => {
                let message = plan.note.clone();
                Ok(done(plan, false, message, false))
            }
            _ if plan.needs_confirmation && !options.allow_install => Err(AppError::new(
                "ADD_CONFIRM",
                "This runs an installer. Confirm the installation to add it.",
            )),
            Route::Unpack => {
                let report = self.intake_archive(&path, options.delete_source)?;
                Ok(from_intake(plan, report))
            }
            Route::CopyGame => {
                let report = self.place(&path, Source::Disk(path.clone()), walk(&path)?, false)?;
                Ok(from_intake(plan, report))
            }
            Route::CopyFiles => {
                let base = path.parent().unwrap_or(Path::new(".")).to_path_buf();
                let entries = loose_files(&path)?;
                let report = self.place(&path, Source::Disk(base), entries, false)?;
                Ok(from_intake(plan, report))
            }
            Route::ImportPackage => {
                let report = self.import_package(&path, None, false)?;
                let message = format!("Imported {} ({} files).", report.title, report.files);
                Ok(done(plan, report.imported, message, false))
            }
            Route::InstallPs3 => {
                let installed = self.install_ps3_packages(std::slice::from_ref(&path), &[])?;
                let message = format!("Installed {} package(s) into RPCS3.", installed.len());
                Ok(done(plan, true, message, false))
            }
            Route::UnpackPkg => {
                let message = self.add_package(&path)?;
                let removed = options.delete_source && fs::remove_file(&path).is_ok();
                Ok(done(plan, true, message, removed))
            }
            Route::Xbox360Arcade => {
                let out = self.intake_root("xbox360")?;
                let games = self.add_xbox360_arcade(&path, &out)?;
                let message = format!("Added {} Arcade game(s).", games.len());
                Ok(done(plan, true, message, false))
            }
        }
    }
}

fn disc_serial(image: &Path) -> Option<String> {
    let disc = marquee_media::iso::identify_disc_track(image, 0, None).ok()?;
    let id = disc.serial?;
    Some(match disc.region {
        Some(region) => format!("{id} ({region})"),
        None => id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn core(dir: &Path) -> Core {
        Core::open(Some(dir.join("data")), true).unwrap()
    }

    fn zip_of(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    const PARAM: &[u8] = br#"{"titleId":"PPSA00001","localizedParameters":{"defaultLanguage":"en-US","en-US":{"titleName":"Folder Game"}}}"#;

    #[test]
    fn a_zipped_ps5_folder_is_added_whole_and_only_once() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let zip = tmp.path().join("download.zip");
        zip_of(
            &zip,
            &[
                ("read me.txt", b"outside"),
                ("Folder Game/eboot.bin", b"\x4f\x15\x3d\x1dprogram"),
                ("Folder Game/sce_sys/param.json", PARAM),
                ("Folder Game/data/notes.txt", b"game data, not junk"),
            ],
        );
        let plan = &c.identify_add(&zip).unwrap()[0];
        assert_eq!(plan.route, Route::Unpack);
        assert_eq!(plan.system.as_deref(), Some("ps5"));
        assert_eq!(plan.id.as_deref(), Some("PPSA00001"));

        let report = c.add_path(&zip, &AddOptions::default()).unwrap();
        assert!(report.changed, "{}", report.message);
        let root = c.intake_root("ps5").unwrap();
        assert_eq!(
            fs::read(root.join("Folder Game [PPSA00001]/game/data/notes.txt")).unwrap(),
            b"game data, not junk"
        );
        assert!(!root.join("read me.txt").exists());
        assert!(zip.exists());

        c.scan(None, None).unwrap();
        let again = &c.identify_add(&zip).unwrap()[0];
        assert_eq!(again.route, Route::InLibrary, "{}", again.note);
    }

    #[test]
    fn a_program_of_zeros_adds_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let zip = tmp.path().join("padded.zip");
        zip_of(
            &zip,
            &[("g/eboot.bin", &[0u8; 64]), ("g/sce_sys/param.json", PARAM)],
        );
        // The preview already says so.
        let plan = &c.identify_add(&zip).unwrap()[0];
        assert_eq!(plan.route, Route::Refused);
        assert!(plan.note.contains("zeros"), "{}", plan.note);
        let report = c.add_path(&zip, &AddOptions::default()).unwrap();
        assert!(!report.changed);
        // The archive importer refuses it too, before unpacking the rest.
        let error = c.intake_archive(&zip, false).unwrap_err();
        assert_eq!(error.code, "INTAKE_DAMAGED");
        let root = c.intake_root("ps5").unwrap();
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    fn a_game_folder_is_copied_and_the_source_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let game = tmp.path().join("downloads/My Game");
        fs::create_dir_all(game.join("sce_sys")).unwrap();
        fs::write(game.join("eboot.bin"), b"\x4f\x15\x3d\x1dprogram").unwrap();
        fs::write(game.join("sce_sys/param.json"), PARAM).unwrap();
        let options = AddOptions {
            delete_source: true,
            ..Default::default()
        };
        let report = c.add_path(&game, &options).unwrap();
        assert!(report.changed && !report.source_removed);
        assert!(game.join("eboot.bin").is_file());
        let root = c.intake_root("ps5").unwrap();
        assert!(root
            .join("Folder Game [PPSA00001]/game/eboot.bin")
            .is_file());
    }

    #[test]
    fn a_small_ps2_disc_goes_to_ps2_by_its_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let iso = marquee_media::iso::build_test_iso(&[(
            "SYSTEM.CNF",
            b"BOOT2 = cdrom0:\\SCES_517.19;1\n",
        )]);
        let zip = tmp.path().join("small.zip");
        zip_of(&zip, &[("Small.iso", &iso)]);
        let report = c.add_path(&zip, &AddOptions::default()).unwrap();
        assert!(report.message.contains("SCES_517.19"), "{}", report.message);
        assert!(c
            .intake_root("ps2")
            .unwrap()
            .join("small/game/Small.iso")
            .is_file());
        // A second time it is found where it went.
        let again = c.intake_archive(&zip, false).unwrap();
        assert_eq!(again.outcome, Outcome::AlreadyPresent);
        assert_eq!(again.system.as_deref(), Some("ps2"));

        let loose = tmp.path().join("Loose.iso");
        fs::write(&loose, &iso).unwrap();
        let plan = &c.identify_add(&loose).unwrap()[0];
        assert_eq!(plan.route, Route::CopyFiles);
        assert_eq!(plan.system.as_deref(), Some("ps2"));
        assert_eq!(plan.id.as_deref(), Some("SCES_517.19 (PAL)"));
    }

    #[test]
    fn a_download_folder_explains_what_it_cannot_add() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let downloads = tmp.path().join("dl");
        fs::create_dir_all(&downloads).unwrap();
        fs::write(downloads.join("a.rar"), b"").unwrap();
        fs::write(downloads.join("a.rar.part"), b"Rar!").unwrap();
        fs::write(downloads.join("game.pkg"), b"\x7fFIH\x01\0\x03\0").unwrap();
        fs::write(downloads.join("broken.zip"), b"PK\x03\x04nonsense").unwrap();
        fs::write(downloads.join("holiday.docx2"), b"hello").unwrap();
        fs::write(downloads.join("roadmap.md"), "# Plan\n".repeat(100)).unwrap();
        fs::write(downloads.join("run.sh"), b"echo hi").unwrap();
        zip_of(
            &downloads.join("docs.zip"),
            &[("README.md", &[b'a'; 4096]), ("tool/build.sh", b"echo")],
        );
        let plans = c.identify_add(&downloads).unwrap();
        let names: Vec<String> = plans.iter().map(|p| name_of(&p.path)).collect();
        assert_eq!(names, ["a.rar", "a.rar.part", "broken.zip", "game.pkg"]);
        assert!(plans.iter().all(|p| p.route == Route::Refused), "{plans:?}");
    }

    #[test]
    fn a_md_file_is_a_cartridge_only_by_its_header() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let mut rom = vec![0u8; 0x200];
        rom[0x100..0x110].copy_from_slice(b"SEGA MEGA DRIVE ");
        let zip = tmp.path().join("cart.zip");
        zip_of(&zip, &[("Game.md", &rom), ("README.md", &[b'a'; 4096])]);
        let report = c.add_path(&zip, &AddOptions::default()).unwrap();
        assert_eq!(report.plan.system.as_deref(), Some("genesis"));
        let root = c.intake_root("genesis").unwrap();
        assert!(root.join("cart/game/Game.md").is_file());
        assert!(!root.join("README.md").exists());
        let loose = tmp.path().join("Loose.md");
        fs::write(&loose, rom).unwrap();
        assert_eq!(c.identify_add(&loose).unwrap()[0].route, Route::CopyFiles);
    }

    #[test]
    fn an_installer_waits_for_confirmation() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let package = tmp.path().join("dlc.pkg");
        let mut head = vec![0u8; 0x100];
        head[..8].copy_from_slice(b"\x7fPKG\x80\0\0\x01");
        head[0x30..0x54].copy_from_slice(b"UP0001-NPUB00000_00-0000000000000000");
        fs::write(&package, head).unwrap();
        let plan = &c.identify_add(&package).unwrap()[0];
        assert!(plan.needs_confirmation, "{}", plan.note);
        let error = c.add_path(&package, &AddOptions::default()).unwrap_err();
        assert_eq!(error.code, "ADD_CONFIRM");
    }
}
