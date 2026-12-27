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
/// An installed game may keep its program deeper, as in `Base/Binaries/Win64`.
const INSTALLED_DEPTH: usize = 5;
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

/// Folders that hold runtimes, never the game.
fn is_support(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "redist",
        "directx",
        "dotnet",
        "easyanticheat",
        "adobe air",
        "__installer",
        "support",
    ]
    .iter()
    .any(|word| name.contains(word))
}

fn letters(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The program that most likely starts an installed game, for Windows itself: many
/// folders also hold patches, settings and a second build. `None` when no program
/// there is a game.
fn best_program(dir: &Path, top: &Path, names: &[String]) -> Option<String> {
    let folders: Vec<String> = [dir, top]
        .iter()
        .filter_map(|d| Some(letters(&d.file_name()?.to_string_lossy())))
        .collect();
    let mut ranked: Vec<_> = names
        .iter()
        .filter(|n| !is_helper(n))
        .filter_map(|name| {
            let stem = letters(&name[..name.len() - 4]);
            let has = |words: &[&str]| words.iter().any(|word| stem.contains(word));
            let alike = if folders.contains(&stem) {
                0
            } else if stem.chars().count() >= 4
                && folders
                    .iter()
                    .any(|f| f.contains(&stem) || stem.contains(f.as_str()))
            {
                1
            } else {
                2
            };
            let beside = has(&[
                "config",
                "setting",
                "diag",
                "crash",
                "check",
                "language",
                "localiz",
                "bench",
                "editor",
                "tool",
                "sendlog",
                "agth",
                "clean",
                "transfer",
                "decrypt",
                "subprocess",
                "webengine",
                "sysinfo",
                "autorun",
                "report",
            ]);
            if beside && alike > 0 {
                return None;
            }
            let around = has(&["patch", "update", "nodvd", "launch", "startup", "boot"]);
            let size = fs::metadata(dir.join(name)).map_or(0, |m| m.len());
            Some((around, alike, std::cmp::Reverse(size), name))
        })
        .collect();
    ranked.sort();
    ranked.first().map(|r| r.3.clone())
}

/// The games installed in one folder, and their names.
pub(crate) fn installed_in(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut programs = Vec::new();
    installed(folder, folder, 1, &mut programs);
    let programs = without_twins(programs);
    let names = installed_names(folder, &programs);
    programs.into_iter().zip(names).collect()
}

/// `Moon Base · Win64` is the game `Moon Base`.
pub(crate) fn title_of(name: &str) -> String {
    name.split(" · ").next().unwrap_or(name).to_owned()
}

/// Installed games at or below `dir`, for Windows itself.
fn installed(dir: &Path, top: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let (mut folders, mut programs) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
            continue;
        };
        if kind.is_dir() && !name.starts_with('.') && !is_support(&name) {
            folders.push(entry.path());
        } else if kind.is_file() {
            let lower = name.to_ascii_lowercase();
            // The game's disc: what lies beside it is a patch.
            if [".iso", ".mds", ".mdf", ".nrg"]
                .iter()
                .any(|e| lower.ends_with(e))
            {
                return;
            }
            if lower.ends_with(".exe") && !crate::game_folders::unpacks(dir, &name) {
                programs.push(name);
            }
        }
    }
    if let Some(program) = best_program(dir, top, &programs) {
        out.push(dir.join(program));
        return;
    }
    // A setup program without an uninstaller: the game is still to be installed.
    let starts = |word: &str| {
        programs
            .iter()
            .any(|p| p.to_ascii_lowercase().starts_with(word))
    };
    if (starts("setup") || starts("install")) && !starts("unins") {
        return;
    }
    if depth < INSTALLED_DEPTH {
        folders.sort();
        for folder in folders {
            installed(&folder, top, depth + 1, out);
        }
    }
}

/// Of several programs in one game's folder, leave out launchers beside the game and
/// the 32-bit twin of a 64-bit one.
fn without_twins(programs: Vec<PathBuf>) -> Vec<PathBuf> {
    let launcher =
        |p: &Path| letters(&p.file_name().unwrap_or_default().to_string_lossy()).contains("launch");
    let all_launch = programs.iter().all(|p| launcher(p));
    let twin = |p: &Path| {
        let path = p.to_string_lossy();
        path.contains("32") && programs.contains(&PathBuf::from(path.replace("32", "64")))
    };
    programs
        .iter()
        .filter(|p| (all_launch || !launcher(p)) && !twin(p))
        .cloned()
        .collect()
}

/// Names for the games found in one folder: the folder's own, and what tells several
/// of them apart.
fn installed_names(top: &Path, programs: &[PathBuf]) -> Vec<String> {
    let name = top.file_name().unwrap_or_default().to_string_lossy();
    let parts: Vec<Vec<String>> = programs
        .iter()
        .map(|p| {
            p.parent()
                .and_then(|dir| dir.strip_prefix(top).ok())
                .into_iter()
                .flat_map(Path::components)
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .collect();
    let same = (0..INSTALLED_DEPTH)
        .take_while(|&i| {
            parts
                .iter()
                .all(|p| p.get(i).is_some() && p.get(i) == parts[0].get(i))
        })
        .count();
    parts
        .iter()
        .map(|p| match p.get(same) {
            Some(part) if programs.len() > 1 => format!("{name} · {part}"),
            _ => name.clone().into_owned(),
        })
        .collect()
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
        let folder = marquee_platform::canonicalize(folder)?;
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
            && !cfg!(windows)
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
        let mut named = BTreeMap::new();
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
                if cfg!(windows) {
                    for (program, name) in installed_in(&download) {
                        let dir = program.parent().unwrap_or(&download).to_path_buf();
                        named.insert(program.clone(), name);
                        found.push((dir, Folder::Windows(program)));
                    }
                } else {
                    classify(&download, 1, &mut found);
                }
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
                    let mut name = named.remove(&program).unwrap_or_else(|| title(&program));
                    let mut slug = crate::windows::slug(&name).unwrap_or_default();
                    // Another version of a listed game: name it after its folder.
                    if slug.is_empty() || taken.contains(&slug) {
                        if !cfg!(windows) {
                            name = folder_name(&program).unwrap_or(name);
                        }
                        // The file needs plain letters; the name shown may have none.
                        slug = crate::windows::slug(&name).unwrap_or_else(|_| "game".into());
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
        if cfg!(windows) {
            return self.add_installed_game(slug, name, program);
        }
        let home = marquee_platform::home_dir();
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

    /// Windows runs its own games: no Proton, and saves are where the game keeps them.
    fn add_installed_game(&self, slug: &str, name: &str, program: &Path) -> Result<()> {
        let games = self.ensure_windows_root()?;
        let game = crate::windows::Game {
            schema: 1,
            name: name.to_owned(),
            exe: program.to_path_buf(),
            args: Vec::new(),
            prefix: program.parent().unwrap_or(program).to_path_buf(),
            proton: crate::windows::NATIVE.to_owned(),
            env: BTreeMap::new(),
            post_exit: None,
            tried: Vec::new(),
        };
        crate::windows::write_new(&games, slug, &game).map(|_| ())
    }

    /// Give the programs of one folder their library entries. Returns their names and
    /// whether all of them were there before.
    pub(crate) fn add_programs(
        &self,
        programs: Vec<(PathBuf, String)>,
        name: Option<&str>,
    ) -> Result<(Vec<String>, bool)> {
        let games = self.ensure_windows_root()?;
        let existing: Vec<crate::windows::Game> = fs::read_dir(&games)?
            .flatten()
            .filter_map(|e| crate::windows::read(&e.path()).ok())
            .collect();
        let mut watch = self.read_watch()?;
        let (mut names, mut known) = (Vec::new(), true);
        let one = programs.len() == 1;
        for (program, found) in programs {
            if let Some(game) = existing.iter().find(|g| g.exe.parent() == program.parent()) {
                names.push(game.name.clone());
                continue;
            }
            known = false;
            let name = name.filter(|_| one).map_or(found, str::to_owned);
            let base = crate::windows::slug(&name).unwrap_or_else(|_| "game".into());
            let slug = (1..)
                .map(|n| match n {
                    1 => base.clone(),
                    n => format!("{base}-{n}"),
                })
                .find(|slug| !games.join(format!("{slug}.mqwin")).exists())
                .unwrap_or(base);
            self.add_installed_game(&slug, &name, &program)?;
            watch.seen.insert(program);
            names.push(name);
        }
        self.write_watch(&watch)?;
        Ok((names, known))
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
    fn installed_games_are_found_where_they_are() {
        let temp = tempfile::tempdir().unwrap();
        let at = |p: &str| temp.path().join(p);
        let find = |top: &str| {
            let mut out = Vec::new();
            installed(&at(top), &at(top), 1, &mut out);
            let out = without_twins(out);
            let names = installed_names(&at(top), &out);
            out.iter()
                .map(|p| {
                    p.strip_prefix(temp.path())
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/")
                })
                .zip(names)
                .collect::<Vec<_>>()
        };
        let one = |program: &str, name: &str| vec![(program.to_string(), name.to_string())];
        // The game, not its patch, settings or launcher.
        for file in [
            "Moon.exe",
            "Moon English Patch.exe",
            "setting.exe",
            "launcher.exe",
            "Asset Decrypter.exe",
        ] {
            put(&at("Moon").join(file));
        }
        assert_eq!(find("Moon"), one("Moon/Moon.exe", "Moon"));
        // Only an uninstaller on top: the program is further down, past the runtimes.
        put(&at("Space Six/unins000.exe"));
        put(&at("Space Six/_CommonRedist/vc.exe"));
        put(&at("Space Six/Base/Binaries/Win64/SpaceSix.exe"));
        assert_eq!(
            find("Space Six"),
            one("Space Six/Base/Binaries/Win64/SpaceSix.exe", "Space Six")
        );
        // Still to be installed, or no game at all.
        put(&at("Repack/setup.exe"));
        put(&at("Repack/bonus/viewer.exe"));
        put(&at("Notes/readme.txt"));
        assert!(find("Repack").is_empty() && find("Notes").is_empty());
        // A launcher beside the game, and the same program twice.
        put(&at("Sun/LaunchPad/LaunchPad.exe"));
        put(&at("Sun/bin32/sun.exe"));
        put(&at("Sun/bin64/sun.exe"));
        assert_eq!(find("Sun"), one("Sun/bin64/sun.exe", "Sun"));
        // Several games in one folder.
        put(&at("月/games/一/a.exe"));
        put(&at("月/games/二/b.exe"));
        assert_eq!(
            find("月"),
            [
                ("月/games/一/a.exe".into(), "月 · 一".into()),
                ("月/games/二/b.exe".into(), "月 · 二".into())
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_game_named_in_japanese_is_listed_and_startable() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("library")), true).unwrap();
        let games = temp.path().join("games");
        for name in ["月の歌", "星の歌"] {
            put(&games.join(name).join("start.exe"));
        }
        core.watch_downloads(&games, true).unwrap();
        assert_eq!(
            core.discover_settled(false, Duration::ZERO)
                .unwrap()
                .windows
                .len(),
            2
        );
        core.scan(None, None).unwrap();
        let seen = core.snapshot().unwrap();
        let mut titles: Vec<_> = seen.editions.iter().map(|e| e.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["星の歌", "月の歌"]);
        assert!(seen.media.iter().all(|m| m.available));
        // Found once; and a disk that is not connected says so.
        assert!(core
            .discover_settled(false, Duration::ZERO)
            .unwrap()
            .is_empty());
        fs::rename(&games, temp.path().join("away")).unwrap();
        let media = core.snapshot().unwrap().media;
        assert!(media
            .iter()
            .all(|m| !m.available && m.skip_reason.as_ref().unwrap().contains("Connect its disk")));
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
