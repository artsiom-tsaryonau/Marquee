pub mod add;
pub mod api;
pub mod app_lists;
pub mod artwork;
pub mod bios;
pub mod build;
mod build_inputs;
pub mod catalog;
pub mod compat;
pub mod computers;
pub mod console;
mod console_pkg;
pub mod cue;
pub mod db;
pub mod desktop_rendering;
mod device_games;
pub mod devices;
pub mod discs;
pub mod downloads;
mod drives;
mod dvd;
pub mod emulators;
pub mod error;
pub mod film_info;
pub mod film_marks;
pub mod film_previews;
pub mod film_speech;
pub mod film_tracks;
pub mod films;
pub mod game_folder;
mod game_folders;
mod game_images;
pub mod game_media;
mod game_version;
pub mod history;
pub mod http;
pub mod hub;
pub mod instance;
pub mod intake;
pub mod iso;
pub mod keys;
pub mod launchers;
pub mod library;
pub mod lutris;
pub mod metadata;
mod metadata_search;
pub mod model;
pub mod music;
mod music_discovery;
mod music_download;
pub mod music_folders;
mod music_metadata;
mod music_names;
mod music_sheet;
pub mod neogeo;
pub mod owner;
mod package_jobs;
pub mod packages;
mod pads;
pub mod paths;
pub mod port_sessions;
pub mod ports;
pub mod preparation;
pub mod profiles;
pub mod ps3;
mod ps3_firmware;
pub mod ps3_packages;
pub mod purple;
pub mod romart;
pub mod romfacts;
pub mod runners;
pub mod server;
pub mod sessions;
pub mod setup;
mod small_covers;
pub mod snapshots;
pub mod source_builds;
pub mod steam;
pub mod storage;
mod storage_moves;
pub mod streaming;
pub mod transfer;
pub mod videos;
pub mod wanted;
pub mod windows;
pub mod xbox360_arcade;
pub mod xenia_saves;

use crate::db::Db;
use std::time::{SystemTime, UNIX_EPOCH};

/// Marquee's emulators, native ports and Proton are Linux programs. Say so before
/// anything is downloaded.
pub(crate) fn needs_linux(name: &str) -> Result<()> {
    if cfg!(windows) {
        return Err(AppError::new(
            "UNSUPPORTED",
            format!("{name} needs Linux: Marquee cannot set it up on Windows yet"),
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    /// A temporary folder by its real path. Windows can name it in the old short form.
    pub fn tempdir() -> tempfile::TempDir {
        let folder = marquee_platform::canonicalize(std::env::temp_dir()).unwrap();
        tempfile::tempdir_in(folder).unwrap()
    }

    /// A program that exists, does nothing of note and ends well.
    pub fn harmless() -> String {
        if cfg!(windows) {
            let system = std::env::var("SystemRoot").unwrap();
            return format!(r"{system}\System32\hostname.exe");
        }
        "/bin/true".into()
    }
}

pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}
use crate::error::{AppError, Result};
use crate::instance::InstanceLock;
use crate::model::{
    ArtworkReport, CoreEvent, LibraryRoot, LibrarySnapshot, Runner, RunnerKind, ScanReport, Session,
};
use crate::paths::Paths;
use crate::sessions::EventSink;
use rusqlite::OptionalExtension;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Core {
    pub paths: Paths,
    db: Arc<Mutex<Db>>,
    _lock: Arc<InstanceLock>,
    allow_fake: bool,
    discover_host: bool,
    installing_ports: Mutex<std::collections::HashSet<String>>,
    events: Arc<hub::EventHub>,
    keys: keys::KeyStore,
    pub purple: Arc<purple::Manager>,
    pub source_builds: source_builds::Manager,
    pub(crate) headless: Mutex<streaming::headless::State>,
    pub(crate) headless_gate: Mutex<()>,
    pub(crate) device_turn: Mutex<device_games::Turn>,
    pub streaming_controls: Arc<streaming::controls::Manager>,
    pub(crate) storage: Mutex<storage::ScanState>,
    pub(crate) storage_moves: Mutex<storage_moves::MoveState>,
    pub(crate) package_job: Mutex<package_jobs::PackageJob>,
    pub(crate) setup_job: Mutex<setup::SetupJob>,
    pub(crate) music_download: Mutex<music_download::AudioDownload>,
    pub(crate) film_speech: Mutex<film_speech::SpeechJob>,
    pub(crate) devices: Mutex<devices::State>,
    pub(crate) computers: computers::State,
    pub(crate) transfers: transfer::Transfers,
    pub(crate) preparation: marquee_manager::Client,
}

impl Core {
    pub fn open(data_dir: Option<PathBuf>, allow_fake: bool) -> Result<Self> {
        Self::open_with(data_dir, allow_fake, true)
    }

    /// Tests: do not pick up a host AppImage/Flatpak (that would launch real PCSX2).
    #[cfg(test)]
    pub fn open_isolated(data_dir: Option<PathBuf>, allow_fake: bool) -> Result<Self> {
        Self::open_with(data_dir, allow_fake, false)
    }

    fn open_with(data_dir: Option<PathBuf>, allow_fake: bool, discover_host: bool) -> Result<Self> {
        let paths = Paths::resolve(data_dir)?;
        let keys = keys::KeyStore::new(&paths.config_dir);
        let lock = InstanceLock::acquire(&paths.instance_lock())?;
        let db = Db::open(&paths)?;
        let core = Self {
            storage: Mutex::new(storage::ScanState::default()),
            storage_moves: Mutex::new(storage_moves::MoveState::default()),
            package_job: Mutex::new(package_jobs::PackageJob::default()),
            setup_job: Mutex::new(setup::SetupJob::default()),
            music_download: Mutex::new(music_download::AudioDownload::default()),
            film_speech: Mutex::default(),
            devices: Mutex::default(),
            computers: computers::State::default(),
            source_builds: source_builds::Manager::default(),
            headless: Mutex::new(streaming::headless::State::default()),
            headless_gate: Mutex::new(()),
            device_turn: Mutex::default(),
            streaming_controls: Arc::new(streaming::controls::Manager::default()),
            preparation: marquee_manager::Client::for_library_owner(&paths.data_dir),
            transfers: transfer::Transfers::new(&paths.data_dir),
            purple: Arc::new(purple::Manager::new(&paths)),
            paths,
            db: Arc::new(Mutex::new(db)),
            _lock: Arc::new(lock),
            allow_fake,
            discover_host,
            installing_ports: Mutex::new(std::collections::HashSet::new()),
            events: Arc::new(hub::EventHub::new()),
            keys,
        };
        sessions::recover(
            Arc::clone(&core.db),
            core.events.clone(),
            core._lock.clone(),
        )?;
        port_sessions::recover(&core.db, core.events.clone())?;
        streaming::headless::recover_stream(&core)?;
        core.refresh_runners()?;
        core.with_db(windows::register)?;
        if let Ok(t) = core.torrent_settings() {
            if t.enabled && !core.paths.data_dir.join("manager/stopped").exists() {
                let _ = core
                    .preparation
                    .torrent::<transfer::TransferStatus>(marquee_manager::torrent::Request::Status);
            }
        }
        Ok(core)
    }

    fn with_db<T>(&self, f: impl FnOnce(&Db) -> Result<T>) -> Result<T> {
        // A panic in another thread must not brick the library; SQLite state is still consistent.
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        f(&db)
    }

    pub fn snapshot(&self) -> Result<LibrarySnapshot> {
        let mut snapshot = self.with_db(library::snapshot)?;
        snapshot.settings.torrents = self.torrent_settings()?;
        snapshot.systems = crate::catalog::all()?
            .into_iter()
            .map(|system| crate::model::SystemSummary {
                id: system.id,
                display_name: system.display_name,
                emulator: system.emulator,
                alternative_emulators: system.alternative_emulators,
                supported_extensions: system.supported_extensions,
            })
            .collect();
        Ok(snapshot)
    }

    /// Register finished preparation receipts while this process is open, even if no UI is polling.
    pub fn start_receipt_publisher(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        std::thread::spawn(move || loop {
            let Some(core) = weak.upgrade() else {
                break;
            };
            if core
                .preparation
                .status()
                .map(|status| status.running)
                .unwrap_or(false)
            {
                let _ = core.preparation_jobs();
            }
            drop(core);
            std::thread::sleep(std::time::Duration::from_secs(5));
        });
    }

    pub fn health(&self) -> Result<String> {
        let snap = self.snapshot()?;
        Ok(format!(
            "ok:{}:{}",
            snap.editions.len(),
            self.paths.data_dir.display()
        ))
    }

    pub fn add_root(
        &self,
        system: &str,
        path: PathBuf,
        label: Option<String>,
    ) -> Result<LibraryRoot> {
        let root = self.with_db(|db| library::add_root(db, &path, system, label.as_deref()))?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(root)
    }

    pub fn scan(
        &self,
        root_id: Option<&str>,
        sink: Option<Arc<dyn EventSink>>,
    ) -> Result<ScanReport> {
        self.storage_move_ready()?;
        // A full rescan first gives new downloads their library entries. A
        // problem there must not stop the rest of the library being scanned.
        if root_id.is_none() {
            if let Err(error) = self.discover_downloads(false) {
                eprintln!("download discovery: {error}");
            }
        }
        let _storage_gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
        self.storage_move_ready()?;
        if let Some(id) = root_id {
            if let Some(sink) = &sink {
                sink.emit(CoreEvent::ScanStarted {
                    root_id: id.to_string(),
                });
            }
        }
        let report = self.with_db(|db| library::scan_root(db, root_id))?;
        drop(_storage_gate);
        if report.added > 0 {
            // Describe the new game folders; a failure must not fail the scan.
            if let Err(error) = self.describe_games(false) {
                eprintln!("game description: {error}");
            }
        }
        if let Some(sink) = sink {
            sink.emit(CoreEvent::ScanFinished {
                report: report.clone(),
            });
            sink.emit(CoreEvent::LibraryChanged);
        }
        Ok(report)
    }

    /// Remove library entries whose files no longer exist (never-played ones only).
    pub fn prune_missing(&self) -> Result<u32> {
        let removed = self.with_db(library::prune_missing)?;
        if removed > 0 {
            self.events.emit(CoreEvent::LibraryChanged);
        }
        Ok(removed)
    }

    pub fn refresh_runners(&self) -> Result<Vec<Runner>> {
        self.with_db(|db| {
            // Marquee owns its emulators: every runner comes from its catalogue.
            runners::refresh(db, self.allow_fake)?;
            emulators::sync_runners(db, &self.paths)?;
            runners::snapshot(db)
        })
    }

    /// Install PCSX2 through the catalogue (verified download, unpacked into
    /// Marquee's folder). Kept as its own command for the install dialog; the
    /// only channel is the managed one.
    pub fn install_pcsx2(&self, channel: &str, sink: Arc<dyn EventSink>) -> Result<Vec<Runner>> {
        if !matches!(channel, "" | "auto" | "unpacked") {
            return Err(AppError::new(
                "RUNNER_MISSING",
                format!("unknown PCSX2 channel: {channel} (Marquee installs PCSX2 itself)"),
            ));
        }
        let existing = self.refresh_runners()?;
        let have = |runners: &[Runner]| {
            runners
                .iter()
                .find(|r| r.kind == RunnerKind::Pcsx2 && r.available)
                .map(|r| r.id.clone())
        };
        if let Some(runner_id) = have(&existing) {
            sink.emit(CoreEvent::ToolInstallFinished {
                tool_id: "pcsx2".into(),
                runner_id: Some(runner_id),
            });
            return Ok(existing);
        }
        match self.install_emulator("pcsx2", Arc::clone(&sink)) {
            Ok(_) => {
                let runners = self.refresh_runners()?;
                if let Some(runner) = runners::pick_default(&runners) {
                    self.select_runner(&runner.id)?;
                }
                sink.emit(CoreEvent::ToolInstallFinished {
                    tool_id: "pcsx2".into(),
                    runner_id: have(&runners),
                });
                sink.emit(CoreEvent::LibraryChanged);
                Ok(runners)
            }
            Err(err) => Err(err),
        }
    }

    pub fn refresh_artwork(
        &self,
        edition_id: Option<&str>,
        sink: Option<Arc<dyn EventSink>>,
    ) -> Result<ArtworkReport> {
        let (jobs, skipped) =
            self.with_db(|db| artwork::pending_jobs(db, &self.paths.cache_dir, edition_id))?;
        let mut report = ArtworkReport {
            skipped,
            ..ArtworkReport::default()
        };
        for job in jobs {
            match artwork::fetch_cover(&job.url)
                .and_then(|bytes| self.with_db(|db| artwork::store_jpeg(db, &job, &bytes)))
            {
                Ok(true) => report.fetched += 1,
                Ok(false) => report.skipped += 1,
                Err(err) if err.code == "NOT_FOUND" => report.skipped += 1,
                Err(_) => report.failed += 1,
            }
        }
        romart::run(self, edition_id, &mut report);
        report.info_updated = romfacts::run(self, edition_id) as u32;
        game_images::run(self, edition_id, &mut report);
        Ok(artwork::finish(report, sink))
    }

    /// What any start of a game needs done first, here or on a private screen.
    pub(crate) fn before_launch(&self, edition_id: &str) -> Result<()> {
        self.prepare_ps3_launch(edition_id)?;
        // Hands-off setup: pick up any BIOS dropped into the inbox folder.
        let inbox = self
            .with_db(|db| db.get_setting("bios_inbox"))
            .ok()
            .flatten();
        let imported = bios::import_inbox(&self.paths, inbox.as_deref());
        if !imported.added.is_empty() {
            let _ = self.refresh_runners();
        }
        Ok(())
    }

    pub fn launch(
        &self,
        edition_id: &str,
        extra_args: &[String],
        sink: Arc<dyn EventSink>,
    ) -> Result<Session> {
        self.storage_move_ready()?;
        let _headless_gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
        self.storage_move_ready()?;
        if self.headless_active()? {
            return Err(AppError::new(
                "LAUNCH_BUSY",
                "End the streamed game before starting a local game",
            ));
        }
        self.before_launch(edition_id)?;
        sessions::launch(
            Arc::clone(&self.db),
            edition_id,
            extra_args,
            sink,
            Some(self.paths.pcsx2_xdg_config()),
            Some(&self.paths.data_dir),
            self._lock.clone(),
        )
    }

    /// Look-and-feel choices every view shares, as the UI wrote them.
    pub fn ui_preferences(&self) -> Result<Option<serde_json::Value>> {
        Ok(self
            .with_db(|db| db.get_setting("ui_preferences"))?
            .and_then(|raw| serde_json::from_str(&raw).ok()))
    }

    pub fn set_ui_preferences(&self, preferences: &serde_json::Value) -> Result<()> {
        let raw = preferences.to_string();
        if !preferences.is_object() || raw.len() > 64 * 1024 {
            return Err(AppError::new("BAD_REQUEST", "Invalid view preferences"));
        }
        if self
            .with_db(|db| db.get_setting("ui_preferences"))?
            .as_deref()
            != Some(&raw)
        {
            self.set_setting("ui_preferences", &raw)?;
            self.events
                .emit(crate::model::CoreEvent::PreferencesChanged);
        }
        Ok(())
    }

    /// What would be lost if this process exited now; `None` when nothing would.
    pub fn busy_reason(&self) -> Result<Option<&'static str>> {
        if self.with_db(|db| {
            Ok(db.running_session()?.is_some() || crate::port_sessions::has_running(&db.conn)?)
        })? {
            return Ok(Some("a game is running"));
        }
        if self.package_job_running() {
            return Ok(Some("a game package job is running"));
        }
        if self
            .storage_moves
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .running
        {
            return Ok(Some("an installation move is running"));
        }
        if self.headless_active()? {
            return Ok(Some("a game is being streamed"));
        }
        Ok(None)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.with_db(|db| db.set_setting(key, value))
    }

    /// How games open: `window` (default) or `fullscreen`.
    pub fn set_display_mode(&self, mode: &str) -> Result<()> {
        if !matches!(mode, "window" | "fullscreen") {
            return Err(AppError::new(
                "BAD_REQUEST",
                "display mode must be `window` or `fullscreen`",
            ));
        }
        self.set_setting("display_mode", mode)
    }

    pub fn torrent_settings(&self) -> Result<model::TorrentSettings> {
        if marquee_manager::torrent::adopted(&self.paths.data_dir)? {
            marquee_manager::torrent::read_settings(&self.paths.data_dir)
        } else {
            Ok(self.with_db(|db| db.load_settings())?.torrents.local_only())
        }
    }

    pub fn set_torrent_settings(&self, t: &model::TorrentSettings) -> Result<()> {
        self.preparation
            .torrent::<()>(marquee_manager::torrent::Request::SetSettings {
                settings: t.clone(),
            })?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }

    pub fn select_runner(&self, runner_id: &str) -> Result<()> {
        let runners = self.refresh_runners()?;
        let Some(runner) = runners.iter().find(|r| r.id == runner_id && r.available) else {
            return Err(AppError::new(
                "RUNNER_MISSING",
                format!("runner not found: {runner_id}"),
            ));
        };
        let system = match runner.kind {
            RunnerKind::Duckstation => "ps1",
            RunnerKind::Pcsx2 => "ps2",
            RunnerKind::Emulator => "emulator",
            RunnerKind::Fake => "test",
        };
        self.set_setting(&format!("selected_runner.{system}"), runner_id)?;
        self.set_setting("selected_runner_id", runner_id)?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }

    pub fn select_system_runner(&self, system: &str, runner_id: &str) -> Result<()> {
        if !matches!(system, "ps1" | "ps2" | "gb" | "gbc") {
            return Err(AppError::new(
                "BAD_REQUEST",
                "Runner defaults are not exposed for this system yet",
            ));
        }
        let available = self.refresh_runners()?;
        let runner = available
            .iter()
            .find(|r| r.id == runner_id && runners::compatible(r, system))
            .ok_or_else(|| {
                AppError::new(
                    "BAD_REQUEST",
                    "This emulator does not support the selected platform",
                )
            })?;
        runners::require_launchable(runner)?;
        self.set_setting(&format!("selected_runner.{system}"), runner_id)?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }

    pub fn set_game_runner(&self, edition_id: &str, runner_id: Option<&str>) -> Result<()> {
        self.refresh_runners()?;
        self.with_db(|db| {
            if db.running_session()?.is_some() {
                return Err(AppError::new(
                    "LAUNCH_BUSY",
                    "Close the running game before changing its emulator",
                ));
            }
            let edition = db
                .edition_by_id(edition_id)?
                .ok_or_else(|| AppError::new("MEDIA_MISSING", "Game is not in the library"))?;
            if let Some(id) = runner_id {
                let runners = runners::snapshot(db)?;
                let runner = runners
                    .iter()
                    .find(|r| r.id == id && runners::compatible(r, &edition.system))
                    .ok_or_else(|| {
                        AppError::new("BAD_REQUEST", "This emulator does not support this game")
                    })?;
                runners::require_launchable(runner)?;
                db.set_profile(edition_id, id)?;
            } else {
                db.clear_profile(edition_id)?;
            }
            Ok(())
        })?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }

    /// `update` or `base`: which version of a PS4 game with an update starts.
    pub fn set_game_version(&self, edition_id: &str, version: &str) -> Result<()> {
        if ![game_version::BASE, game_version::UPDATE].contains(&version) {
            return Err(AppError::new("BAD_REQUEST", "Unknown game version"));
        }
        self.with_db(|db| {
            if db.running_session()?.is_some() {
                return Err(AppError::new(
                    "LAUNCH_BUSY",
                    "Close the running game before changing its version",
                ));
            }
            db.edition_by_id(edition_id)?
                .ok_or_else(|| AppError::new("MEDIA_MISSING", "Game is not in the library"))?;
            game_version::select(db, edition_id, version)
        })?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }

    pub fn set_display_title(&self, edition_id: &str, title: &str) -> Result<()> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(AppError::new("MEDIA_MISSING", "title cannot be empty"));
        }
        let n = self.with_db(|db| db.set_display_title(edition_id, Some(trimmed)))?;
        if n == 0 {
            return Err(AppError::new(
                "MEDIA_MISSING",
                "title is not in the library",
            ));
        }
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }

    pub fn set_favourite(&self, edition_id: &str, favorite: bool) -> Result<()> {
        let n = self.with_db(|db| db.set_favourite(edition_id, favorite))?;
        if n == 0 {
            return Err(AppError::new(
                "MEDIA_MISSING",
                "title is not in the library",
            ));
        }
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }

    fn installed_port(&self, id: &str) -> Result<Option<ports::InstalledPort>> {
        Ok(self
            .with_db(|db| db.get_setting(&ports::setting_key(id)))?
            .and_then(|raw| serde_json::from_str(&raw).ok()))
    }

    /// Catalogue plus install state. Offline: "update" shows only after `check_port_updates`.
    pub fn list_ports(&self) -> Result<Vec<ports::PortInfo>> {
        let mut jobs = match self
            .preparation
            .native_ports(marquee_manager::native_ports::Request::List)
        {
            Ok(jobs) => jobs,
            Err(error)
                if matches!(
                    error.code.as_str(),
                    "MANAGER_OFFLINE" | "MANAGER_BINARY" | "MANAGER_STOPPING"
                ) =>
            {
                vec![]
            }
            Err(error) => return Err(error),
        };
        for job in &mut jobs {
            if job.state == "installing" {
                continue;
            }
            if let Some(receipt) = &job.receipt {
                let key = format!("port.{}.receipt", job.id);
                if self.with_db(|db| db.get_setting(&key))?.as_deref() != Some(&receipt.attempt_id)
                {
                    if let Err(error) =
                        marquee_manager::native_ports::verify_receipt(&self.paths.data_dir, job)
                    {
                        job.state = "failed".into();
                        job.message = error.message;
                        job.error_code = Some(error.code);
                        continue;
                    }
                    let installed = serde_json::to_string(&receipt.installed)?;
                    self.with_db(|db| {
                        let tx = db.conn.unchecked_transaction()?;
                        for (name, value) in [
                            (ports::setting_key(&job.id), installed.as_str()),
                            (ports::latest_key(&job.id), receipt.installed.tag.as_str()),
                            (key.clone(), receipt.attempt_id.as_str()),
                        ] {
                            tx.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", rusqlite::params![name, value])?;
                        }
                        tx.commit()?;
                        Ok(())
                    })?;
                }
            }
        }
        ports::catalogue()?
            .iter()
            .map(|def| {
                let installed = self.installed_port(&def.id)?;
                let latest = self.with_db(|db| db.get_setting(&ports::latest_key(&def.id)))?;
                let mut info = ports::info(&self.paths, def, installed.as_ref(), latest.as_deref());
                info.job = jobs.iter().find(|j| j.id == def.id).cloned();
                let (seconds, count, last) =
                    self.with_db(|db| port_sessions::totals(&db.conn, &def.id))?;
                info.playtime_seconds = seconds;
                info.play_count = count;
                info.last_played_at = last;
                Ok(info)
            })
            .collect()
    }

    /// Ask GitHub for the newest release of each installed port. A port that fails to
    /// answer keeps its previous state.
    pub fn check_port_updates(&self) -> Result<Vec<ports::PortInfo>> {
        for def in ports::catalogue()? {
            if self.installed_port(&def.id)?.is_none() {
                continue;
            }
            let tag = if def.pinned_release.is_some() {
                ports::upstream_tag(&def)
            } else {
                ports::latest_release(&def)
                    .and_then(|release| ports::pick_asset(&def, &release))
                    .map(|release| release.tag)
            };
            let Ok(tag) = tag else {
                continue;
            };
            self.set_setting(&ports::latest_key(&def.id), &tag)?;
        }
        self.list_ports()
    }

    /// Accept work into the detached manager before returning to the UI.
    pub fn start_port_install(&self, id: &str) -> Result<Vec<ports::PortInfo>> {
        needs_linux(&ports::find(id)?.name)?;
        let scope = format!("port:{id}");
        self.snapshot_idle(&scope)?;
        if self.installed_port(id)?.is_some() {
            snapshots::create(&self.paths, &scope, &self.snapshot_exclude(&scope)?)?;
        }
        self.preparation
            .native_ports(marquee_manager::native_ports::Request::Start { id: id.into() })?;
        self.list_ports()
    }

    pub fn start_port_setup(&self, id: &str, source: PathBuf) -> Result<Vec<ports::PortInfo>> {
        ports::find(id)?;
        if !marquee_manager::port_engine::setup_available(id) {
            return Err(AppError::new(
                "PORT_SETUP",
                "This port's game-data setup is not available yet",
            ));
        }
        if self.with_db(|db| port_sessions::is_running(&db.conn, id))? {
            return Err(AppError::new(
                "LAUNCH_BUSY",
                "Close the running game before changing its files",
            ));
        }
        self.preparation
            .native_ports(marquee_manager::native_ports::Request::Setup {
                id: id.into(),
                source,
            })?;
        self.list_ports()
    }

    pub fn save_snapshots(&self) -> Result<Vec<snapshots::Info>> {
        snapshots::list(&self.paths)
    }

    pub fn create_save_snapshot(&self, scope: &str) -> Result<Option<snapshots::Info>> {
        snapshots::create(&self.paths, scope, &self.snapshot_exclude(scope)?)
    }

    pub fn restore_save_snapshot(&self, scope: &str, id: &str) -> Result<snapshots::Info> {
        self.snapshot_idle(scope)?;
        snapshots::restore(&self.paths, scope, id, &self.snapshot_exclude(scope)?)
    }

    pub fn delete_save_snapshot(&self, scope: &str, id: &str) -> Result<()> {
        snapshots::delete(&self.paths, scope, id)
    }

    /// A port snapshot holds saves and settings. The engine, the game data Marquee
    /// placed (setup receipt outputs) and engine-generated asset archives stay live:
    /// they are large, recreatable, and an older `.o2r` does not match a newer engine.
    fn snapshot_exclude(&self, scope: &str) -> Result<Vec<String>> {
        snapshots::recover(&self.paths, scope)?;
        let Some(id) = scope.strip_prefix("port:") else {
            return Ok(Vec::new());
        };
        let mut exclude = Vec::new();
        if let Some(installed) = self.installed_port(id)? {
            exclude.push(installed.bin);
        }
        let dir = marquee_manager::port_engine::port_dir(&self.paths.data_dir, id);
        if let Some(receipt) = std::fs::read(dir.join(".marquee-setup.json"))
            .ok()
            .and_then(|raw| {
                serde_json::from_slice::<marquee_manager::port_engine::SetupReceipt>(&raw).ok()
            })
        {
            exclude.extend(receipt.outputs.into_iter().map(|output| output.path));
        }
        if let Ok(items) = std::fs::read_dir(&dir) {
            for item in items.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                let generated = std::path::Path::new(&name).extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("o2r") || ext.eq_ignore_ascii_case("otr")
                });
                if generated && item.file_type().is_ok_and(|kind| kind.is_file()) {
                    exclude.push(name);
                }
            }
        }
        Ok(exclude)
    }

    fn snapshot_idle(&self, scope: &str) -> Result<()> {
        let busy = || {
            Err(AppError::new(
                "LAUNCH_BUSY",
                "Close the running game before restoring saves",
            ))
        };
        if let Some(id) = scope.strip_prefix("emulator:") {
            let runner = format!("runner.{id}.marquee");
            let running = self.with_db(|db| {
                Ok(db
                    .conn
                    .query_row(
                        "SELECT 1 FROM sessions WHERE state = 'running' AND runner_id = ?1 LIMIT 1",
                        [runner],
                        |_| Ok(1),
                    )
                    .optional()?
                    .is_some())
            })?;
            if running {
                return busy();
            }
        }
        if let Some(id) = scope.strip_prefix("port:") {
            if self.with_db(|db| port_sessions::is_running(&db.conn, id))? {
                return busy();
            }
        }
        if self.headless_active()? {
            return busy();
        }
        Ok(())
    }
    pub fn cancel_port_install(&self, id: &str) -> Result<Vec<ports::PortInfo>> {
        self.preparation
            .native_ports(marquee_manager::native_ports::Request::Cancel { id: id.into() })?;
        self.list_ports()
    }
    /// CLI compatibility: wait for the detached job. Client exit does not cancel it.
    pub fn install_port(&self, id: &str, sink: Arc<dyn EventSink>) -> Result<Vec<ports::PortInfo>> {
        self.start_port_install(id)?;
        let mut last = String::new();
        loop {
            let ports = self.list_ports()?;
            let job = ports
                .iter()
                .find(|p| p.id == id)
                .and_then(|p| p.job.as_ref())
                .ok_or_else(|| {
                    AppError::new(
                        "MANAGER_OFFLINE",
                        "Native engine job unavailable; reconnect to the manager",
                    )
                })?;
            if job.message != last {
                sink.emit(CoreEvent::PortProgress {
                    port_id: id.into(),
                    message: job.message.clone(),
                });
                last = job.message.clone();
            }
            if job.state == "installed" {
                sink.emit(CoreEvent::LibraryChanged);
                return Ok(ports);
            }
            if job.state != "installing" {
                return Err(AppError::new(
                    job.error_code.as_deref().unwrap_or("PORT_INSTALL"),
                    &job.message,
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }

    pub fn launch_port(&self, id: &str) -> Result<()> {
        port_sessions::launch(self, id)
    }

    /// STOP1: close the running local game or port (SIGTERM, then SIGKILL after
    /// a grace period; `force` kills at once). Streamed games end via Streaming.
    pub fn stop_game(&self, force: bool) -> Result<()> {
        let identity = self.with_db(|db| {
            let local = db
                .list_sessions()?
                .into_iter()
                .find(|row| row.state == "running");
            if let Some(row) = local {
                if row.mode == "stream" {
                    return Err(AppError::new(
                        "STREAMED_GAME",
                        "End the streamed game from the Streaming screen",
                    ));
                }
                return Ok(db
                    .session_process(&row.id)?
                    .and_then(|raw| serde_json::from_str::<sessions::ProcessIdentity>(&raw).ok()));
            }
            port_sessions::running_process(&db.conn)
        })?;
        let identity =
            identity.ok_or_else(|| AppError::new("NOT_RUNNING", "No game is running"))?;
        if !sessions::stop_process(identity, force, sessions::STOP_GRACE) {
            return Err(AppError::new("NOT_RUNNING", "The game has already closed"));
        }
        Ok(())
    }

    pub fn port_history(&self, port_id: &str) -> Result<history::GameHistory> {
        port_sessions::history_for(self, port_id)
    }

    pub fn open_port_folder(&self, id: &str) -> Result<()> {
        ports::find(id)?;
        ports::open_folder(&self.paths, id)
    }

    pub fn open_setup(&self, runner_id: &str) -> Result<()> {
        let home = self.paths.pcsx2_xdg_config();
        self.with_db(|db| runners::open_setup(db, runner_id, Some(&home)))
    }

    pub fn game_sessions(&self, edition_id: &str) -> Result<history::GameHistory> {
        let sessions = self.with_db(crate::sessions::list)?;
        let now = unix_now();
        Ok(history::for_edition(
            &sessions,
            edition_id,
            now,
            history::local_offset_secs(now),
        ))
    }

    pub fn play_summary(&self) -> Result<history::PlaySummary> {
        let mut sessions = self.with_db(crate::sessions::list)?;
        sessions.extend(self.with_db(|db| port_sessions::credited_sessions(&db.conn))?);
        let now = unix_now();
        Ok(history::summary(
            &sessions,
            now,
            history::local_offset_secs(now),
        ))
    }

    pub fn xenia_saves(&self, edition_id: &str) -> Result<xenia_saves::Report> {
        let (system, serial) = self.with_db(|db| {
            let edition = db
                .edition_by_id(edition_id)?
                .ok_or_else(|| AppError::new("NOT_FOUND", "No installation with that id"))?;
            let serial = db.list_media()?.into_iter().find_map(|media| {
                (media.edition_id == edition_id)
                    .then_some(media.serial)
                    .flatten()
            });
            Ok((edition.system, serial))
        })?;
        if system != "xbox360" {
            return Err(AppError::new(
                "BAD_REQUEST",
                "Save folders are listed for Xbox 360 games",
            ));
        }
        let Some(title) = serial else {
            return Ok(xenia_saves::Report {
                title_id: None,
                folders: Vec::new(),
            });
        };
        xenia_saves::list(&self.paths.data_dir.join("xenia/xdg-data/content"), &title)
    }

    pub fn inspect_steam(&self) -> steam::Inventory {
        if self.discover_host {
            steam::discover()
        } else {
            steam::Inventory::default()
        }
    }

    pub fn lutris_library(&self) -> Result<lutris::Snapshot> {
        let detected = if self.discover_host {
            lutris::discover()
        } else {
            vec![]
        };
        let config = self
            .with_db(|db| db.get_setting(lutris::CONFIG_KEY))?
            .map(|value| serde_json::from_str(&value))
            .transpose()?
            .unwrap_or_else(|| lutris::opt_in_config(&detected));
        lutris::snapshot(config, detected)
    }
    pub fn configure_lutris(&self, config: lutris::Config) -> Result<lutris::Snapshot> {
        let snapshot = lutris::snapshot(
            config.clone(),
            if self.discover_host {
                lutris::discover()
            } else {
                vec![]
            },
        )?;
        self.with_db(|db| db.set_setting(lutris::CONFIG_KEY, &serde_json::to_string(&config)?))?;
        self.events.emit(CoreEvent::LutrisChanged);
        Ok(snapshot)
    }
    pub fn open_lutris_game(&self, id: &str) -> Result<()> {
        let snapshot = self.lutris_library()?;
        let game = snapshot.games.iter().find(|g| g.id == id).ok_or_else(|| {
            AppError::new(
                "MEDIA_MISSING",
                "Entry is no longer in the connected Lutris library",
            )
        })?;
        let uri = lutris::uri(game)?;
        let mut launcher = self
            .list_launchers()?
            .into_iter()
            .find(|l| l.launcher.id == snapshot.config.launcher_id)
            .ok_or_else(|| {
                AppError::new("LAUNCHER_MISSING", "Configure a Lutris launcher in Tools")
            })?
            .launcher;
        launcher.args.push(uri);
        launchers::launch(&launcher)
    }

    /// External application configurations and their current readiness.
    pub fn list_launchers(&self) -> Result<Vec<launchers::LauncherInfo>> {
        self.with_db(|db| launchers::list(db, self.discover_host))
    }
    pub fn save_launcher(
        &self,
        launcher: launchers::Launcher,
    ) -> Result<Vec<launchers::LauncherInfo>> {
        self.with_db(|db| launchers::save(db, launcher))?;
        self.events.emit(CoreEvent::LaunchersChanged);
        self.list_launchers()
    }
    pub fn remove_launcher(&self, id: &str) -> Result<Vec<launchers::LauncherInfo>> {
        self.with_db(|db| launchers::remove(db, id))?;
        self.events.emit(CoreEvent::LaunchersChanged);
        self.list_launchers()
    }
    pub fn open_launcher(&self, id: &str) -> Result<()> {
        let info = self
            .list_launchers()?
            .into_iter()
            .find(|l| l.launcher.id == id)
            .ok_or_else(|| {
                AppError::new("LAUNCHER_MISSING", "Launcher configuration was not found")
            })?;
        launchers::launch(&info.launcher)
    }

    /// Emulators Marquee can install, with install state. Offline: an update shows
    /// only after `check_emulator_updates`.
    pub fn list_emulators(&self) -> Result<Vec<emulators::EmulatorInfo>> {
        emulators::catalogue()?
            .iter()
            .map(|def| {
                let installed = self.with_db(|db| emulators::installed(db, &def.id))?;
                let latest = if source_builds::supported(&def.id) {
                    Some(source_builds::version(&def.id)?)
                } else {
                    self.with_db(|db| db.get_setting(&emulators::latest_key(&def.id)))?
                };
                let cfg = self.with_db(|db| emulators::config(db, &def.id))?;
                Ok(emulators::info(
                    &self.paths,
                    def,
                    installed.as_ref(),
                    latest.as_deref().filter(|v| !v.is_empty()),
                    &cfg,
                ))
            })
            .collect()
    }

    /// Ask GitHub for the newest version of each installed emulator.
    pub fn check_emulator_updates(&self) -> Result<Vec<emulators::EmulatorInfo>> {
        for def in emulators::catalogue()? {
            if self
                .with_db(|db| emulators::installed(db, &def.id))?
                .is_none()
            {
                continue;
            }
            if let Ok(version) = emulators::latest_version(&def) {
                self.set_setting(&emulators::latest_key(&def.id), &version)?;
            }
        }
        self.list_emulators()
    }

    /// Install an emulator, or update it. Settings, saves and BIOS are kept.
    pub fn install_emulator(
        &self,
        id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<Vec<emulators::EmulatorInfo>> {
        self.require_ps3_setup_idle(id)?;
        let def = emulators::find(id)?;
        if self.with_db(|db| db.running_session())?.is_some()
            || self.with_db(|db| port_sessions::has_running(&db.conn))?
        {
            return Err(AppError::new("LAUNCH_BUSY", "close the running game first"));
        }
        {
            let mut busy = self
                .installing_ports
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !busy.insert(format!("emulator:{id}")) {
                return Err(AppError::new(
                    "INSTALL_BUSY",
                    format!("{} is already installing", def.name),
                ));
            }
        }
        struct Done<'a>(&'a Mutex<std::collections::HashSet<String>>, String);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&self.1);
            }
        }
        let _done = Done(&self.installing_ports, format!("emulator:{id}"));
        sink.emit(CoreEvent::ToolInstallStarted {
            tool_id: id.into(),
            channel: "appimage".into(),
        });
        match emulators::install(&self.paths, &def, &sink) {
            Ok(installed) => {
                self.set_setting(
                    &emulators::setting_key(id),
                    &serde_json::to_string(&installed)?,
                )?;
                self.set_setting(&emulators::latest_key(id), &installed.version)?;
                self.refresh_runners()?;
                sink.emit(CoreEvent::ToolInstallFinished {
                    tool_id: id.into(),
                    runner_id: Some(emulators::runner_id(id)),
                });
                sink.emit(CoreEvent::LibraryChanged);
                self.list_emulators()
            }
            Err(err) => {
                sink.emit(CoreEvent::ToolInstallFailed {
                    tool_id: id.into(),
                    message: err.message.clone(),
                });
                Err(err)
            }
        }
    }

    /// Start a persistent-status build job, independent of the requesting window.
    pub fn build_emulator(self: &Arc<Self>, id: &str) -> Result<()> {
        emulators::find(id)?;
        if !source_builds::supported(id) {
            return Err(AppError::new(
                "SOURCE_UNSUPPORTED",
                "No reviewed source recipe for this emulator",
            ));
        }
        if self.with_db(|db| db.running_session())?.is_some() {
            return Err(AppError::new("LAUNCH_BUSY", "close the running game first"));
        }
        let key = format!("emulator:{id}");
        let mut busy = self
            .installing_ports
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !busy.insert(key.clone()) {
            return Err(AppError::new(
                "INSTALL_BUSY",
                "This emulator is already being changed",
            ));
        }
        let cancel = match self.source_builds.reserve(&self.paths, id) {
            Ok(cancel) => cancel,
            Err(error) => {
                busy.remove(&key);
                return Err(error);
            }
        };
        drop(busy);
        let core = self.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            let sink: Arc<dyn EventSink> = core.hub();
            sink.emit(CoreEvent::ToolInstallStarted {
                tool_id: id.clone(),
                channel: "source".into(),
            });
            let result = (|| {
                let prepared = source_builds::build(&core.paths, &id, &cancel, &sink)?;
                // A game may have started during compilation. Keep it running and
                // leave the existing program alone rather than replacing it.
                if core.with_db(|db| db.running_session())?.is_some() {
                    return Err(AppError::new(
                        "LAUNCH_BUSY",
                        "Close the game and retry the build",
                    ));
                }
                if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(AppError::new(
                        "BUILD_CANCELLED",
                        "Build cancelled before promotion",
                    ));
                }
                let old = core.with_db(|db| emulators::installed(db, &id))?;
                source_builds::publish(&core.paths, &id, prepared, old.as_ref(), |installed| {
                    core.set_setting(
                        &emulators::setting_key(&id),
                        &serde_json::to_string(installed)?,
                    )
                })?;
                core.refresh_runners()?;
                Ok(())
            })();
            core.source_builds.finish(&core.paths, &id, &result);
            core.installing_ports
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&key);
            match result {
                Ok(()) => sink.emit(CoreEvent::ToolInstallFinished {
                    tool_id: id,
                    runner_id: None,
                }),
                Err(error) => sink.emit(CoreEvent::ToolInstallFailed {
                    tool_id: id,
                    message: error.message,
                }),
            }
            sink.emit(CoreEvent::LibraryChanged);
        });
        Ok(())
    }

    pub fn rollback_emulator(&self, id: &str) -> Result<Vec<emulators::EmulatorInfo>> {
        let busy = self
            .installing_ports
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if busy.contains(&format!("emulator:{id}")) {
            return Err(AppError::new(
                "INSTALL_BUSY",
                "Wait for the build to finish or cancel it",
            ));
        }
        if self.with_db(|db| db.running_session())?.is_some() {
            return Err(AppError::new("LAUNCH_BUSY", "close the running game first"));
        }
        source_builds::rollback(&self.paths, id, |installed| {
            self.set_setting(
                &emulators::setting_key(id),
                &serde_json::to_string(installed)?,
            )
        })?;
        drop(busy);
        self.refresh_runners()?;
        self.events.emit(CoreEvent::LibraryChanged);
        self.list_emulators()
    }

    pub fn emulator_profile(&self, id: &str) -> Result<profiles::Status> {
        if id != "duckstation" {
            return Err(AppError::new(
                "PROFILE_UNSUPPORTED",
                "Settings profiles currently support DuckStation only",
            ));
        }
        profiles::get(&emulators::config_home(&self.paths, id))
    }

    pub fn configure_emulator_profile(
        &self,
        id: &str,
        config: profiles::Config,
    ) -> Result<profiles::Status> {
        if id != "duckstation" {
            return Err(AppError::new(
                "PROFILE_UNSUPPORTED",
                "Settings profiles currently support DuckStation only",
            ));
        }
        let status = self.with_db(|db| {
            if db
                .list_sessions()?
                .iter()
                .any(|s| s.state == "running" && s.runner_id == emulators::runner_id(id))
            {
                return Err(AppError::new(
                    "PROFILE_BUSY",
                    "Close the running DuckStation game before changing its settings profile",
                ));
            }
            profiles::configure(&emulators::config_home(&self.paths, id), config)
        })?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(status)
    }

    /// Save what the user can configure for an emulator (extra launch arguments).
    pub fn configure_emulator(
        &self,
        id: &str,
        args: Vec<String>,
    ) -> Result<Vec<emulators::EmulatorInfo>> {
        emulators::find(id)?;
        self.with_db(|db| emulators::set_config(db, id, &args))?;
        self.refresh_runners()?;
        self.list_emulators()
    }

    /// Open an installed emulator's own window (not a game).
    pub fn open_emulator(&self, id: &str) -> Result<()> {
        self.require_ps3_setup_idle(id)?;
        let busy = self
            .installing_ports
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if busy.contains(&format!("emulator:{id}")) {
            return Err(AppError::new(
                "INSTALL_BUSY",
                "Wait for the emulator installation to finish",
            ));
        }
        let def = emulators::find(id)?;
        let installed = self
            .with_db(|db| emulators::installed(db, id))?
            .ok_or_else(|| {
                AppError::new("RUNNER_MISSING", format!("{} is not installed", def.name))
            })?;
        let cfg = self.with_db(|db| emulators::config(db, id))?;
        if id == "duckstation" {
            profiles::prepare(&emulators::config_home(&self.paths, id))?;
        }
        emulators::open(&self.paths, &def, &installed, &cfg)
    }

    /// Remove an emulator's program. `purge_data` also deletes its settings, saves and BIOS.
    /// Emulators the library needs but Marquee has not installed: those that run
    /// a system with a library folder, are integrated, and download from a link
    /// (source builds are never started automatically).
    pub fn needed_emulators(&self) -> Result<Vec<String>> {
        let systems: std::collections::HashSet<String> = self
            .snapshot()?
            .roots
            .into_iter()
            .map(|r| r.system)
            .collect();
        Ok(self
            .list_emulators()?
            .into_iter()
            .filter(|e| {
                e.integrated
                    && !e.source_build
                    && e.status == "not_installed"
                    && e.systems.iter().any(|s| systems.contains(s))
            })
            .map(|e| e.id)
            .collect())
    }

    /// Install every needed emulator, one after another; returns the ids installed.
    /// A failure stops the run and names the emulator.
    pub fn install_needed(&self, sink: Arc<dyn EventSink>) -> Result<Vec<String>> {
        let mut done = Vec::new();
        for id in self.needed_emulators()? {
            self.install_emulator(&id, Arc::clone(&sink))
                .map_err(|e| AppError::new(e.code.as_str(), format!("{id}: {}", e.message)))?;
            done.push(id);
        }
        Ok(done)
    }

    pub fn uninstall_emulator(
        &self,
        id: &str,
        purge_data: bool,
    ) -> Result<Vec<emulators::EmulatorInfo>> {
        self.require_ps3_setup_idle(id)?;
        let def = emulators::find(id)?;
        let busy = self
            .installing_ports
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if busy.contains(&format!("emulator:{id}")) {
            return Err(AppError::new(
                "INSTALL_BUSY",
                "Cancel the build and wait for it to stop before removing the emulator",
            ));
        }
        if self.with_db(|db| db.running_session())?.is_some() {
            return Err(AppError::new("LAUNCH_BUSY", "close the running game first"));
        }
        emulators::uninstall(&self.paths, &def, purge_data)?;
        self.with_db(|db| db.delete_runner(&emulators::runner_id(id)))?;
        for key in [emulators::setting_key(id), emulators::latest_key(id)] {
            self.set_setting(&key, "")?;
        }
        self.refresh_runners()?;
        self.events.emit(CoreEvent::LibraryChanged);
        self.list_emulators()
    }

    /// BIOS images Marquee holds, with the region read from each image.
    pub fn list_bios(&self) -> Result<Vec<bios::BiosFile>> {
        bios::list(&self.paths)
    }

    /// Copy every recognisable BIOS from a folder (or one file) into Marquee's own store.
    pub fn import_bios(&self, source: &std::path::Path) -> Result<bios::ImportReport> {
        let report = bios::import(&self.paths, source)?;
        self.refresh_runners()?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(report)
    }

    /// Delete every BIOS Marquee holds for `system` (`ps1` or `ps2`).
    pub fn remove_bios(&self, system: &str) -> Result<usize> {
        let removed = bios::remove(&self.paths, system)?;
        self.refresh_runners()?;
        self.events.emit(CoreEvent::LibraryChanged);
        Ok(removed)
    }

    /// Delete the PCSX2 Marquee installed. Settings, memory cards, saves and BIOS stay
    /// until removed on purpose.
    pub fn uninstall_pcsx2(&self) -> Result<Vec<Runner>> {
        self.uninstall_emulator("pcsx2", false)?;
        self.refresh_runners()
    }

    /// Known API keys and where each comes from. Never contains a secret value.
    pub fn list_keys(&self) -> Result<Vec<keys::KeyInfo>> {
        self.keys.list()
    }

    /// Save a key from Settings (an empty value clears it).
    pub fn set_key(&self, id: &str, value: &str) -> Result<Vec<keys::KeyInfo>> {
        self.keys.set(id, value)?;
        self.keys.list()
    }

    /// Forget the value saved in Marquee; one from the environment or `.env` stays.
    pub fn clear_key(&self, id: &str) -> Result<Vec<keys::KeyInfo>> {
        self.keys.clear(id)?;
        self.keys.list()
    }

    /// The real value, for features inside Marquee (never sent to the UI).
    pub fn key(&self, id: &str) -> Result<Option<String>> {
        self.keys.get(id)
    }

    /// Every event the core emits goes here; the window and the web server both read it.
    pub fn hub(&self) -> Arc<hub::EventHub> {
        Arc::clone(&self.events)
    }

    pub fn db_arc(&self) -> Arc<Mutex<Db>> {
        Arc::clone(&self.db)
    }
}

pub struct FnSink<F>(pub F)
where
    F: Fn(CoreEvent) + Send + Sync;

impl<F> EventSink for FnSink<F>
where
    F: Fn(CoreEvent) + Send + Sync,
{
    fn emit(&self, event: CoreEvent) {
        (self.0)(event);
    }
}

pub struct NoopSink;

impl EventSink for NoopSink {
    fn emit(&self, _event: CoreEvent) {}
}

#[cfg(test)]
mod tests;
