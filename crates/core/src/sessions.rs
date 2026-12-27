use crate::db::{now_rfc3339, Db, SessionRow};
use crate::error::{path_display, AppError, Result};
use crate::library;
use crate::model::{RunnerKind, Session, SessionState};
use crate::runners;
use serde_json::json;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub trait EventSink: Send + Sync {
    fn emit(&self, event: crate::model::CoreEvent);
}

pub fn list(db: &Db) -> Result<Vec<Session>> {
    db.list_sessions()?
        .into_iter()
        .map(row_to_session)
        .collect()
}

pub(crate) fn row_to_session(row: SessionRow) -> Result<Session> {
    Ok(Session {
        id: row.id,
        edition_id: row.edition_id,
        runner_id: row.runner_id,
        started_at: row.started_at,
        ended_at: row.ended_at,
        duration_seconds: row.duration_seconds,
        exit_code: row.exit_code,
        state: match row.state.as_str() {
            "running" => SessionState::Running,
            "failed" => SessionState::Failed,
            _ => SessionState::Ended,
        },
        error: row.error,
        port_id: None,
        mode: if row.mode.is_empty() {
            "local".into()
        } else {
            row.mode
        },
    })
}

/// A game's command, with its emulator's settings in place.
pub(crate) struct Prepared {
    pub runner: crate::Runner,
    pub argv: Vec<String>,
    pub xdg_config: Option<std::path::PathBuf>,
    pub system: String,
    pub game_file: std::path::PathBuf,
}

/// The emulator this game starts with.
pub(crate) fn runner_for(
    db: &Db,
    edition_id: &str,
    system: &str,
    media: &crate::model::MediaFile,
) -> Result<crate::Runner> {
    let runners = runners::snapshot(db)?;
    resolve_runner(
        &runners,
        system,
        db.profile_runner(edition_id)?.as_deref(),
        media.serial.as_deref(),
        db.get_setting(&format!("selected_runner.{system}"))?
            .as_deref(),
        db.get_setting("selected_runner_id")?.as_deref(),
    )
    .cloned()
}

/// The library already has the runners, profiles and settings in its snapshot.
/// Resolve those with the same precedence and availability checks as a launch.
pub(crate) fn resolve_runner<'a>(
    runners: &'a [crate::Runner],
    system: &str,
    profile: Option<&str>,
    serial: Option<&str>,
    selected: Option<&str>,
    legacy: Option<&str>,
) -> Result<&'a crate::Runner> {
    let selected = serial
        .and_then(|serial| runners::for_title(runners, system, serial))
        .or(selected)
        .or_else(|| {
            runners::selection_for(runners, legacy, system)
                .filter(|id| runners.iter().any(|r| r.id == *id && r.available))
        });
    let runner = runners::resolve(runners, system, profile, selected)?;
    runners::require_launchable(runner)?;
    Ok(runner)
}

/// Everything before the start, for a game on this screen and one that is streamed.
pub(crate) fn prepare(
    db: &Db,
    edition_id: &str,
    extra_args: &[String],
    fullscreen: bool,
    xdg_config: Option<&Path>,
    data_dir: Option<&Path>,
) -> Result<Prepared> {
    let edition = db
        .edition_by_id(edition_id)?
        .ok_or_else(|| AppError::new("MEDIA_MISSING", "title is not in the library"))?;
    let system = edition.system.clone();
    let media = library::find_media_for_edition(db, edition_id)?
        .ok_or_else(|| AppError::new("MEDIA_MISSING", "no disc is attached to this title"))?;
    if !media.available {
        return Err(AppError::new(
            "MEDIA_MISSING",
            media
                .skip_reason
                .clone()
                .unwrap_or_else(|| format!("disc file is missing: {}", path_display(&media.path))),
        )
        .with_context(json!({ "path": path_display(&media.path) })));
    }
    // A `.bin` track is never ingested on its own — it belongs to a `.cue`
    // pair, and the `.cue` is the entry that imports and launches. So any row
    // carrying a skip reason here is genuinely unsupported.
    if media.skip_reason.is_some() {
        return Err(AppError::new(
            "MEDIA_MISSING",
            media
                .skip_reason
                .clone()
                .unwrap_or_else(|| "This media cannot be launched".into()),
        ));
    }
    if system == "xbox360" {
        let identity = marquee_media::xbox360::inspect(&media.path)?;
        if media.serial.as_deref() != Some(identity.title_id.as_str()) {
            return Err(AppError::new(
                "MEDIA_CHANGED",
                "Xbox 360 disc identity changed. Rescan before launching.",
            ));
        }
    }
    let runner = runner_for(db, edition_id, &system, &media)?;
    // A multi-disc game starts from its playlist, whichever disc was asked for.
    let mut image = media.path.clone();
    let mut disc_set = false;
    if runner.kind == RunnerKind::Duckstation {
        if let Some(data_dir) = data_dir {
            if let Some(discs) = crate::library::disc_set(db, edition_id)? {
                image = crate::discs::write_playlist(data_dir, &discs)?;
                disc_set = true;
            }
        }
    }
    let mut argv = if cfg!(windows) && system == "windows" {
        let game = crate::windows::read(&image)?;
        let program = game.exe.to_string_lossy().into_owned();
        [vec![program], game.args, extra_args.to_vec()].concat()
    } else {
        runners::launch_argv(&runner, &image, extra_args, fullscreen)?
    };
    // Both shadPS4 builds Marquee sets up share one data folder.
    if system == "ps4" && runner.source == "marquee" && runner.id.contains("shadps4") {
        if let (Some(data), Some(serial)) = (data_dir, media.serial.as_deref()) {
            let ignore_update = crate::game_version::prepare(
                db,
                edition_id,
                &media.path,
                serial,
                &data.join("shadps4/xdg-data/shadPS4"),
                &data.join("shadps4/versions"),
            )?;
            if ignore_update {
                argv.insert(
                    runner.command.len(),
                    crate::game_version::IGNORE_UPDATE_ARG.into(),
                );
            }
        }
    }
    let isolate = runners::uses_marquee_prefix(&runner);
    // Pair the game with a BIOS of its own region. Best effort: no match,
    // no settings file yet, or any error simply leaves PCSX2's own choice.
    if isolate && runner.kind == RunnerKind::Pcsx2 {
        if let Some(home) = xdg_config {
            let _ = crate::bios::select_for_pcsx2(home, media.region.as_deref());
        }
    }
    // Marquee's DuckStation carries its own XDG_CONFIG_HOME in the command
    // (`env XDG_CONFIG_HOME=… <program>`); skip its first-run wizard there.
    if runner.kind == RunnerKind::Duckstation && runner.source == "marquee" {
        if let Some(home) = runner
            .command
            .iter()
            .find_map(|a| a.strip_prefix("XDG_CONFIG_HOME="))
        {
            let _ = crate::profiles::prepare(Path::new(home));
            if disc_set {
                let _ = crate::bios::duckstation_disc_controls(Path::new(home));
            }
        }
    }
    // Generic catalogue emulators: write the entry's seed files (first-run
    // wizard suppression) into the config folder the command points at.
    if runner.kind == RunnerKind::Emulator && runner.source == "marquee" {
        let home = runner
            .command
            .iter()
            .find_map(|a| a.strip_prefix("XDG_CONFIG_HOME="));
        if let (Some(home), Some(def)) = (home, runners::emulator_for_runner(&runner.id)) {
            crate::emulators::seed_config(&def, Path::new(home));
        }
    }
    Ok(Prepared {
        argv,
        xdg_config: xdg_config.filter(|_| isolate).map(Path::to_path_buf),
        system,
        game_file: media.path.clone(),
        runner,
    })
}

pub fn launch(
    db: Arc<Mutex<Db>>,
    edition_id: &str,
    extra_args: &[String],
    sink: Arc<dyn EventSink>,
    xdg_config: Option<std::path::PathBuf>,
    data_dir: Option<&Path>,
    lease: Arc<crate::instance::InstanceLock>,
) -> Result<Session> {
    let (session, prepared) = {
        let db = db.lock().unwrap_or_else(|e| e.into_inner());
        if db.running_session()?.is_some() || crate::port_sessions::has_running(&db.conn)? {
            return Err(AppError::new("LAUNCH_BUSY", "a game is already running"));
        }
        // MARQUEE_DISPLAY_MODE overrides the saved mode for one launch (play checks).
        let mode = std::env::var("MARQUEE_DISPLAY_MODE")
            .ok()
            .or(db.get_setting("display_mode")?);
        let prepared = prepare(
            &db,
            edition_id,
            extra_args,
            mode.as_deref() == Some("fullscreen"),
            xdg_config.as_deref(),
            data_dir,
        )?;
        let session_id = Uuid::new_v4().to_string();
        let started = now_rfc3339();
        db.insert_session(
            &session_id,
            edition_id,
            &prepared.runner.id,
            &started,
            "running",
        )?;
        let session = Session {
            id: session_id,
            edition_id: edition_id.to_string(),
            runner_id: prepared.runner.id.clone(),
            started_at: started,
            ended_at: None,
            duration_seconds: None,
            exit_code: None,
            state: SessionState::Running,
            error: None,
            port_id: None,
            mode: "local".into(),
        };
        (session, prepared)
    };
    let Prepared {
        runner,
        argv,
        xdg_config,
        system,
        game_file,
    } = prepared;
    let runner_kind = runner.kind;

    sink.emit(crate::model::CoreEvent::SessionStarted {
        session: session.clone(),
    });

    // Windows and Ren'Py games have no window of their own to report a failed
    // start in, so keep what the last launch printed. The experimental PS5
    // runner's output is the only record of why it stuttered or stopped.
    let log = data_dir
        .filter(|_| matches!(system.as_str(), "windows" | "renpy" | "ps5"))
        .map(|data| data.join("logs/launch").join(format!("{edition_id}.log")));
    let child = spawn(&argv, xdg_config.as_deref(), log.as_deref()).map_err(rights);
    match child {
        Ok(mut child) => {
            let identity = ProcessIdentity::read(child.id());
            if let Some(ref identity) = identity {
                let bind = db
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .bind_process(&session.id, &serde_json::to_string(identity)?);
                if let Err(err) = bind {
                    let _ = child.kill();
                    let _ = child.wait();
                    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
                    guard.complete_session(
                        &session.id,
                        0,
                        None,
                        "failed",
                        Some(&err.to_string()),
                        false,
                    )?;
                    if let Some(row) = guard.session_by_id(&session.id)? {
                        sink.emit(crate::model::CoreEvent::SessionFailed {
                            session: row_to_session(row)?,
                        });
                    }
                    return Err(err);
                }
            }

            let db = Arc::clone(&db);
            let sink = Arc::clone(&sink);
            let session_id = session.id.clone();
            let edition_id = session.edition_id.clone();
            let runner_id = session.runner_id.clone();
            let windows_game =
                (!cfg!(windows) && system == "windows" && runner_kind == RunnerKind::Emulator)
                    .then(|| data_dir.map(|d| (d.join("windows"), game_file.clone())))
                    .flatten();
            thread::spawn(move || {
                wait_and_finish(
                    db,
                    sink,
                    session_id,
                    edition_id,
                    runner_id,
                    runner_kind,
                    child,
                    identity,
                    lease,
                    log,
                    windows_game,
                );
            });
            Ok(session)
        }
        Err(err) => {
            let dbg = db.lock().unwrap_or_else(|e| e.into_inner());
            let ended = now_rfc3339();
            dbg.finish_session(
                &session.id,
                &ended,
                0,
                None,
                "failed",
                Some(&err.to_string()),
            )?;
            let mut failed = session.clone();
            failed.ended_at = Some(ended);
            failed.duration_seconds = Some(0);
            failed.state = SessionState::Failed;
            failed.error = Some(err.to_string());
            sink.emit(crate::model::CoreEvent::SessionFailed {
                session: failed.clone(),
            });
            Err(AppError::new("SPAWN_FAILED", err.to_string())
                .with_context(json!({ "argv": argv })))
        }
    }
}

/// A failure message with the last line the game printed and where the rest is.
pub(crate) fn with_log(error: &str, log: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let mut tail = Vec::new();
    if let Ok(mut file) = std::fs::File::open(log) {
        let length = file.metadata().map(|m| m.len()).unwrap_or(0);
        let _ = file.seek(SeekFrom::Start(length.saturating_sub(4096)));
        let _ = file.take(4096).read_to_end(&mut tail);
    }
    let tail = String::from_utf8_lossy(&tail);
    match tail.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
        Some(line) => {
            let line: String = line.chars().take(200).collect();
            format!("{error}: {line} (full log: {})", log.display())
        }
        None => error.to_string(),
    }
}

/// Where a launch's output goes; nowhere when the file cannot be made.
fn output(log: Option<&Path>) -> (Stdio, Stdio) {
    let opened = log.and_then(|log| {
        std::fs::create_dir_all(log.parent()?).ok()?;
        let out = std::fs::File::create(log).ok()?;
        let err = out.try_clone().ok()?;
        Some((Stdio::from(out), Stdio::from(err)))
    });
    opened.unwrap_or_else(|| (Stdio::null(), Stdio::null()))
}

/// Windows says this in its own language, and not what to do about it.
fn rights(error: std::io::Error) -> std::io::Error {
    const ELEVATION_REQUIRED: i32 = 740;
    if cfg!(windows) && error.raw_os_error() == Some(ELEVATION_REQUIRED) {
        return std::io::Error::other(
            "This game asks for administrator rights, which Marquee does not give. Start it from its folder.",
        );
    }
    error
}

fn spawn(
    argv: &[String],
    xdg_config: Option<&Path>,
    log: Option<&Path>,
) -> std::io::Result<std::process::Child> {
    let argv = with_launch_prefix(argv);
    let (bin, args) = argv
        .split_first()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "empty argv"))?;
    let mut cmd = Command::new(bin);
    let (stdout, stderr) = output(log);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    // Its own process group, so Stop also reaches wrapper children (Wine, flatpak).
    marquee_platform::own_group(&mut cmd);
    if let Some(home) = xdg_config {
        cmd.env("XDG_CONFIG_HOME", home);
    }
    // A Windows game looks for its files where it is started.
    if let Some(folder) = Path::new(bin)
        .parent()
        .filter(|p| cfg!(windows) && p.is_dir())
    {
        cmd.current_dir(folder);
    }
    cmd.spawn()
}

// Process bookkeeping (identity + lease) legitimately needs this many inputs.
#[allow(clippy::too_many_arguments)]
fn wait_and_finish(
    db: Arc<Mutex<Db>>,
    sink: Arc<dyn EventSink>,
    session_id: String,
    _edition_id: String,
    _runner_id: String,
    runner_kind: RunnerKind,
    child: std::process::Child,
    identity: Option<ProcessIdentity>,
    _lease: Arc<crate::instance::InstanceLock>,
    log: Option<std::path::PathBuf>,
    windows_game: Option<(std::path::PathBuf, std::path::PathBuf)>,
) {
    let watched = watch_child(
        child,
        identity.as_ref(),
        runner_kind != RunnerKind::Fake,
        |seconds| {
            let _ = db
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .checkpoint_session(&session_id, seconds);
        },
    );
    let duration = watched.duration;
    let exit_code = watched.exit_code;
    let state = watched.state;
    let error = match (&log, watched.error) {
        (Some(log), Some(error)) if state == "failed" => Some(with_log(&error, log)),
        (_, error) => error,
    };

    {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        // A Windows game that has never run and did not start gets another Proton.
        let error = match windows_game {
            Some((windows_dir, game_file))
                if state == "failed" && duration < PROTON_RETRY_SECS && !unrecorded() =>
            {
                let never_ran = guard
                    .edition_by_id(&_edition_id)
                    .ok()
                    .flatten()
                    .is_some_and(|edition| {
                        edition.play_count == 0 && edition.playtime_seconds == 0
                    });
                match never_ran
                    .then(|| crate::windows::try_another_proton(&windows_dir, &game_file))
                {
                    Some(Ok(Some(note))) => Some(format!("{note} ({})", error.unwrap_or_default())),
                    _ => error,
                }
            }
            _ => error,
        };
        if let Err(err) = guard.complete_session(
            &session_id,
            duration,
            exit_code,
            state,
            error.as_deref(),
            state == "ended" && !unrecorded(),
        ) {
            eprintln!("could not finalize session {session_id}: {err}");
            return;
        }
        // Process exit alone does not establish that a BIOS/game booted.
        if let Ok(Some(row)) = guard.session_by_id(&session_id) {
            if let Ok(session) = row_to_session(row) {
                if state == "ended" {
                    sink.emit(crate::model::CoreEvent::SessionEnded { session });
                } else {
                    sink.emit(crate::model::CoreEvent::SessionFailed { session });
                }
            }
        }
        if unrecorded() {
            if let Err(err) = guard.delete_session(&session_id) {
                eprintln!("could not remove unrecorded session {session_id}: {err}");
            }
        }
    }
}

/// A failure later than this is treated as a crash in play, not a failed start.
const PROTON_RETRY_SECS: i64 = 60;

/// `MARQUEE_NO_HISTORY` is for automated play checks: what they run must not
/// show up as the owner's playtime, "last played" or session history.
fn unrecorded() -> bool {
    std::env::var_os("MARQUEE_NO_HISTORY").is_some_and(|v| !v.is_empty())
}

/// `MARQUEE_LAUNCH_PREFIX` (a JSON array of strings) runs the game inside another
/// program, such as a headless gamescope for play checks with screenshots.
pub(crate) fn with_launch_prefix(argv: &[String]) -> Vec<String> {
    let prefix = std::env::var("MARQUEE_LAUNCH_PREFIX")
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default();
    prefix.into_iter().chain(argv.iter().cloned()).collect()
}

/// A normal exit sooner than this after launch is a failed start, not a played session.
pub(crate) const EARLY_EXIT_SECS: i64 = 10;

pub(crate) struct WatchedExit {
    pub duration: i64,
    pub exit_code: Option<i32>,
    pub state: &'static str,
    pub error: Option<String>,
}

/// Wait for a game process, checkpointing its runtime. A clean exit before
/// `EARLY_EXIT_SECS` is a failed start when `early_failure` is set.
pub(crate) fn watch_child(
    mut child: std::process::Child,
    identity: Option<&ProcessIdentity>,
    early_failure: bool,
    mut checkpoint: impl FnMut(i64),
) -> WatchedExit {
    let pid = child.id();
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Err(err) => break Err(err),
            Ok(None) => {
                let seconds = identity
                    .map(ProcessIdentity::elapsed)
                    .unwrap_or(start.elapsed().as_secs() as i64);
                checkpoint(seconds);
                thread::sleep(Duration::from_millis(250));
            }
        }
    };
    let duration = identity
        .map(ProcessIdentity::elapsed)
        .unwrap_or(start.elapsed().as_secs() as i64);
    let (exit_code, state, error) = match status {
        Ok(st) => {
            let code = st.code();
            if st.success() && early_failure && duration < EARLY_EXIT_SECS {
                (
                    code,
                    "failed",
                    Some(format!(
                        "the program closed itself after {duration}s without a game being played"
                    )),
                )
            } else if st.success() {
                (code, "ended", None)
            } else {
                (
                    code,
                    "failed",
                    Some(format!("process exited with {code:?}")),
                )
            }
        }
        Err(err) => (None, "failed", Some(err.to_string())),
    };
    // A game the owner stopped was played, not a failed start: credit its time.
    let (state, error) = match take_stop(pid) {
        Some(Stop::Closed) => ("ended", Some("Stopped from Marquee".to_string())),
        Some(Stop::Forced) => (
            "ended",
            Some("Force-stopped from Marquee: it did not close in time".to_string()),
        ),
        None => (state, error),
    };
    WatchedExit {
        duration,
        exit_code,
        state,
        error,
    }
}

// Linux process identity includes the boot and kernel start time, so a reused PID
// can never be mistaken for the emulator. Uptime excludes suspend just like Instant.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct ProcessIdentity {
    pid: u32,
    boot: String,
    ticks: String,
    began: f64,
}
impl ProcessIdentity {
    /// Windows gives the moment a process started, which no other had with this ID.
    #[cfg(windows)]
    pub(crate) fn read(pid: u32) -> Option<Self> {
        Some(Self {
            pid,
            boot: String::new(),
            ticks: marquee_platform::process_started(pid)?.to_string(),
            began: marquee_platform::uptime()?,
        })
    }
    #[cfg(unix)]
    pub(crate) fn read(pid: u32) -> Option<Self> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let fields: Vec<_> = stat.rsplit_once(')')?.1.split_whitespace().collect();
        if fields.first() == Some(&"Z") {
            return None;
        }
        Some(Self {
            pid,
            boot: std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?,
            ticks: fields.get(19)?.to_string(),
            began: marquee_platform::uptime()?,
        })
    }
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }
    pub(crate) fn alive(&self) -> bool {
        Self::read(self.pid).is_some_and(|p| p.boot == self.boot && p.ticks == self.ticks)
    }
    pub(crate) fn elapsed(&self) -> i64 {
        marquee_platform::uptime()
            .map(|now| (now - self.began).max(0.0) as i64)
            .unwrap_or(0)
    }
}

/// STOP1: how long a game gets to close after SIGTERM before it is killed.
pub(crate) const STOP_GRACE: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Closed,
    Forced,
}

/// Stops requested for live game processes, keyed by PID, read by `watch_child`.
static STOPS: Mutex<std::collections::BTreeMap<u32, Stop>> =
    Mutex::new(std::collections::BTreeMap::new());

fn mark_stop(pid: u32, stop: Stop) {
    STOPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(pid, stop);
}

pub(crate) fn take_stop(pid: u32) -> Option<Stop> {
    STOPS.lock().unwrap_or_else(|e| e.into_inner()).remove(&pid)
}

/// Signal the game and, when it leads its own process group, everything it started.
/// A process that is not a group leader shares Marquee's group, so only it is signalled.
fn signal(identity: &ProcessIdentity, force: bool) {
    if identity.alive() {
        marquee_platform::end_process(identity.pid, force);
    }
}

/// Ask a running game to close (SIGTERM), then kill it if it is still running after
/// `grace`. `force` kills at once. Returns without waiting; the session watcher
/// records the exit.
pub(crate) fn stop_process(identity: ProcessIdentity, force: bool, grace: Duration) -> bool {
    if !identity.alive() {
        return false;
    }
    if force {
        mark_stop(identity.pid, Stop::Forced);
        signal(&identity, true);
        return true;
    }
    mark_stop(identity.pid, Stop::Closed);
    let group = Some(identity.pid).filter(|pid| marquee_platform::leads_group(*pid));
    signal(&identity, false);
    thread::spawn(move || {
        // A wrapper such as gamescope can exit while the emulator it started
        // ignores SIGTERM (xemu does), so wait for the whole group.
        let running = || identity.alive() || group.is_some_and(marquee_platform::group_alive);
        let deadline = Instant::now() + grace;
        while running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
        }
        if identity.alive() {
            mark_stop(identity.pid, Stop::Forced);
            signal(&identity, true);
        } else if let Some(pgid) = group.filter(|pgid| marquee_platform::group_alive(*pgid)) {
            // The id stays reserved while the group has members.
            marquee_platform::kill_group(pgid);
        }
    });
    true
}

pub fn recover(
    db: Arc<Mutex<Db>>,
    sink: Arc<dyn EventSink>,
    lease: Arc<crate::instance::InstanceLock>,
) -> Result<()> {
    let rows = db
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .list_sessions()?;
    for row in rows
        .into_iter()
        .filter(|r| r.state == "running" && r.mode != "stream")
    {
        let identity = db
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .session_process(&row.id)?
            .and_then(|s| serde_json::from_str::<ProcessIdentity>(&s).ok());
        if let Some(identity) = identity.filter(|p| p.alive()) {
            let db = db.clone();
            let sink = sink.clone();
            let lease = lease.clone();
            thread::spawn(move || {
                let _lease = lease;
                while identity.alive() {
                    let _ = db
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .checkpoint_session(&row.id, identity.elapsed());
                    thread::sleep(Duration::from_millis(250));
                }
                let note = match take_stop(identity.pid) {
                    Some(Stop::Closed) => "Stopped from Marquee",
                    Some(Stop::Forced) => "Force-stopped from Marquee: it did not close in time",
                    None => "Recovered process ended; exit status unavailable",
                };
                let guard = db.lock().unwrap_or_else(|e| e.into_inner());
                if let Err(err) = guard.complete_session(
                    &row.id,
                    identity.elapsed(),
                    None,
                    "ended",
                    Some(note),
                    true,
                ) {
                    eprintln!("could not finalize recovered session {}: {err}", row.id);
                    return;
                }
                if let Ok(Some(row)) = guard.session_by_id(&row.id) {
                    if let Ok(session) = row_to_session(row) {
                        sink.emit(crate::model::CoreEvent::SessionEnded { session });
                    }
                }
            });
        } else {
            db.lock()
                .unwrap_or_else(|e| e.into_inner())
                .complete_session(
                &row.id,
                row.duration_seconds.unwrap_or(0),
                None,
                "failed",
                Some(
                    "Marquee exited while this session was running; last saved duration recovered",
                ),
                row.duration_seconds.is_some(),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use crate::{Core, NoopSink};
    fn seeded() -> (tempfile::TempDir, Core) {
        let t = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(t.path().join("data")), true).unwrap();
        {
            let db = core.db_arc();
            let db = db.lock().unwrap();
            db.conn.execute("INSERT INTO editions(id,system,scan_title,imported_at) VALUES('edition','ps2','Game','2026-01-01')", []).unwrap();
            db.insert_session("session", "edition", "runner.fake", "2026-01-01", "running")
                .unwrap();
        }
        (t, core)
    }
    #[test]
    fn reopen_recovers_live_process_and_credits_it_once() {
        let (_t, core) = seeded();
        let data = core.paths.data_dir.clone();
        let words = crate::runners::sleep(2);
        let mut child = Command::new(&words[0])
            .args(&words[1..])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let identity = ProcessIdentity::read(child.id()).unwrap();
        core.db_arc()
            .lock()
            .unwrap()
            .bind_process("session", &serde_json::to_string(&identity).unwrap())
            .unwrap();
        drop(core);
        let core = Core::open_isolated(Some(data.clone()), true).unwrap();
        assert_eq!(
            core.snapshot().unwrap().sessions[0].state,
            SessionState::Running
        );
        assert_eq!(
            core.launch("edition", &[], Arc::new(NoopSink))
                .unwrap_err()
                .code,
            "LAUNCH_BUSY"
        );
        child.wait().unwrap();
        for _ in 0..30 {
            if core.snapshot().unwrap().sessions[0].state != SessionState::Running {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let snap = core.snapshot().unwrap();
        assert_eq!(snap.sessions[0].state, SessionState::Ended);
        assert!(snap.editions[0].playtime_seconds >= 1);
        assert_eq!(snap.editions[0].play_count, 1);
        drop(core);
        // The recovery monitor has released its instance lease by this point.
        thread::sleep(Duration::from_millis(25));
        let core = Core::open_isolated(Some(data), true).unwrap();
        assert_eq!(core.snapshot().unwrap().editions[0].play_count, 1);
    }
    #[test]
    fn reused_pid_is_rejected_and_only_checkpointed_time_is_credited() {
        let (_t, core) = seeded();
        let data = core.paths.data_dir.clone();
        let mut identity = ProcessIdentity::read(std::process::id()).unwrap();
        identity.ticks = "wrong-start-time".into();
        {
            let db = core.db_arc();
            let db = db.lock().unwrap();
            db.bind_process("session", &serde_json::to_string(&identity).unwrap())
                .unwrap();
            db.checkpoint_session("session", 17).unwrap();
        }
        drop(core);
        let core = Core::open_isolated(Some(data), true).unwrap();
        let snap = core.snapshot().unwrap();
        assert_eq!(snap.sessions[0].state, SessionState::Failed);
        assert_eq!(snap.editions[0].playtime_seconds, 17);
        assert_eq!(snap.editions[0].play_count, 1);
    }
}

// Shell scripts and signals. On Windows `marquee-platform` tests ending a group.
#[cfg(all(test, unix))]
mod stop_tests {
    use super::*;
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;

    fn group(script: &str) -> std::process::Child {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script])
            .stdout(Stdio::piped())
            .process_group(0);
        cmd.spawn().unwrap()
    }

    fn gone(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map(|stat| {
                stat.rsplit_once(')')
                    .is_some_and(|(_, rest)| rest.trim_start().starts_with('Z'))
            })
            .unwrap_or(true)
    }

    #[test]
    fn stop_closes_the_whole_group_and_credits_the_session() {
        let mut child = group("sleep 30 & echo $!; wait");
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let helper: u32 = line.trim().parse().unwrap();
        let identity = ProcessIdentity::read(child.id()).unwrap();
        let watched_identity = ProcessIdentity::read(child.id()).unwrap();
        assert!(stop_process(identity, false, Duration::from_secs(5)));
        let started = Instant::now();
        let watched = watch_child(child, Some(&watched_identity), true, |_| {});
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(watched.state, "ended");
        assert_eq!(watched.error.as_deref(), Some("Stopped from Marquee"));
        for _ in 0..40 {
            if gone(helper) {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(gone(helper), "a process the game started survived Stop");
    }

    #[test]
    fn a_child_that_outlives_its_wrapper_is_killed_too() {
        // The leader exits on SIGTERM; what it started ignores it.
        let mut child = group("(trap '' TERM; exec sleep 30) & echo $!; wait");
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let stubborn: u32 = line.trim().parse().unwrap();
        thread::sleep(Duration::from_millis(100));
        let identity = ProcessIdentity::read(child.id()).unwrap();
        assert!(stop_process(identity, false, Duration::from_millis(300)));
        let _ = child.wait();
        for _ in 0..80 {
            if gone(stubborn) {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(gone(stubborn), "a process the game started survived Stop");
    }

    #[test]
    fn a_game_that_ignores_close_is_killed_after_the_grace_period() {
        let child = group("trap '' TERM; while :; do sleep 1; done");
        thread::sleep(Duration::from_millis(100));
        let identity = ProcessIdentity::read(child.id()).unwrap();
        let watched_identity = ProcessIdentity::read(child.id()).unwrap();
        let started = Instant::now();
        assert!(stop_process(identity, false, Duration::from_millis(300)));
        let watched = watch_child(child, Some(&watched_identity), true, |_| {});
        assert!(started.elapsed() >= Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(watched.state, "ended");
        assert!(watched.error.unwrap().starts_with("Force-stopped"));
    }

    #[test]
    fn stopping_with_no_game_running_says_so() {
        let t = tempfile::tempdir().unwrap();
        let core = crate::Core::open_isolated(Some(t.path().join("data")), true).unwrap();
        assert_eq!(core.stop_game(false).unwrap_err().code, "NOT_RUNNING");
    }
}

#[cfg(test)]
mod prefix_tests {
    #[test]
    fn a_launch_prefix_wraps_the_game_command() {
        let argv = vec!["emu".to_string(), "game.iso".to_string()];
        // Env is process-wide; this is the only test that sets this variable.
        std::env::set_var(
            "MARQUEE_LAUNCH_PREFIX",
            r#"["gamescope","--backend","headless","--"]"#,
        );
        let wrapped = super::with_launch_prefix(&argv);
        std::env::set_var("MARQUEE_LAUNCH_PREFIX", "not json");
        let ignored = super::with_launch_prefix(&argv);
        std::env::remove_var("MARQUEE_LAUNCH_PREFIX");
        assert_eq!(
            wrapped,
            [
                "gamescope",
                "--backend",
                "headless",
                "--",
                "emu",
                "game.iso"
            ]
        );
        assert_eq!(ignored, argv);
    }
}

#[cfg(test)]
mod launch_log_tests {
    use super::*;

    #[test]
    fn a_failed_start_says_what_the_game_printed_last() {
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("logs/launch/game.log");
        let argv = if cfg!(windows) {
            let line = "echo starting& echo missing d3d12.dll>&2& exit 3";
            ["cmd", "/c", line]
        } else {
            let line = "echo starting; echo 'missing d3d12.dll' >&2; exit 3";
            ["/bin/sh", "-c", line]
        };
        let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
        assert!(
            spawn(&argv, None, Some(&log))
                .unwrap()
                .wait()
                .unwrap()
                .code()
                == Some(3)
        );
        let message = with_log("process exited with Some(3)", &log);
        assert!(message.starts_with("process exited with Some(3): missing d3d12.dll"));
        assert!(message.contains("game.log"));
        // Nothing printed, or no log at all, leaves the message as it was.
        assert_eq!(with_log("failed", &temp.path().join("none.log")), "failed");
    }
}
