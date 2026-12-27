//! Library games on a private screen: Wolf's container, which owns the screen and the
//! stream, and the session of the game that `stage` puts on it. No desktop capture.
use super::stage;
use crate::db::now_rfc3339;
use crate::error::{AppError, Result};
use crate::model::{CoreEvent, Session, SessionState};
use crate::sessions::{EventSink, ProcessIdentity, STOP_GRACE};
use crate::source_builds::{run, valid_image};
use crate::Core;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(crate) const APP: &str = "Marquee library game";
const FILES: &[(&str, &[u8])] = &[
    (
        "Containerfile",
        include_bytes!("../../../../catalog/streaming/library/Containerfile"),
    ),
    (
        "library-entrypoint.py",
        include_bytes!("../../../../catalog/streaming/library/library-entrypoint.py"),
    ),
    (
        "library-game.py",
        include_bytes!("../../../../catalog/streaming/library/library-game.py"),
    ),
];
#[derive(Default)]
pub struct State {
    pub busy: bool,
    pub error: Option<AppError>,
    // A refused switch belongs to the requester, not the current viewer.
    error_device: Option<String>,
    // Only the worker for this host and game may touch the shared screen.
    current: Option<Launch>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Launch {
    host: String,
    session: String,
}

struct PreparedHost {
    data: PathBuf,
    launch: Launch,
    running: bool,
}

/// What was asked for, to tell the same request from another one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Plan {
    edition_id: String,
    runner_id: String,
    source: PathBuf,
    size: u64,
    mtime: i64,
    serial: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Owner {
    library: String,
    /// Names this start on the container's label.
    launch: String,
    // A host can be reused after its emulator exits. On the first play (and
    // for receipts from older versions) its unique launch ID is sufficient.
    #[serde(default)]
    session: Option<String>,
    plan: Plan,
    /// Started for a TV or phone: the ports are open to the home network, for callers
    /// with this certificate.
    #[serde(default)]
    devices: Option<String>,
}

impl Owner {
    fn identity(&self) -> Launch {
        Launch {
            host: self.launch.clone(),
            session: self.session.clone().unwrap_or_else(|| self.launch.clone()),
        }
    }

    fn reuse(&mut self, data: &Path, running: bool) -> Result<PreparedHost> {
        if !running {
            self.session = Some(uuid::Uuid::new_v4().to_string());
            write_json(&root(data).join("owner.json"), self)?;
        }
        Ok(PreparedHost {
            data: data.to_owned(),
            launch: self.identity(),
            running,
        })
    }

    fn check_stop(&self, expected: &str) -> Result<()> {
        if expected.is_empty() || self.session.as_ref().unwrap_or(&self.launch) != expected {
            return Err(stale_session());
        }
        Ok(())
    }
}

fn stale_session() -> AppError {
    AppError::new(
        "GAME_CHANGED",
        "The game session has changed. Check the current game and try again.",
    )
}

/// Where the picture goes.
#[derive(Clone, Copy, PartialEq)]
enum Screen {
    /// A viewer window on this computer.
    Here,
    /// One of the owner's paired devices, which connects by itself.
    Device,
}

pub(super) fn err(message: &str) -> AppError {
    AppError::new("HEADLESS", message)
}

/// What a failed streaming command printed, in words the owner can act on.
/// A taken port wins over the last line, which Podman words generically.
fn command_failure(said: &str) -> Option<String> {
    let lines: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let short = |line: &str| line.chars().take(300).collect::<String>();
    if let Some(line) = lines
        .iter()
        .find(|line| line.to_ascii_lowercase().contains("address already in use"))
    {
        // rootlessport: "127.0.0.1:47999:"; pasta: "127.0.0.1/47999:".
        let port = line
            .split_whitespace()
            .filter_map(|word| word.trim_end_matches(':').rsplit_once([':', '/']))
            .map(|(_, port)| port)
            .find(|port| !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()));
        let which = port.map_or("A streaming port".to_string(), |port| {
            format!("Port {port}")
        });
        return Some(format!(
            "{which} is in use by another program on this computer; close it and try again ({})",
            short(line)
        ));
    }
    lines.last().map(|line| short(line))
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn key(core: &Core) -> String {
    digest(core.paths.data_dir.to_string_lossy().as_bytes())
}
fn root(data: &Path) -> PathBuf {
    data.join("streaming/library")
}
fn name(data: &Path) -> String {
    format!(
        "marquee-library-{}",
        &digest(data.to_string_lossy().as_bytes())[..12]
    )
}
fn read_json(path: &Path) -> Result<Value> {
    let mut bytes = vec![];
    fs::File::open(path)?.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err(err("Streaming receipt exceeds its size limit"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}
fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    temp.write_all(&serde_json::to_vec_pretty(value)?)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| AppError::from(e.error))?;
    Ok(())
}
fn output(command: &mut Command) -> Result<String> {
    let file = tempfile::NamedTempFile::new()?;
    if let Err(error) = run(
        command,
        file.path(),
        &AtomicBool::new(false),
        Duration::from_secs(15),
    ) {
        // These commands have no build log; keep what the program said.
        let said = fs::read(file.path()).unwrap_or_default();
        return Err(match command_failure(&String::from_utf8_lossy(&said)) {
            Some(message) => err(&message),
            None => error,
        });
    }
    let bytes = fs::read(file.path())?;
    if bytes.len() > 65536 {
        return Err(err("Streaming command returned excessive output"));
    }
    String::from_utf8(bytes).map_err(|_| err("Invalid streaming command output"))
}
fn container(data: &Path) -> Result<Option<Value>> {
    let out = output(Command::new("podman").args([
        "container",
        "inspect",
        "--format",
        "{{json .}}",
        &name(data),
    ]));
    match out {
        Ok(out) => Ok(Some(serde_json::from_str(&out)?)),
        Err(_) => {
            // A failed inspect must not disguise an unavailable engine as a stopped host.
            output(Command::new("podman").args([
                "info",
                "--format",
                "{{.Host.Security.Rootless}} ",
            ]))?;
            Ok(None)
        }
    }
}
fn owner(data: &Path) -> Result<Option<Owner>> {
    let path = root(data).join("owner.json");
    if !path.exists() {
        return Ok(None);
    }
    // One from before a change of this format belongs to no running container.
    Ok(serde_json::from_value(read_json(&path)?).ok())
}
fn owned(core: &Core, data: &Path, container: &Value) -> Result<Owner> {
    let owner =
        owner(data)?.ok_or_else(|| err("This streaming container has no ownership receipt"))?;
    let labels = &container["Config"]["Labels"];
    if owner.library != key(core)
        || labels["io.marquee.integration"] != "library-stream-v1"
        || labels["io.marquee.headless.owner"] != owner.library
        || labels["io.marquee.headless.plan"] != owner.launch
    {
        return Err(err(
            "This streaming host belongs to another library or runtime",
        ));
    }
    Ok(owner)
}

fn watching() -> &'static Mutex<HashSet<String>> {
    static WATCHING: std::sync::OnceLock<Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    WATCHING.get_or_init(|| Mutex::new(HashSet::new()))
}

fn playing(lease: &Path) -> Result<bool> {
    let file = match fs::File::open(lease) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    match file.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(fs::TryLockError::WouldBlock) => Ok(true),
        Err(fs::TryLockError::Error(error)) => Err(error.into()),
    }
}

fn finish_stream_row(
    db: &Arc<Mutex<crate::db::Db>>,
    sink: Arc<dyn crate::sessions::EventSink>,
    row: crate::db::SessionRow,
    error: Option<&str>,
) -> Result<()> {
    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let Some(row) = guard
        .session_by_id(&row.id)?
        .filter(|current| current.state == "running")
    else {
        return Ok(());
    };
    let elapsed = row.duration_seconds.unwrap_or(0);
    let (state, error, credit) = if elapsed < crate::sessions::EARLY_EXIT_SECS {
        (
            "failed",
            error.or(Some("Streamed session ended before it stayed open")),
            false,
        )
    } else {
        ("ended", error, true)
    };
    guard.complete_session(&row.id, elapsed, None, state, error, credit)?;
    if let Ok(Some(row)) = guard.session_by_id(&row.id) {
        if let Ok(session) = crate::sessions::row_to_session(row) {
            if session.state == SessionState::Failed {
                sink.emit(CoreEvent::SessionFailed { session });
            } else {
                sink.emit(CoreEvent::SessionEnded { session });
            }
        }
    }
    Ok(())
}

fn spawn_stream_watch(
    db: Arc<Mutex<crate::db::Db>>,
    sink: Arc<dyn crate::sessions::EventSink>,
    lease: PathBuf,
    session_id: String,
    started_unix: i64,
) {
    {
        let mut watching = watching().lock().unwrap_or_else(|e| e.into_inner());
        if !watching.insert(session_id.clone()) {
            return;
        }
    }
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let guard = db.lock().unwrap_or_else(|e| e.into_inner());
            let row = match guard.session_by_id(&session_id) {
                Ok(Some(row)) if row.state == "running" => row,
                Ok(_) => break,
                Err(_) => continue,
            };
            match playing(&lease) {
                Ok(true) => {
                    let seconds =
                        (crate::unix_now() - started_unix).max(row.duration_seconds.unwrap_or(0));
                    if Some(seconds) != row.duration_seconds {
                        let _ = guard.checkpoint_session(&session_id, seconds);
                    }
                }
                Ok(false) => {
                    drop(guard);
                    if finish_stream_row(&db, Arc::clone(&sink), row, None).is_ok() {
                        break;
                    }
                }
                Err(_) => continue,
            }
        }
        watching()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&session_id);
    });
}

fn wolf_image(data: &Path) -> Result<Option<String>> {
    Ok(super::runtime::status(data)?
        .map(|receipt| receipt.image)
        .filter(|image| valid_image(image)))
}

fn base_image(data: &Path) -> Result<String> {
    wolf_image(data)?
        .filter(|image| output(Command::new("podman").args(["image", "exists", image])).is_ok())
        .ok_or_else(|| err("Prepare the streaming runtime first, on the Streaming page"))
}

fn build(data: &Path) -> Result<String> {
    let base = base_image(data)?;
    let mut hash = Sha256::new();
    hash.update(base.as_bytes());
    for (name, bytes) in FILES {
        hash.update(name);
        hash.update([0]);
        hash.update(bytes);
    }
    let hash = format!("{:x}", hash.finalize());
    let receipt_path = root(data).join("image.json");
    if let Ok(receipt) = read_json(&receipt_path) {
        if receipt["recipe"] == hash {
            if let Some(image) = receipt["image"].as_str().filter(|v| valid_image(v)) {
                if output(Command::new("podman").args(["image", "exists", image])).is_ok() {
                    return Ok(image.into());
                }
            }
        }
    }
    fs::create_dir_all(root(data))?;
    let context = tempfile::Builder::new()
        .prefix(".build-")
        .tempdir_in(root(data))?;
    for (name, bytes) in FILES {
        fs::write(context.path().join(name), bytes)?;
    }
    let image_file = context.path().join("image-id");
    run(
        Command::new("podman")
            .args([
                "build",
                "--pull=never",
                "--force-rm",
                "--layers",
                "--iidfile",
            ])
            .arg(&image_file)
            .arg("--build-arg")
            .arg(format!("BASE_IMAGE={base}"))
            .arg(context.path()),
        &root(data).join("build.log"),
        &AtomicBool::new(false),
        Duration::from_secs(300),
    )?;
    let image = fs::read_to_string(image_file)?.trim().to_string();
    if !valid_image(&image) {
        return Err(err("Invalid private-display image identity"));
    }
    write_json(
        &receipt_path,
        &json!({"image":image,"recipe":hash,"base":base}),
    )?;
    Ok(image)
}
fn render_device() -> Result<(PathBuf, bool)> {
    let mut nodes = vec![];
    for entry in fs::read_dir("/sys/class/drm")
        .map_err(|_| err("No render devices found"))?
        .flatten()
    {
        let node = entry.file_name().to_string_lossy().to_string();
        if !node.starts_with("renderD") {
            continue;
        }
        let nvidia = fs::read_link(entry.path().join("device/driver"))
            .is_ok_and(|p| p.file_name().is_some_and(|v| v == "nvidia"));
        let path = Path::new("/dev/dri").join(node);
        if path.exists() {
            nodes.push((path, nvidia));
        }
    }
    nodes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    nodes
        .into_iter()
        .next()
        .ok_or_else(|| err("No accessible render device found"))
}
fn require_stream_runner(runner: &crate::Runner) -> Result<()> {
    if runner.command.iter().any(|part| part.ends_with("flatpak")) {
        return Err(err(
            "A Flatpak emulator cannot be streamed; choose Marquee's own for this game",
        ));
    }
    Ok(())
}

pub(crate) fn require_device_runner(runner: &crate::Runner) -> Result<()> {
    require_stream_runner(runner)?;
    if !crate::runners::emulator_for_runner(&runner.id).is_some_and(|emulator| emulator.gamepad) {
        return Err(err("This emulator cannot use a device controller"));
    }
    Ok(())
}

impl Core {
    fn headless_plan(&self, id: &str, screen: Screen) -> Result<Plan> {
        self.with_db(|db| {
            let edition = db
                .edition_by_id(id)?
                .ok_or_else(|| err("Game is not in the library"))?;
            let media = crate::library::find_media_for_edition(db, id)?
                .ok_or_else(|| err("Game files are missing"))?;
            if !media.available || media.skip_reason.is_some() {
                return Err(err("Review the game files before streaming"));
            }
            let runner = crate::sessions::runner_for(db, id, &edition.system, &media)?;
            match screen {
                Screen::Here => require_stream_runner(&runner)?,
                Screen::Device => require_device_runner(&runner)?,
            }
            let metadata = fs::metadata(&media.path)?;
            let mtime = metadata
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| err("The game modification time is unsupported"))?
                .as_secs() as i64;
            Ok(Plan {
                edition_id: id.into(),
                runner_id: runner.id,
                source: media.path,
                size: metadata.len(),
                mtime,
                serial: media.serial,
            })
        })
    }
    fn headless_connection(&self) -> Result<super::controls::Connection> {
        let config = self.streaming_connection()?;
        config.validate()?;
        if config.socket
            != config
                .data_dir
                .join("streaming/wolf/state/runtime/wolf.sock")
        {
            return Err(err("Automatic headless launch needs the owned Wolf socket in the selected streaming folder"));
        }
        Ok(config)
    }
    pub(crate) fn headless_active(&self) -> Result<bool> {
        if self.headless.lock().unwrap_or_else(|e| e.into_inner()).busy {
            return Ok(true);
        }
        let c = self.streaming_connection()?;
        if owner(&c.data_dir)?.is_none() {
            return Ok(false);
        }
        if let Some(container) = container(&c.data_dir)? {
            owned(self, &c.data_dir, &container)?;
            if container["State"]["Running"] == true {
                return Ok(super::wolf::WolfClient::new(&c.socket)?
                    .inspect()
                    .map_or(true, |s| !s.sessions.is_empty()));
            }
        }
        Ok(false)
    }
    pub fn headless_status(&self, id: Option<&str>) -> Result<Value> {
        self.headless_status_for(id, None)
    }

    pub(crate) fn headless_status_for(
        &self,
        id: Option<&str>,
        device: Option<&str>,
    ) -> Result<Value> {
        let state = self.headless.lock().unwrap_or_else(|e| e.into_inner());
        let busy = state.busy;
        let error = state.error.clone().filter(|_| {
            device.is_none()
                || state.error_device.is_none()
                || state.error_device.as_deref() == device
        });
        drop(state);
        let plan = id.map(|id| self.headless_plan(id, Screen::Here));
        let supported = plan.as_ref().is_none_or(|p| p.is_ok());
        let c = self.headless_connection();
        let setup = c.as_ref().map_err(|e| e.clone()).and_then(|c| {
            base_image(&c.data_dir)?;
            if super::receiver::status(&c.data_dir)?.is_none() {
                return Err(err("Install the streaming viewer in Streaming setup"));
            }
            if !c
                .data_dir
                .join("streaming/wolf/state/config.toml")
                .is_file()
            {
                return Err(err("Set up and pair the private Wolf host first"));
            }
            Ok(())
        });
        let mut host_running = false;
        let mut game_running = false;
        let mut active = None;
        let mut session_id = None;
        let mut app_id = None;
        let mut host_error = None;
        if let Ok(c) = &c {
            if root(&c.data_dir).join("owner.json").exists() {
                match container(&c.data_dir).and_then(|info| {
                    info.map(|i| owned(self, &c.data_dir, &i).map(|o| (i, o)))
                        .transpose()
                }) {
                    Ok(Some((info, o))) if info["State"]["Running"] == true => {
                        host_running = true;
                        session_id = Some(o.identity().session);
                        active = Some(o.plan.edition_id);
                        match super::wolf::WolfClient::new(&c.socket)?.inspect() {
                            Ok(host) => {
                                game_running = !host.sessions.is_empty();
                                app_id =
                                    host.apps.into_iter().find(|a| a.title == APP).map(|a| a.id);
                            }
                            Err(e) => {
                                host_error = Some(e.message);
                                game_running = true;
                            }
                        }
                    }
                    Err(e) => host_error = Some(e.message),
                    _ => {}
                }
            }
        }
        let reason = plan
            .and_then(|p| p.err())
            .map(|e| e.message)
            .or_else(|| setup.as_ref().err().map(|e| e.message.clone()));
        Ok(
            json!({"supported":supported,"ready":supported && setup.is_ok(),"reason":reason,"busy":busy,"error":error,
            "host_running":host_running,"game_running":game_running,"active_edition_id":active,"session_id":session_id,"app_id":app_id,"host_error":host_error}),
        )
    }
    pub fn headless_launch(self: &Arc<Self>, id: &str) -> Result<()> {
        self.headless_launch_on(id, None)
    }

    pub(crate) fn headless_launch_for_device(
        self: &Arc<Self>,
        id: &str,
        device: &str,
    ) -> Result<()> {
        self.headless_launch_on(id, Some(device.to_owned()))
    }

    fn headless_launch_on(self: &Arc<Self>, id: &str, device: Option<String>) -> Result<()> {
        let screen = if device.is_some() {
            Screen::Device
        } else {
            Screen::Here
        };
        self.storage_move_ready()?;
        let _gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
        self.storage_move_ready()?;
        if self.with_db(|db| {
            Ok(db.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE state='running' AND mode='local')",
                [],
                |row| row.get::<_, bool>(0),
            )?)
        })? || self.with_db(|db| crate::port_sessions::has_running(&db.conn))?
        {
            return Err(err("Close the local game before starting a stream"));
        }
        let plan = self.headless_plan(id, screen)?;
        self.headless_connection()?;
        let mut state = self.headless.lock().unwrap_or_else(|e| e.into_inner());
        if state.busy {
            return Err(err("A headless operation is already running"));
        }
        state.busy = true;
        state.error = None;
        state.error_device = None;
        let core = Arc::clone(self);
        if let Err(e) = std::thread::Builder::new()
            .name("marquee-headless".into())
            .spawn(move || {
                let prepared = core.start_headless(&plan, screen);
                if let Some(host) = core.publish_host(prepared, device.as_deref()) {
                    core.put_on_screen(&host, &plan, screen);
                }
            })
        {
            state.busy = false;
            return Err(e.into());
        }
        Ok(())
    }

    // Setup reserves the launch slot until publication. A failed request must
    // neither revoke a viewer's turn nor install a new screen worker.
    fn publish_host(
        &self,
        result: Result<PreparedHost>,
        device: Option<&str>,
    ) -> Option<PreparedHost> {
        let _gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.headless.lock().unwrap_or_else(|e| e.into_inner());
        match result {
            Err(error) => {
                state.busy = false;
                state.error = Some(error);
                state.error_device = device.map(str::to_owned);
                None
            }
            Ok(host) => {
                state.current = Some(host.launch.clone());
                state.error = None;
                state.error_device = None;
                if let Some(device) = device {
                    self.take_device_turn(device);
                }
                // A device needs ready before it can connect. A reconnect
                // must never start another process if the first one exits.
                state.busy = device.is_none() && !host.running;
                (!host.running).then_some(host)
            }
        }
    }

    /// Starts the host, or finds it running for the same game.
    fn start_headless(&self, plan: &Plan, screen: Screen) -> Result<PreparedHost> {
        let c = self.headless_connection()?;
        let devices = match screen {
            Screen::Here => None,
            Screen::Device => Some(self.device_stream_certificate()?),
        };
        fs::create_dir_all(root(&c.data_dir))?;
        let _lease =
            crate::instance::InstanceLock::acquire(&root(&c.data_dir).join("operation.lock"))?;
        let info: Value = serde_json::from_str(&output(
            Command::new("podman").args(["info", "--format=json"]),
        )?)?;
        if info.pointer("/host/security/rootless") != Some(&json!(true)) {
            return Err(err("Headless launch requires rootless Podman"));
        }
        if screen == Screen::Here && super::receiver::status(&c.data_dir)?.is_none() {
            return Err(err("Install the reference viewer first"));
        }
        // Serialize host reuse and teardown with screen workers and child
        // cleanup. The potentially long image build needs only the busy slot.
        let gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
        let viewer = super::viewer::status(&c.data_dir)?;
        if let Some(info) = container(&c.data_dir)? {
            let mut o = owned(self, &c.data_dir, &info)?;
            if info["State"]["Running"] == true {
                let host = super::wolf::WolfClient::new(&c.socket)?.inspect()?;
                if o.plan == *plan {
                    // A host for this computer alone is closed to the network, and one from
                    // before a device was removed does not know the new certificate.
                    let reachable = screen == Screen::Here || o.devices == devices;
                    if !reachable && !host.sessions.is_empty() {
                        return Err(err(
                            "This game is already running for another screen; end it there first",
                        ));
                    }
                    if reachable {
                        let app = host
                            .apps
                            .iter()
                            .find(|a| a.title == APP)
                            .ok_or_else(|| err("Owned streaming app is missing"))?;
                        if screen == Screen::Here {
                            if viewer["running"] == true && viewer["app_id"] != app.id {
                                return Err(err(
                                    "Close the other viewer before reconnecting this game",
                                ));
                            }
                            if viewer["running"] != true {
                                self.streaming_open_viewer(app.id.clone())?;
                            }
                        }
                        let running = playing(&stage::lease(&c.data_dir))?;
                        if running {
                            self.start_stream_session(&c.data_dir, plan, None)?;
                        } else {
                            self.complete_stream_sessions(None)?;
                        }
                        let prepared = o.reuse(&c.data_dir, running)?;
                        if !running {
                            // Retire the last child before releasing the gate, even
                            // if its exit callback is still waiting for the lock.
                            self.retire_screen();
                        }
                        return Ok(prepared);
                    }
                }
                if viewer["running"] == true {
                    return Err(err(
                        "Close the current viewer before switching streamed games",
                    ));
                }
                if !host.sessions.is_empty() {
                    return Err(err(
                        "End the running streamed game before switching games or emulators",
                    ));
                }
                self.stop_owned_host(&c.data_dir)?;
                self.complete_stream_sessions(None)?;
            } else {
                self.complete_stream_sessions(Some("Streaming host is no longer running"))?;
                output(Command::new("podman").args(["rm", &name(&c.data_dir)]))?;
            }
        } else if super::wolf::WolfClient::new(&c.socket)?.inspect().is_ok() {
            return Err(err(
                "Another Wolf host is running; stop that host before using library headless mode",
            ));
        }
        if viewer["running"] == true {
            return Err(err(
                "Close the current viewer before starting a headless host",
            ));
        }
        self.retire_screen();
        drop(gate);
        let image = build(&c.data_dir)?;
        if self.headless_plan(&plan.edition_id, screen)? != *plan {
            return Err(err(
                "The game or selected emulator changed while preparing streaming; try again",
            ));
        }
        let launch = uuid::Uuid::new_v4().to_string();
        let state = c.data_dir.join("streaming/wolf/state");
        if !state.join("config.toml").is_file() {
            return Err(err("Set up and pair the private Wolf host first"));
        }
        let (render, nvidia) = render_device()?;
        let mut command = Command::new("podman");
        command.args([
            "run",
            "--detach",
            "--rm",
            "--pull=never",
            "--name",
            &name(&c.data_dir),
            "--userns=keep-id",
            "--cap-drop=all",
            "--security-opt=no-new-privileges",
            "--security-opt=label=disable",
        ]);
        if nvidia {
            command.arg("--device=nvidia.com/gpu=all");
        }
        command.arg(format!("--device={}", render.display()));
        command
            .arg("--label")
            .arg(format!("io.marquee.headless.owner={}", key(self)));
        command
            .arg("--label")
            .arg(format!("io.marquee.headless.plan={launch}"));
        if state.to_string_lossy().contains([':', ',']) {
            return Err(err("The streaming folder's path cannot contain ':' or ','"));
        }
        command
            .arg("--volume")
            .arg(format!("{}:/state:rw", state.display()));
        for var in ["WOLF_RENDER_NODE", "WOLF_ENCODER_NODE"] {
            command
                .arg("--env")
                .arg(format!("{var}={}", render.display()));
        }
        command.args(["--env", "WOLF_USE_ZERO_COPY=FALSE"]);
        if let Some(certificate) = &devices {
            command
                .arg("--env")
                .arg(format!("MARQUEE_DEVICES={certificate}"));
            // Their controllers become virtual ones of this computer, where the game finds
            // them. Mouse, keyboard and touch stay inside the private display.
            let pads = Path::new("/dev/uinput");
            if fs::OpenOptions::new().write(true).open(pads).is_ok() {
                command.args(["--device=/dev/uinput", "--volume=/dev/input:/dev/input:ro"]);
            }
        }
        for (port, proto) in [
            (47984, "tcp"),
            (47989, "tcp"),
            (48010, "tcp"),
            (47999, "udp"),
            (48100, "udp"),
            (48200, "udp"),
        ] {
            let address = if screen == Screen::Device {
                ""
            } else {
                "127.0.0.1:"
            };
            command
                .arg("--publish")
                .arg(format!("{address}{port}:{port}/{proto}"));
        }
        command.arg(image);
        let receipt = Owner {
            library: key(self),
            launch,
            session: None,
            plan: plan.clone(),
            devices,
        };
        write_json(&root(&c.data_dir).join("owner.json"), &receipt)?;
        stage::close(&c.data_dir);
        output(&mut command)?;
        for _ in 0..60 {
            if let Ok(host) = super::wolf::WolfClient::new(&c.socket)?.inspect() {
                if let Some(app) = host.apps.into_iter().find(|a| a.title == APP) {
                    if screen == Screen::Here {
                        self.streaming_open_viewer(app.id)?;
                    }
                    return Ok(PreparedHost {
                        data: c.data_dir,
                        launch: receipt.identity(),
                        running: false,
                    });
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(err(
            "The owned host did not become ready; inspect its container log before retrying",
        ))
    }
    pub fn headless_stop(&self) -> Result<()> {
        self.stop_headless(None)
    }

    pub(crate) fn headless_stop_for_device(&self, session: &str) -> Result<()> {
        if session.is_empty() {
            return Err(stale_session());
        }
        self.stop_headless(Some(session))
    }

    fn stop_headless(&self, expected: Option<&str>) -> Result<()> {
        let _gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
        if self.headless.lock().unwrap_or_else(|e| e.into_inner()).busy {
            return Err(err("Wait for headless setup to finish before stopping it"));
        }
        let c = self.headless_connection()?;
        if let Some(info) = container(&c.data_dir)? {
            let receipt = owned(self, &c.data_dir, &info)?;
            if let Some(expected) = expected {
                receipt.check_stop(expected)?;
            }
            if super::viewer::status(&c.data_dir)?["running"] == true {
                super::viewer::disconnect(&c.data_dir)?;
            }
            self.stop_owned_host(&c.data_dir)?;
        } else if expected.is_some() {
            return Err(stale_session());
        } else {
            self.retire_screen();
        }
        self.complete_stream_sessions(None)
    }

    fn retire_screen(&self) {
        self.headless
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .current = None;
    }

    // The child reaper cannot take the gate during a stop. Finish cleanup
    // here before another host can reuse the same screen and controllers.
    fn stop_owned_host(&self, data: &Path) -> Result<()> {
        self.close_streamed_game(data)?;
        output(Command::new("podman").args(["stop", "--time", "10", &name(data)]))?;
        self.retire_screen();
        stage::end_containers(data);
        stage::close(data);
        Ok(())
    }

    /// Devices were turned off or removed: the host for them stops, or lets nobody new
    /// in while a game runs in it.
    pub(crate) fn close_device_host(&self) -> Result<()> {
        let Ok(c) = self.headless_connection() else {
            return Ok(());
        };
        if !owner(&c.data_dir)?.is_some_and(|owner| owner.devices.is_some())
            || container(&c.data_dir)?.is_none()
        {
            return Ok(());
        }
        if self.headless_active()? {
            super::wolf::WolfClient::new(&c.socket)?.unpair_devices()
        } else {
            self.headless_stop()
        }
    }

    /// Waits for the screen, which is there once something shows it, and starts the game.
    fn put_on_screen(self: &Arc<Self>, host: &PreparedHost, plan: &Plan, on: Screen) {
        let seconds = match on {
            Screen::Here => 30,
            Screen::Device => 120,
        };
        for tick in 0..=seconds * 4 {
            if tick > 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            let _gate = self.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
            let state = self.headless.lock().unwrap_or_else(|e| e.into_inner());
            if state.current.as_ref() != Some(&host.launch) {
                return;
            }
            // A new launch has reserved the slot but may still be rejected.
            if on == Screen::Device && state.busy {
                continue;
            }
            drop(state);
            let result = if tick < seconds * 4 {
                self.try_screen(&host.data, plan, &host.launch, tick % 8 == 7)
            } else if on == Screen::Here {
                Err(err("The viewer did not open the game's screen within 30 seconds; reconnect to retry"))
            } else {
                return;
            };
            if matches!(result, Ok(false)) {
                continue;
            }
            let mut state = self.headless.lock().unwrap_or_else(|e| e.into_inner());
            state.busy = false;
            if let Err(error) = result {
                stage::close(&host.data);
                state.error = Some(error);
                state.error_device = None;
            }
            return;
        }
    }

    /// Called under the launch gate. False means the viewer has yet to connect.
    fn try_screen(
        self: &Arc<Self>,
        data: &Path,
        plan: &Plan,
        launch: &Launch,
        check_host: bool,
    ) -> Result<bool> {
        if playing(&stage::lease(data))? {
            self.start_stream_session(data, plan, None)?;
            return Ok(true);
        }
        let Some(screen) = stage::screen(data)? else {
            return Ok(check_host && container(data)?.is_none());
        };
        self.before_launch(&plan.edition_id)?;
        let (emulator, extra) = crate::runners::emulator_for_runner(&plan.runner_id)
            .map(|emulator| (emulator.id, emulator.stream_args))
            .unwrap_or_default();
        let game = self.with_db(|db| {
            crate::sessions::prepare(
                db,
                &plan.edition_id,
                &extra,
                true,
                Some(&self.paths.pcsx2_xdg_config()),
                Some(&self.paths.data_dir),
            )
        })?;
        if let Some(home) = game
            .argv
            .iter()
            .find_map(|a| a.strip_prefix("XDG_CONFIG_HOME="))
        {
            crate::pads::for_stream(&emulator, Path::new(home))?;
        }
        let log = self.paths.data_dir.join("logs/launch/streamed.log");
        // One from before Marquee itself was closed.
        stage::end_containers(data);
        let mut child = stage::start(data, &screen, &game.argv, game.xdg_config.as_deref(), &log)?;
        let started = std::time::Instant::now();
        let core = Arc::clone(self);
        let folder = data.to_path_buf();
        let launch = launch.clone();
        let identity = ProcessIdentity::read(child.id());
        std::thread::spawn(move || {
            let pid = child.id();
            let _ = child.wait();
            let early = started.elapsed().as_secs() < crate::sessions::EARLY_EXIT_SECS as u64;
            let stopped = crate::sessions::take_stop(pid).is_some();
            let _gate = core.headless_gate.lock().unwrap_or_else(|e| e.into_inner());
            let current = core
                .headless
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .current
                .clone();
            if current.as_ref() != Some(&launch) {
                return;
            }
            stage::end_containers(&folder);
            stage::close(&folder);
            if early && !stopped {
                let message = crate::sessions::with_log("The game closed at once", &log);
                let mut state = core.headless.lock().unwrap_or_else(|e| e.into_inner());
                state.error = Some(err(&message));
                state.error_device = None;
            }
        });
        self.start_stream_session(data, plan, identity)?;
        Ok(true)
    }

    /// Asks the game to close and waits for it, so that it can write its saves.
    fn close_streamed_game(&self, data: &Path) -> Result<()> {
        let lease = stage::lease(data);
        if !playing(&lease)? {
            return Ok(());
        }
        let identity = self.with_db(|db| {
            let sessions = db.list_sessions()?;
            let Some(row) = sessions
                .iter()
                .find(|row| row.state == "running" && row.mode == "stream")
            else {
                return Ok(None);
            };
            Ok(db
                .session_process(&row.id)?
                .and_then(|raw| serde_json::from_str::<ProcessIdentity>(&raw).ok()))
        })?;
        let Some(identity) = identity else {
            return Ok(());
        };
        crate::sessions::stop_process(identity, false, STOP_GRACE);
        let until = std::time::Instant::now() + STOP_GRACE + Duration::from_secs(1);
        while playing(&lease)? && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }

    fn start_stream_session(
        &self,
        data: &Path,
        plan: &Plan,
        identity: Option<ProcessIdentity>,
    ) -> Result<()> {
        let (edition_id, runner_id) = (plan.edition_id.as_str(), plan.runner_id.as_str());
        let lease = stage::lease(data);
        let sessions = self.with_db(crate::sessions::list)?;
        if let Some(existing) = sessions.iter().find(|session| {
            session.state == SessionState::Running
                && session.mode == "stream"
                && session.edition_id == edition_id
                && session.runner_id == runner_id
        }) {
            spawn_stream_watch(
                self.db_arc(),
                self.hub(),
                lease,
                existing.id.clone(),
                crate::history::unix_of(&existing.started_at).unwrap_or(crate::unix_now()),
            );
            return Ok(());
        }
        self.complete_stream_sessions(None)?;
        let session_id = uuid::Uuid::new_v4().to_string();
        let started = now_rfc3339();
        self.with_db(|db| {
            db.insert_session_with_mode(
                &session_id,
                edition_id,
                runner_id,
                &started,
                "running",
                "stream",
            )?;
            match &identity {
                Some(identity) => db.bind_process(&session_id, &serde_json::to_string(identity)?),
                None => Ok(()),
            }
        })?;
        let session = Session {
            id: session_id.clone(),
            edition_id: edition_id.to_string(),
            runner_id: runner_id.to_string(),
            started_at: started.clone(),
            ended_at: None,
            duration_seconds: None,
            exit_code: None,
            state: SessionState::Running,
            error: None,
            port_id: None,
            mode: "stream".into(),
        };
        self.hub().emit(CoreEvent::SessionStarted { session });
        spawn_stream_watch(
            self.db_arc(),
            self.hub(),
            lease,
            session_id,
            crate::history::unix_of(&started).unwrap_or(crate::unix_now()),
        );
        Ok(())
    }

    fn complete_stream_sessions(&self, error: Option<&str>) -> Result<()> {
        let rows = self.with_db(|db| db.list_sessions())?;
        for row in rows
            .into_iter()
            .filter(|row| row.state == "running" && row.mode == "stream")
        {
            finish_stream_row(&self.db_arc(), self.hub(), row, error)?;
        }
        Ok(())
    }
}

impl Core {
    /// Whether the game on the private screen still runs. The stream goes on without it.
    pub(crate) fn streamed_game_runs(&self) -> Result<bool> {
        playing(&stage::lease(&self.streaming_connection()?.data_dir))
    }
}

// Receipts and profile locks live in the configured streaming directory.
fn recovered_lease(core: &Core, row: &crate::db::SessionRow) -> Result<Option<PathBuf>> {
    let data = core.streaming_connection()?.data_dir;
    let ours = owner(&data)?.is_some_and(|owner| {
        owner.library == key(core)
            && owner.plan.edition_id == row.edition_id
            && owner.plan.runner_id == row.runner_id
    });
    if !ours {
        return Ok(None);
    }
    let lease = stage::lease(&data);
    Ok(playing(&lease)?.then_some(lease))
}

pub fn recover_stream(core: &Core) -> Result<()> {
    let rows = core.with_db(|db| db.list_sessions())?;
    for row in rows
        .into_iter()
        .filter(|row| row.state == "running" && row.mode == "stream")
    {
        let active_lease = recovered_lease(core, &row);
        let reason = match &active_lease {
            Err(error) => format!(
                "Stream recovery could not verify the emulator: {}",
                error.message
            ),
            _ => "The streamed game ended while Marquee was closed".into(),
        };
        if let Ok(Some(lease)) = active_lease {
            spawn_stream_watch(
                core.db_arc(),
                core.hub(),
                lease,
                row.id.clone(),
                crate::history::unix_of(&row.started_at).unwrap_or(crate::unix_now()),
            );
        } else {
            finish_stream_row(&core.db_arc(), core.hub(), row, Some(&reason))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_taken_port_names_the_port_instead_of_a_build_log() {
        let said =
            "\nError: rootlessport listen udp 127.0.0.1:47999: bind: address already in use\n";
        let message = command_failure(said).unwrap();
        assert!(
            message.starts_with("Port 47999 is in use by another program"),
            "{message}"
        );
        let pasta = "Error: pasta failed with exit code 1:\nListen failed for HOST UDP port 127.0.0.1/47999: Address already in use\nCouldn't listen on requested ports\n\n";
        let message = command_failure(pasta).unwrap();
        assert!(
            message.starts_with("Port 47999 is in use by another program"),
            "{message}"
        );
        assert_eq!(command_failure("  \n").as_deref(), None);
        assert_eq!(
            command_failure("Error: no such image\n").as_deref(),
            Some("Error: no such image")
        );
    }

    use super::*;
    // Managed emulators are Linux programs, started through `env`.
    #[cfg(unix)]
    #[test]
    fn plans_follow_saved_runner_and_revalidate_identity_without_running_code() {
        let temp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(temp.path().join("data")), false).unwrap());
        let games = temp.path().join("games");
        fs::create_dir(&games).unwrap();
        let iso = games.join("Game's $(name).iso");
        fs::write(&iso, marquee_media::xbox360::test_disc()).unwrap();
        core.add_root("xbox360", games, None).unwrap();
        core.scan(None, None).unwrap();
        core.with_db(|db| {
            db.upsert_runner(
                "runner.xenia.marquee",
                "emulator",
                "Xenia",
                &["/usr/bin/true".into()],
                crate::model::BiosState::Unverified,
                None,
                "marquee",
            )
        })
        .unwrap();
        let id = core.snapshot().unwrap().editions[0].id.clone();
        let plan = core.headless_plan(&id, Screen::Here).unwrap();
        assert_eq!(plan.source, iso);
        assert_eq!(plan.serial.as_deref(), Some("53450841"));
        assert_eq!(core.headless_plan(&id, Screen::Here).unwrap(), plan);
        // The host's own Flatpaks cannot be put into the sandbox.
        let runner = |command: &str| {
            core.with_db(|db| {
                db.upsert_runner(
                    "runner.xenia.marquee",
                    "emulator",
                    "Xenia",
                    &[command.into()],
                    crate::model::BiosState::Unverified,
                    None,
                    "marquee",
                )
            })
        };
        runner("/usr/bin/flatpak").unwrap();
        assert!(core
            .headless_plan(&id, Screen::Here)
            .unwrap_err()
            .message
            .contains("Flatpak"));
        runner("/usr/bin/true").unwrap();
        fs::write(&iso, b"damaged").unwrap();
        assert!(core.headless_plan(&id, Screen::Here).is_err());
        assert_eq!(
            crate::api::dispatch(&core, "headless_stop", json!({}))
                .unwrap_err()
                .code,
            "STREAMING_CONFIRM"
        );
    }
    #[test]
    fn ownership_never_adopts_an_unrelated_container() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("data")), false).unwrap();
        let data = temp.path().join("streaming");
        write_json(
            &root(&data).join("owner.json"),
            &Owner {
                library: key(&core),
                launch: "plan".into(),
                session: None,
                plan: plan("game"),
                devices: None,
            },
        )
        .unwrap();
        let info = json!({"Config":{"Labels":{"io.marquee.integration":"library-stream-v1","io.marquee.headless.owner":key(&core),"io.marquee.headless.plan":"plan"}}});
        assert!(owned(&core, &data, &info).is_ok());
        let mut foreign = info.clone();
        foreign["Config"]["Labels"]["io.marquee.headless.owner"] = json!("another-library");
        assert!(owned(&core, &data, &foreign).is_err());
        let mut wrong = info;
        wrong["Config"]["Labels"]["io.marquee.headless.plan"] = json!("another-plan");
        assert!(owned(&core, &data, &wrong).is_err());
    }
    fn plan(edition: &str) -> Plan {
        Plan {
            edition_id: edition.into(),
            runner_id: "runner.fake".into(),
            source: "/fixture.md".into(),
            size: 512,
            mtime: 0,
            serial: None,
        }
    }

    #[test]
    fn delayed_stop_cannot_end_a_replacement_or_a_replay() {
        let temp = tempfile::tempdir().unwrap();
        let mut receipt = Owner {
            library: "library".into(),
            launch: "original".into(),
            session: None,
            plan: plan("a"),
            devices: None,
        };
        let confirmed = receipt.identity().session;
        receipt.check_stop(&confirmed).unwrap();
        let handoff = receipt.reuse(temp.path(), true).unwrap();
        assert_eq!(handoff.launch.session, confirmed);
        let replay = receipt.reuse(temp.path(), false).unwrap();
        assert_ne!(replay.launch.session, confirmed);
        let saved = owner(temp.path()).unwrap().unwrap();
        assert_eq!(
            saved.check_stop(&confirmed).unwrap_err().code,
            "GAME_CHANGED"
        );
        saved.check_stop(&replay.launch.session).unwrap();
        let replacement = Owner {
            launch: "replacement".into(),
            plan: plan("b"),
            session: None,
            ..receipt
        };
        assert!(replacement.check_stop(&confirmed).is_err());
        assert!(replacement.check_stop(&replay.launch.session).is_err());
    }

    #[test]
    fn stale_worker_cannot_touch_a_new_screen_or_record_its_game() {
        let temp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(temp.path().join("data")), true).unwrap());
        let data = temp.path().join("host");
        let prepare = |id: &str| {
            core.publish_host(
                Ok(PreparedHost {
                    data: data.clone(),
                    launch: Launch {
                        host: id.into(),
                        session: id.into(),
                    },
                    running: false,
                }),
                Some("tv"),
            )
            .unwrap()
        };
        let first = prepare("a");
        let next = prepare("b");
        let lease = stage::lease(&data);
        fs::create_dir_all(lease.parent().unwrap()).unwrap();
        let screen = lease.with_file_name("screen.json");
        fs::write(&screen, b"new screen").unwrap();
        // An old worker must not even parse or remove the replacement's screen.
        core.put_on_screen(&first, &plan("a"), Screen::Device);
        assert!(screen.exists());
        assert!(core.headless.lock().unwrap().error.is_none());
        core.with_db(|db| {
            db.conn.execute_batch(
                "INSERT INTO editions(id,system,scan_title,imported_at) VALUES
                ('a','ps2','A','2026-01-01'),('b','ps2','B','2026-01-01');",
            )?;
            Ok(())
        })
        .unwrap();
        let holder = fs::File::create(lease).unwrap();
        holder.lock().unwrap();
        core.put_on_screen(&first, &plan("a"), Screen::Device);
        core.put_on_screen(&next, &plan("b"), Screen::Device);
        let rows = core.with_db(|db| db.list_sessions()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].edition_id, "b");
    }

    #[test]
    fn failed_host_setup_keeps_the_existing_viewer() {
        let temp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(temp.path().join("data")), true).unwrap());
        let here = || {
            crate::device_games::command(&core, "tv", "game_here", &json!({}))
                .unwrap()
                .unwrap()
        };
        core.take_device_turn("tv");
        assert_eq!(here()["here"], true);
        core.headless.lock().unwrap().busy = true;
        assert!(core
            .publish_host(Err(err("game already running")), Some("phone"))
            .is_none());
        assert_eq!(here()["here"], true);
        assert!(here()["next"].is_null());
        let status = |who| {
            crate::device_games::command(&core, who, "game_state", &json!({}))
                .unwrap()
                .unwrap()
        };
        assert!(status("tv")["error"].is_null());
        assert_eq!(status("phone")["error"], "game already running");
    }

    #[test]
    fn device_stop_requires_a_session_even_when_idle() {
        let temp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(temp.path().join("data")), true).unwrap());
        let error = crate::device_games::command(&core, "phone", "game_stop", &json!({}))
            .unwrap()
            .unwrap_err();
        assert_eq!(error.code, "GAME_CHANGED");
    }

    #[test]
    fn a_receipt_from_before_this_format_owns_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let old = json!({"library":"l","edition_id":"game","runner_id":"runner","plan":"plan"});
        write_json(&root(temp.path()).join("owner.json"), &old).unwrap();
        assert!(owner(temp.path()).unwrap().is_none());
    }

    #[test]
    fn busy_headless_start_blocks_local_launch_without_contacting_a_host() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("data")), true).unwrap();
        core.headless.lock().unwrap().busy = true;
        assert_eq!(
            core.launch("missing", &[], core.hub()).unwrap_err().code,
            "LAUNCH_BUSY"
        );
        assert!(core.headless_stop().is_err());
    }

    #[test]
    fn streamed_session_lifecycle_credits_playtime() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("data")), true).unwrap();
        core.with_db(|db| {
            db.conn.execute(
                "INSERT INTO editions(id,system,scan_title,imported_at) VALUES('edition','ps2','Game','2026-01-01')",
                [],
            )?;
            db.insert_session_with_mode(
                "stream-1",
                "edition",
                "runner.fake",
                "2026-01-01T00:00:00Z",
                "running",
                "stream",
            )?;
            db.checkpoint_session("stream-1", 120)
        })
        .unwrap();
        recover_stream(&core).unwrap();
        let snap = core.snapshot().unwrap();
        let session = snap
            .sessions
            .iter()
            .find(|session| session.id == "stream-1")
            .unwrap();
        assert_eq!(session.mode, "stream");
        assert_eq!(session.state, SessionState::Ended);
        assert_eq!(
            snap.editions
                .iter()
                .find(|edition| edition.id == "edition")
                .unwrap()
                .playtime_seconds,
            120
        );
        assert_eq!(core.game_sessions("edition").unwrap().stream_seconds, 120);
    }

    #[test]
    fn refused_headless_launch_does_not_insert_a_stream_session() {
        let temp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(temp.path().join("data")), true).unwrap());
        core.with_db(|db| {
            db.conn.execute(
                "INSERT INTO editions(id,system,scan_title,imported_at) VALUES('edition','ps2','Game','2026-01-01')",
                [],
            )?;
            db.insert_session(
                "session",
                "edition",
                "runner.fake",
                "2026-01-01T00:00:00Z",
                "running",
            )
        })
        .unwrap();
        let err = core.headless_launch("edition").unwrap_err();
        assert!(err.message.contains("Close the local game"));
        let sessions = core.with_db(crate::sessions::list).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].mode, "local");
    }

    #[test]
    fn recovery_and_reconnect_use_the_active_games_streaming_folder() {
        let temp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(temp.path().join("library")), true).unwrap());
        let data = temp.path().join("stream");
        let plan = plan("edition");
        write_json(
            &root(&data).join("owner.json"),
            &Owner {
                library: key(&core),
                launch: "test".into(),
                session: None,
                plan: plan.clone(),
                devices: None,
            },
        )
        .unwrap();
        let lease = stage::lease(&data);
        fs::create_dir_all(lease.parent().unwrap()).unwrap();
        let holder = fs::File::create(&lease).unwrap();
        holder.lock().unwrap();
        core.with_db(|db| {
            db.set_setting("streaming.local_connection", &json!({"data_dir":data,"socket":data.join("streaming/wolf/state/runtime/wolf.sock")}).to_string())?;
            db.conn.execute("INSERT INTO editions(id,system,scan_title,imported_at) VALUES('edition','genesis','Game','2026-01-01')", [])?;
            db.insert_session_with_mode("session", "edition", "runner.fake", &now_rfc3339(), "running", "stream")
        }).unwrap();
        recover_stream(&core).unwrap();
        let mut receipt = owner(&data).unwrap().unwrap();
        let host = receipt.reuse(&data, true).unwrap();
        assert_eq!(host.launch.session, "test");
        assert!(core.publish_host(Ok(host), Some("tv")).is_none());
        core.start_stream_session(&data, &plan, None).unwrap();
        let rows = core.with_db(|db| db.list_sessions()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, "running");
        // The public entry point now reaches media validation past the local-session gate.
        assert_eq!(
            core.headless_launch("edition").unwrap_err().message,
            "Game files are missing"
        );
        drop(holder);
        for _ in 0..40 {
            if core.with_db(|db| db.running_session()).unwrap().is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("stream watcher did not finish");
    }

    #[test]
    fn session_tracking_requires_a_live_emulator_lock() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("playing.lock");
        assert!(!playing(&path).unwrap());
        let holder = fs::File::create(&path).unwrap();
        holder.lock().unwrap();
        assert!(playing(&path).unwrap());
        drop(holder);
        assert!(!playing(&path).unwrap());
    }
}
