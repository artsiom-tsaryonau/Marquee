//! Find games in the folders the owner downloads into, with no manual step.
//!
//! Each downloaded folder is searched a few levels deep. A Linux Ren'Py game is
//! left to the library scan; otherwise a Windows game gets a Marquee `.mqwin`
//! entry. A folder whose program is unclear is reported, never guessed. Each
//! find is remembered, so a game removed from the library is not added again.

use crate::{AppError, Core, EventSink, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Folder levels searched below the watched folder.
const DEPTH: usize = 3;
/// A folder changed more recently than this may still be unpacking.
const SETTLE: Duration = Duration::from_secs(60);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Watch {
    #[serde(default)]
    folders: Vec<PathBuf>,
    /// Programs and start scripts already dealt with.
    #[serde(default)]
    seen: BTreeSet<PathBuf>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Found {
    pub name: String,
    pub program: PathBuf,
}

#[derive(Debug, Default, Serialize)]
pub struct DownloadReport {
    /// Windows games given a library entry (or, in a dry run, that would be).
    pub windows: Vec<Found>,
    /// Linux Ren'Py games not seen before; the library scan lists them.
    pub renpy: Vec<PathBuf>,
    /// Folders that need `marquee windows add`, and why.
    pub unclear: Vec<String>,
}

impl DownloadReport {
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty() && self.renpy.is_empty()
    }
}

#[derive(Debug, PartialEq)]
enum Folder {
    Renpy(PathBuf),
    Windows(PathBuf),
    Unclear(String),
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::new("DOWNLOADS", message.into())
}

/// Installers, crash reporters and runtimes that ship beside games.
fn is_helper(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "unitycrashhandler",
        "unins",
        "setup",
        "install",
        "vc_redist",
        "vcredist",
        "dxsetup",
        "dxwebsetup",
        "directx",
        "dotnet",
        "oalinst",
        "notification_helper",
        "crashpad",
        "crashreport",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

/// The one program that starts the game among `names`, all in `dir`.
fn pick_program(dir: &Path, mut names: Vec<String>) -> std::result::Result<String, Vec<String>> {
    names.retain(|n| !is_helper(n));
    names.sort();
    // Ren'Py ships a 32-bit twin: Game.exe and Game-32.exe.
    let all = names.clone();
    names.retain(|n| {
        !n.strip_suffix("-32.exe")
            .is_some_and(|stem| all.iter().any(|o| o == &format!("{stem}.exe")))
    });
    if names.len() > 1 {
        // An engine keeps the game's data under the program's own name.
        let named: Vec<_> = names
            .iter()
            .filter(|n| {
                let stem = &n[..n.len() - 4];
                dir.join(format!("{stem}_Data")).is_dir()
                    || dir.join(format!("{stem}.pck")).is_file()
                    || dir.join(format!("{stem}.py")).is_file()
            })
            .cloned()
            .collect();
        if named.len() == 1 {
            return Ok(named[0].clone());
        }
        if let Some(game) = names.iter().find(|n| n.eq_ignore_ascii_case("game.exe")) {
            return Ok(game.clone());
        }
    }
    match names.as_slice() {
        [only] => Ok(only.clone()),
        _ => Err(names),
    }
}

/// What the game folder at or below `dir` is. Links are not followed.
fn classify(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, Folder)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let (mut folders, mut programs, mut scripts) = (Vec::new(), Vec::new(), Vec::new());
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            folders.push(entry.path());
        } else if kind.is_file() {
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".exe") {
                programs.push(name);
            } else if lower.ends_with(".sh") {
                scripts.push(entry.path());
            }
        }
    }
    scripts.sort();
    if let Some(script) = scripts
        .into_iter()
        .find(|s| crate::library::is_renpy_start_script(s))
    {
        out.push((dir.to_path_buf(), Folder::Renpy(script)));
    } else if !programs.is_empty() {
        match pick_program(dir, programs) {
            Ok(name) => out.push((dir.to_path_buf(), Folder::Windows(dir.join(name)))),
            // Only installers or helpers: not a game.
            Err(names) if names.is_empty() => {}
            Err(names) => out.push((
                dir.to_path_buf(),
                Folder::Unclear(format!("several programs: {}", names.join(", "))),
            )),
        }
    } else if depth < DEPTH {
        folders.sort();
        for folder in folders {
            classify(&folder, depth + 1, out);
        }
    }
}

fn settled(dir: &Path, settle: Duration) -> bool {
    settle.is_zero()
        || fs::metadata(dir)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= settle)
}

/// A title for `program`: its name, or its folder's when the name says nothing.
fn title(program: &Path) -> String {
    let stem = program
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if ["game", "nw", "start", "launcher", "player"]
        .iter()
        .any(|generic| stem.eq_ignore_ascii_case(generic))
    {
        folder_name(program).unwrap_or(stem)
    } else {
        stem
    }
}

fn folder_name(program: &Path) -> Option<String> {
    Some(
        program
            .parent()?
            .file_name()?
            .to_string_lossy()
            .into_owned(),
    )
}

/// The value most games already use.
fn most_common<T: Ord + Clone>(values: impl Iterator<Item = T>) -> Option<T> {
    let mut counts = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_insert(0usize) += 1;
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(v, _)| v)
}

impl Core {
    fn watch_file(&self) -> PathBuf {
        self.windows_dir().join("watch.json")
    }

    fn read_watch(&self) -> Result<Watch> {
        match fs::read(self.watch_file()) {
            Ok(raw) => Ok(serde_json::from_slice(&raw)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Watch::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn write_watch(&self, watch: &Watch) -> Result<()> {
        fs::create_dir_all(self.windows_dir())?;
        let part = self.watch_file().with_extension("json.part");
        fs::write(&part, serde_json::to_string_pretty(watch)?)?;
        fs::rename(part, self.watch_file())?;
        Ok(())
    }

    pub fn watched_downloads(&self) -> Result<Vec<PathBuf>> {
        Ok(self.read_watch()?.folders)
    }

    /// Watch `folder` for downloaded games, or stop watching it.
    pub fn watch_downloads(&self, folder: &Path, on: bool) -> Result<Vec<PathBuf>> {
        let folder = fs::canonicalize(folder)?;
        if !folder.is_dir() {
            return Err(invalid("choose the folder you download games into"));
        }
        let mut watch = self.read_watch()?;
        watch.folders.retain(|f| f != &folder);
        if on {
            watch.folders.push(folder.clone());
        }
        self.write_watch(&watch)?;
        // Linux Ren'Py games in the same folder come from the library scan.
        if on
            && !self
                .with_db(|db| db.list_roots())?
                .iter()
                .any(|r| r.system == "renpy" && folder.starts_with(&r.path))
        {
            let label = crate::catalog::by_id("renpy")?.display_name;
            self.add_root("renpy", folder, Some(label))?;
        }
        Ok(watch.folders)
    }

    /// Give new downloads their library entries. The library scan lists them.
    pub fn discover_downloads(&self, dry_run: bool) -> Result<DownloadReport> {
        self.discover_settled(dry_run, SETTLE)
    }

    fn discover_settled(&self, dry_run: bool, settle: Duration) -> Result<DownloadReport> {
        let mut watch = self.read_watch()?;
        let mut report = DownloadReport::default();
        if watch.folders.is_empty() {
            return Ok(report);
        }
        let games_dir = self.windows_dir().join("games");
        let existing: Vec<(PathBuf, crate::windows::Game)> = fs::read_dir(&games_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "mqwin"))
            .filter_map(|p| Some((p.clone(), crate::windows::read(&p).ok()?)))
            .collect();
        let mut found = Vec::new();
        for folder in &watch.folders {
            let mut downloads: Vec<_> = fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.path())
                .collect();
            downloads.sort();
            for download in downloads {
                classify(&download, 1, &mut found);
            }
        }
        let mut taken: BTreeSet<String> = existing
            .iter()
            .filter_map(|(p, _)| Some(p.file_stem()?.to_string_lossy().into_owned()))
            .collect();
        let mut changed = false;
        for (dir, folder) in found {
            if !settled(&dir, settle) {
                continue;
            }
            match folder {
                Folder::Renpy(script) => {
                    if !watch.seen.contains(&script) {
                        report.renpy.push(script.clone());
                        watch.seen.insert(script);
                        changed = true;
                    }
                }
                Folder::Unclear(why) => report.unclear.push(format!("{}: {why}", dir.display())),
                Folder::Windows(program) => {
                    if watch.seen.contains(&program) {
                        continue;
                    }
                    // Already set up by hand, whichever program was chosen.
                    if existing.iter().any(|(_, g)| g.exe.parent() == Some(&dir)) {
                        watch.seen.insert(program);
                        changed = true;
                        continue;
                    }
                    let mut name = title(&program);
                    let mut slug = crate::windows::slug(&name).unwrap_or_default();
                    // Another version of a listed game: name it after its folder.
                    if slug.is_empty() || taken.contains(&slug) {
                        name = folder_name(&program).unwrap_or(name);
                        slug = crate::windows::slug(&name)?;
                    }
                    let base = slug.clone();
                    let mut number = 2;
                    while !taken.insert(slug.clone()) {
                        slug = format!("{base}-{number}");
                        number += 1;
                    }
                    if !dry_run {
                        self.add_downloaded_game(&slug, &name, &program, &existing)?;
                        watch.seen.insert(program.clone());
                        changed = true;
                    }
                    report.windows.push(Found { name, program });
                }
            }
        }
        if changed && !dry_run {
            self.write_watch(&watch)?;
        }
        Ok(report)
    }

    fn add_downloaded_game(
        &self,
        slug: &str,
        name: &str,
        program: &Path,
        existing: &[(PathBuf, crate::windows::Game)],
    ) -> Result<()> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let proton = most_common(existing.iter().map(|(_, g)| g.proton.clone()))
            .or_else(|| {
                let mut builds: Vec<_> = fs::read_dir(self.windows_dir().join("proton"))
                    .ok()?
                    .flatten()
                    .filter(|e| e.path().join("proton").is_file())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                builds.sort();
                builds.pop()
            })
            .unwrap_or_else(|| crate::windows::PINNED_PROTON.to_owned());
        // Nothing to download when the build is already here.
        if let Some(home) = &home {
            self.adopt_proton(&proton, home)?;
        }
        // One shared prefix for downloads: Unity and Godot keep saves in it, so
        // a newer version of a game finds the saves of the older one.
        let watched = self.read_watch()?.folders;
        let prefix = most_common(
            existing
                .iter()
                .filter(|(_, g)| watched.iter().any(|f| g.exe.starts_with(f)))
                .map(|(_, g)| g.prefix.clone()),
        )
        .or_else(|| {
            home.map(|h| h.join("Games/umu/umu-default"))
                .filter(|p| p.is_dir())
        })
        .unwrap_or_else(|| self.windows_dir().join("prefixes/downloads"));
        let games = self.ensure_windows_root()?;
        crate::windows::write_new(
            &games,
            slug,
            &crate::windows::Game {
                schema: 1,
                name: name.to_owned(),
                exe: program.to_path_buf(),
                args: Vec::new(),
                prefix,
                proton,
                env: BTreeMap::new(),
                post_exit: None,
                tried: Vec::new(),
            },
        )?;
        Ok(())
    }

    /// Rescan only when the watched folders hold something new. True if they did.
    pub fn check_downloads(&self) -> Result<bool> {
        let report = self.discover_downloads(false)?;
        if report.is_empty() {
            return Ok(false);
        }
        self.scan(None, None)?;
        self.events.emit(crate::model::CoreEvent::LibraryChanged);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    fn renpy(dir: &Path) {
        put(&dir.join("Novel.sh"));
        put(&dir.join("Novel.py"));
        put(&dir.join("Novel.exe"));
        for sub in ["renpy", "game", "lib"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
    }

    fn found(root: &Path) -> Vec<Folder> {
        let mut out = Vec::new();
        classify(root, 1, &mut out);
        out.into_iter().map(|(_, f)| f).collect()
    }

    #[test]
    fn downloads_are_told_apart() {
        let temp = tempfile::tempdir().unwrap();
        let at = |p: &str| temp.path().join(p);
        renpy(&at("novel/Novel-1.0-pc"));
        assert_eq!(
            found(&at("novel")),
            [Folder::Renpy(at("novel/Novel-1.0-pc/Novel.sh"))]
        );
        put(&at("unity/My Game.exe"));
        put(&at("unity/UnityCrashHandler64.exe"));
        assert_eq!(
            found(&at("unity")),
            [Folder::Windows(at("unity/My Game.exe"))]
        );
        put(&at("twin/Old-32.exe"));
        put(&at("twin/Old.exe"));
        assert_eq!(found(&at("twin")), [Folder::Windows(at("twin/Old.exe"))]);
        put(&at("engine/tool.exe"));
        put(&at("engine/Story.exe"));
        put(&at("engine/Story.pck"));
        assert_eq!(
            found(&at("engine")),
            [Folder::Windows(at("engine/Story.exe"))]
        );
        put(&at("two/a.exe"));
        put(&at("two/b.exe"));
        assert!(matches!(found(&at("two"))[..], [Folder::Unclear(_)]));
        put(&at("installer/setup.exe"));
        put(&at("mods/notes/readme.txt"));
        assert!(found(&at("installer")).is_empty() && found(&at("mods")).is_empty());
        put(&at("deep/a/b/c/Late.exe"));
        assert!(found(&at("deep")).is_empty());
    }

    #[test]
    fn a_dry_run_changes_nothing_and_unfinished_downloads_wait() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open(Some(temp.path().join("data")), false).unwrap();
        let downloads = temp.path().join("downloads");
        put(&downloads.join("Fresh-1.0/Game.exe"));
        core.watch_downloads(&downloads, true).unwrap();
        let waiting = core.discover_downloads(true).unwrap();
        assert!(waiting.windows.is_empty());
        let report = core.discover_settled(true, Duration::ZERO).unwrap();
        assert_eq!(report.windows[0].name, "Fresh-1.0");
        assert!(!core.windows_dir().join("games/fresh-1-0.mqwin").exists());
        assert_eq!(core.watched_downloads().unwrap().len(), 1);
        core.watch_downloads(&downloads, false).unwrap();
        assert!(core.watched_downloads().unwrap().is_empty());
    }
}
