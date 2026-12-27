use crate::db::Db;
use crate::error::{AppError, Result};
use crate::model::{BiosState, Runner, RunnerKind};
use serde_json::json;
use std::path::{Path, PathBuf};

const FAKE_RUNNER_ID: &str = "runner.fake";
/// The PCSX2 runner as registered by the catalogue.
const PCSX2_RUNNER_ID: &str = "runner.pcsx2.marquee";
/// Row id used before PCSX2 moved into the catalogue.
const LEGACY_PCSX2_ID: &str = "runner.pcsx2.unpacked";

pub fn refresh(db: &Db, allow_fake: bool) -> Result<Vec<Runner>> {
    if allow_fake {
        db.upsert_runner(
            FAKE_RUNNER_ID,
            RunnerKind::Fake.as_str(),
            "Test runner",
            &fake_command(),
            BiosState::LaunchTested,
            None,
            "test",
        )?;
    }
    // Marquee owns its emulators, all registered from the catalogue. Rows left by
    // older versions (host Flatpak/system/AppImage copies, the pre-catalogue PCSX2)
    // are kept only because past sessions reference them; make them unusable.
    for row in db.list_runners()? {
        let stale = matches!(row.source.as_str(), "flatpak" | "native" | "appimage")
            || row.id == LEGACY_PCSX2_ID;
        if stale && row.command_json != "[]" {
            db.upsert_runner(
                &row.id,
                &row.kind.clone(),
                &row.display_name,
                &[],
                BiosState::Unverified,
                Some("Replaced: Marquee manages its own emulators"),
                &row.source,
            )?;
        }
    }
    snapshot(db)
}

pub fn snapshot(db: &Db) -> Result<Vec<Runner>> {
    db.list_runners()?
        .into_iter()
        .map(|row| {
            let command: Vec<String> = serde_json::from_str(&row.command_json).unwrap_or_default();
            let kind = RunnerKind::parse(&row.kind);
            let available = command_available(&command);
            let def = emulator_for_runner(&row.id);
            Ok(Runner {
                titles: def.as_ref().map(|d| d.titles.clone()).unwrap_or_default(),
                keyboard: def.and_then(|d| d.keyboard),
                systems: compatible_systems(&row.id, &kind),
                id: row.id,
                kind,
                display_name: row.display_name,
                command,
                bios_state: BiosState::parse(&row.bios_state),
                bios_hint: row.bios_hint,
                source: row.source,
                available,
            })
        })
        .collect()
}

pub fn pick_default(runners: &[Runner]) -> Option<&Runner> {
    runners
        .iter()
        .find(|r| r.id == PCSX2_RUNNER_ID && r.available)
        .or_else(|| {
            runners
                .iter()
                .find(|r| r.kind == RunnerKind::Pcsx2 && r.available)
        })
        .or_else(|| {
            runners
                .iter()
                .find(|r| r.kind == RunnerKind::Duckstation && r.available)
        })
        .or_else(|| {
            runners
                .iter()
                .find(|r| r.kind == RunnerKind::Fake && r.available)
        })
}

/// Preferred runner for a system: emulator kind first, then the fake test runner
/// so an explicit `--allow-fake` launch still works in tests.
pub fn preferred_kind(system: &str) -> RunnerKind {
    match system {
        crate::model::SYSTEM_PS1 => RunnerKind::Duckstation,
        _ => RunnerKind::Pcsx2,
    }
}

/// The catalogue emulator that runs a generic (cartridge) system, as a runner id.
pub fn emulator_runner_for(system: &str) -> Option<String> {
    crate::catalog::by_id(system)
        .ok()
        .and_then(|d| d.emulator)
        .map(|id| crate::emulators::runner_id(&id))
}

/// Compatibility comes from reviewed system descriptors, never executable names.
pub fn compatible(runner: &Runner, system: &str) -> bool {
    if let Ok(desc) = crate::catalog::by_id(system) {
        if let Some(default) = desc.emulator {
            return runner.kind == RunnerKind::Emulator
                && std::iter::once(default)
                    .chain(desc.alternative_emulators)
                    .any(|id| runner.id == crate::emulators::runner_id(&id));
        }
        return runner.kind == preferred_kind(system) || runner.kind == RunnerKind::Fake;
    }
    false
}

fn compatible_systems(id: &str, kind: &RunnerKind) -> Vec<String> {
    crate::catalog::all()
        .unwrap_or_default()
        .into_iter()
        .filter(|d| {
            if let Some(default) = &d.emulator {
                *kind == RunnerKind::Emulator
                    && std::iter::once(default)
                        .chain(d.alternative_emulators.iter())
                        .any(|e| id == crate::emulators::runner_id(e))
            } else {
                *kind == preferred_kind(&d.id) || *kind == RunnerKind::Fake
            }
        })
        .map(|d| d.id)
        .collect()
}

/// Whether the catalogue limits this runner to certain titles.
fn limited_to_titles(runner_id: &str) -> bool {
    emulator_for_runner(runner_id).is_some_and(|d| !d.titles.is_empty())
}

/// The installed runner made for this exact title, if there is one.
pub fn for_title<'a>(runners: &'a [Runner], system: &str, serial: &str) -> Option<&'a str> {
    runners
        .iter()
        .find(|r| {
            r.available
                && compatible(r, system)
                && emulator_for_runner(&r.id).is_some_and(|d| d.titles.iter().any(|t| t == serial))
        })
        .map(|r| r.id.as_str())
}

pub fn pick_for_system<'a>(runners: &'a [Runner], system: &str) -> Option<&'a Runner> {
    let default = emulator_runner_for(system);
    runners
        .iter()
        .find(|r| {
            r.available
                && compatible(r, system)
                && default
                    .as_ref()
                    .map_or(r.source == "marquee", |id| &r.id == id)
        })
        .or_else(|| {
            runners
                .iter()
                .find(|r| r.available && compatible(r, system) && !limited_to_titles(&r.id))
        })
}

pub fn selection_for<'a>(
    runners: &'a [Runner],
    selected: Option<&str>,
    system: &str,
) -> Option<&'a str> {
    let id = current_id(selected?);
    runners
        .iter()
        .find(|r| r.id == id && compatible(r, system))
        .map(|r| r.id.as_str())
}

/// A saved choice may still name a runner row that was renamed. It is the same
/// engine with the same saves, so follow the rename.
fn current_id(id: &str) -> &str {
    if id == LEGACY_PCSX2_ID {
        PCSX2_RUNNER_ID
    } else {
        id
    }
}

/// Explicit selections never fall back to a different engine with different saves.
pub fn resolve<'a>(
    runners: &'a [Runner],
    system: &str,
    profile: Option<&str>,
    selected: Option<&str>,
) -> Result<&'a Runner> {
    if let Some(id) = profile.or(selected).map(current_id) {
        let runner = runners.iter().find(|r| r.id == id && compatible(r, system))
            .ok_or_else(|| AppError::new("RUNNER_MISSING", "The selected emulator is unavailable or incompatible. Choose another emulator."))?;
        require_launchable(runner)?;
        return Ok(runner);
    }
    pick_for_system(runners, system).ok_or_else(|| {
        AppError::new(
            "RUNNER_MISSING",
            format!("No compatible emulator is installed for {system}"),
        )
    })
}

pub fn uses_marquee_prefix(runner: &Runner) -> bool {
    runner.source == "marquee"
}

/// `fullscreen` is the user's display mode: games open in a window unless it is set.
pub fn launch_argv(
    runner: &Runner,
    img: &Path,
    extra: &[String],
    fullscreen: bool,
) -> Result<Vec<String>> {
    if runner.command.is_empty() {
        return Err(AppError::new("RUNNER_MISSING", "runner command is empty"));
    }
    let mut argv = runner.command.clone();
    if runner.kind == RunnerKind::Fake {
        return Ok(argv);
    }
    if runner.kind == RunnerKind::Emulator {
        // The emulator's own catalogue entry says how to start a game; `{rom}`
        // is replaced by the image path as one argument (no shell involved).
        let def = emulator_for_runner(&runner.id);
        if let Some(d) = &def {
            crate::emulators::validate_managed_args(&d.id, extra)?;
        }
        let template = def
            .as_ref()
            .map(|d| d.launch.clone())
            .unwrap_or_else(|| vec!["{rom}".into()]);
        argv.extend(extra.iter().cloned());
        if let Some(d) = &def {
            let mode = if fullscreen {
                &d.fullscreen_args
            } else {
                &d.windowed_args
            };
            argv.extend(mode.iter().cloned());
        }
        let rom = img.to_string_lossy();
        // The game's own folder name: the title ID of an installed game.
        let folder = img
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        argv.extend(
            template
                .iter()
                .map(|a| a.replace("{rom}", &rom).replace("{folder}", &folder)),
        );
        return Ok(argv);
    }
    if runner.kind == RunnerKind::Pcsx2 {
        // Hide the main library window while keeping the game's render window.
        argv.extend(["-batch".into(), screen_flag(fullscreen), "-nogui".into()]);
        argv.extend(extra.iter().cloned());
        argv.push("--".into());
    } else {
        // Batch exits on game shutdown; nogui hides the main library window.
        argv.extend(["-batch".into(), screen_flag(fullscreen), "-nogui".into()]);
        argv.extend(extra.iter().cloned());
    }
    argv.push(img.to_string_lossy().into_owned());
    Ok(argv)
}

fn screen_flag(fullscreen: bool) -> String {
    if fullscreen {
        "-fullscreen"
    } else {
        "-nofullscreen"
    }
    .into()
}

pub(crate) fn emulator_for_runner(runner_id: &str) -> Option<crate::emulators::EmulatorDef> {
    crate::emulators::catalogue()
        .ok()?
        .into_iter()
        .find(|d| crate::emulators::runner_id(&d.id) == runner_id)
}

pub fn require_launchable(runner: &Runner) -> Result<()> {
    if !runner.available {
        return Err(AppError::new(
            "RUNNER_MISSING",
            format!("{} is not installed", runner.display_name),
        )
        .with_context(json!({ "runner_id": runner.id })));
    }
    // Unverified must not block an explicit launch; only a confirmed-empty BIOS
    // directory (Missing) does.
    if runner.kind.needs_bios() && runner.bios_state == BiosState::Missing {
        return Err(AppError::new(
            "SETUP_MISSING",
            format!("{} BIOS files are not present.", runner.display_name),
        )
        .with_context(json!({
            "runner_id": runner.id,
            "hint": runner.bios_hint,
        })));
    }
    Ok(())
}

pub fn mark_launch_tested(db: &Db, runner_id: &str) -> Result<()> {
    db.set_bios_state(runner_id, BiosState::LaunchTested)
}

fn command_available(command: &[String]) -> bool {
    let Some(bin) = command.first() else {
        return false;
    };
    let exists = |bin: &str| executable(Path::new(bin)) || which(bin).is_some();
    if !exists(bin) {
        return false;
    }
    // Managed commands start with env plus XDG assignments. Checking only env
    // would incorrectly report a deleted emulator executable as available.
    if Path::new(bin).file_name().is_some_and(|name| name == "env") {
        return command
            .iter()
            .skip(1)
            .find(|arg| {
                !arg.split_once('=').is_some_and(|(key, _)| {
                    !key.is_empty()
                        && key.bytes().enumerate().all(|(i, b)| {
                            b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit()
                        })
                })
            })
            .is_some_and(|program| exists(program));
    }
    true
}

pub(crate) fn executable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && marquee_platform::is_executable(path, &m))
}

pub(crate) fn which(bin: &str) -> Option<PathBuf> {
    // Windows leaves the ending of a program's name out when it is typed.
    let endings: &[&str] = if cfg!(windows) {
        &["", ".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            endings
                .iter()
                .map(|ending| dir.join(format!("{bin}{ending}")))
                .find(|candidate| executable(candidate))
        })
    })
}

/// The program that opens a web address, or a folder, the way this user prefers.
pub(crate) fn opener(folder: bool) -> Option<(PathBuf, &'static [&'static str])> {
    if !cfg!(windows) {
        return Some((which("xdg-open")?, &[]));
    }
    // Explorer opens folders, but takes some web addresses for something else.
    match folder {
        true => Some((which("explorer")?, &[])),
        false => Some((which("rundll32")?, &["url.dll,FileProtocolHandler"])),
    }
}

/// A program that does nothing for some seconds.
pub(crate) fn sleep(seconds: u32) -> Vec<String> {
    if cfg!(windows) {
        // Its first packet goes out at once.
        let count = (seconds + 1).to_string();
        return ["ping", "-n", &count, "127.0.0.1"].map(String::from).into();
    }
    vec!["/bin/sleep".into(), seconds.to_string()]
}

fn fake_command() -> Vec<String> {
    sleep(1)
}

pub fn open_setup(db: &Db, runner_id: &str, xdg_config: Option<&Path>) -> Result<()> {
    let runners = snapshot(db)?;
    let runner = runners.iter().find(|r| r.id == runner_id).ok_or_else(|| {
        AppError::new("RUNNER_MISSING", "PCSX2 is not installed. See docs/PS2.md.")
    })?;
    if !runner.available || runner.command.is_empty() {
        return Err(AppError::new(
            "RUNNER_MISSING",
            format!("{} is not installed", runner.display_name),
        ));
    }
    let (bin, args) = runner
        .command
        .split_first()
        .ok_or_else(|| AppError::new("RUNNER_MISSING", "runner command is empty"))?;
    let mut cmd = std::process::Command::new(bin);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if uses_marquee_prefix(runner) {
        if let Some(home) = xdg_config {
            cmd.env("XDG_CONFIG_HOME", home);
        }
    }
    cmd.spawn().map_err(|err| {
        AppError::new("SPAWN_FAILED", err.to_string())
            .with_context(json!({ "argv": runner.command }))
    })?;
    Ok(())
}

#[cfg(test)]
mod rename_tests {
    #[test]
    fn keys_come_from_the_runner_catalogue_entry() {
        let keys = |id: &str| {
            super::emulator_for_runner(&crate::emulators::runner_id(id)).and_then(|d| d.keyboard)
        };
        assert!(keys("kytyps5").is_some_and(|k| k.contains("J Cross")));
        assert!(keys("pcsx2").is_some_and(|k| k.contains("K Cross")));
        assert_eq!(
            super::emulator_for_runner(&crate::emulators::runner_id("kyty-demons-souls"))
                .map(|d| d.titles),
            Some(vec!["PPSA01342".to_owned(), "PPSA01341".to_owned()])
        );
        // Nothing is claimed for an emulator whose keys are not recorded.
        assert!(keys("mesen").is_none());
    }

    use super::*;

    #[test]
    fn a_saved_choice_follows_the_renamed_pcsx2_runner() {
        assert_eq!(current_id(LEGACY_PCSX2_ID), PCSX2_RUNNER_ID);
        assert_eq!(current_id("runner.pcsx2.flatpak"), "runner.pcsx2.flatpak");
    }
}

#[cfg(test)]
mod title_runner_tests {
    use super::*;

    fn runner(id: &str) -> Runner {
        Runner {
            titles: Vec::new(),
            keyboard: None,
            id: crate::emulators::runner_id(id),
            kind: RunnerKind::Emulator,
            display_name: id.into(),
            command: vec!["/x".into()],
            bios_state: crate::model::BiosState::Unverified,
            bios_hint: None,
            source: "marquee".into(),
            available: true,
            systems: vec!["ps4".into()],
        }
    }

    /// A runner made for certain games is only ever chosen when its system
    /// accepts it, so a missing line there silently leaves it unused.
    #[test]
    fn every_title_runner_is_accepted_by_its_systems() {
        let catalogue = crate::emulators::catalogue().unwrap();
        for def in catalogue.iter().filter(|d| !d.titles.is_empty()) {
            for system in &def.systems {
                let mut candidate = runner(&def.id);
                candidate.systems = vec![system.clone()];
                assert!(
                    compatible(&candidate, system),
                    "{} is not listed for {system}",
                    def.id
                );
                for title in &def.titles {
                    assert_eq!(
                        for_title(std::slice::from_ref(&candidate), system, title),
                        Some(candidate.id.as_str())
                    );
                }
            }
        }
    }

    #[test]
    fn a_title_runner_serves_only_its_titles() {
        let both = [runner("order1886"), runner("shadps4")];
        let order = crate::emulators::runner_id("order1886");
        assert_eq!(for_title(&both, "ps4", "CUSA00076"), Some(order.as_str()));
        assert_eq!(for_title(&both, "ps4", "CUSA03745"), None);
        let default = pick_for_system(&both, "ps4").unwrap();
        assert_eq!(default.id, crate::emulators::runner_id("shadps4"));
        // Without the general emulator, other games do not fall to the port.
        assert!(pick_for_system(&both[..1], "ps4").is_none());
    }
}
