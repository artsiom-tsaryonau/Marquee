//! Other devices of the owner (a TV, a phone) on the home network.
//!
//! Off until it is turned on. A device pairs once with a short code shown here and
//! then holds its own secret, of which only a hash is stored. It can browse and play
//! films, music and pictures ([`ALLOWED`]) and nothing else, and it can be removed.
//! The connection is encrypted with a certificate made on this computer; the device
//! keeps its fingerprint, and both screens show the start of it while pairing.

use crate::error::{AppError, Result};
use crate::model::CoreEvent;
use crate::server::{self, Reply};
use crate::sessions::EventSink;
use crate::Core;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::Path;
use std::sync::{Arc, MutexGuard, Weak};
use std::time::{Duration, Instant};
use tiny_http::{Method, Request};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::{self, pki_types};
use tokio_rustls::TlsAcceptor;

mod door;
use door::Door;

pub(crate) const PORT: u16 = 47830;
const CODE_LIFE: Duration = Duration::from_secs(180);
const CODE_TRIES: u8 = 5;
const MAX_DEVICES: usize = 32;
const MAX_CONNECTIONS: usize = 128;
const SETTING: &str = "devices_on";

/// What a paired device may ask for. Everything else is refused, including all
/// commands added later.
const ALLOWED: &[&str] = &[
    "film_marks",
    "film_speech",
    "film_tracks",
    "films",
    "films_position",
    "films_watched",
    "media_collections",
    "media_position",
    "music_albums",
];

pub(crate) fn ensure_tables(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS paired_devices(id TEXT PRIMARY KEY,name TEXT NOT NULL,
            secret_hash TEXT NOT NULL UNIQUE,paired_at INTEGER NOT NULL,seen_at INTEGER NOT NULL);",
    )?;
    Ok(())
}

#[derive(Default)]
pub(crate) struct State {
    service: Option<Service>,
    code: Option<Code>,
}

/// A TV's code must not let a computer in, which may ask for other things.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeFor {
    Device,
    Computer,
}

struct Code {
    who: CodeFor,
    digits: String,
    made: Instant,
    tries: u8,
}

struct Service {
    port: u16,
    fingerprint: String,
    runtime: Option<tokio::runtime::Runtime>,
    http: Arc<tiny_http::Server>,
    /// Asks the other computers for their games; ends with this.
    computers: std::sync::mpsc::Sender<()>,
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
        self.http.unblock();
    }
}

#[derive(Serialize, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub paired_at: i64,
    pub seen_at: i64,
}

#[derive(Serialize, Debug)]
pub struct Devices {
    pub on: bool,
    /// Why it is not running although it is on.
    pub error: String,
    /// `192.168.1.20:47830`, to type on a device.
    pub address: String,
    /// Shown on both screens while pairing.
    pub check: String,
    pub code: Option<String>,
    pub code_seconds: u64,
    pub devices: Vec<Device>,
}

fn err(message: impl Into<String>) -> AppError {
    AppError::new("DEVICES", message.into())
}

fn hash(secret: &str) -> String {
    format!("{:x}", Sha256::digest(format!("marquee-device:{secret}")))
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() as i64)
}

/// The address this computer uses on its network. Connecting a UDP socket only picks
/// a route; nothing is sent.
pub(crate) fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    marquee_torrent::is_local_ip(ip).then_some(ip)
}

/// Six even digits from the system's random source.
fn new_code() -> String {
    loop {
        let bytes = uuid::Uuid::new_v4().into_bytes();
        let number = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        // Values past the last whole million would make some codes likelier.
        if number < 4_294_000_000 {
            return format!("{:06}", number % 1_000_000);
        }
    }
}

pub(crate) fn private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    use marquee_platform::OpenOptionsExt;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true).mode(0o600);
    let mut file = options.open(path)?;
    marquee_platform::restrict(path)?;
    file.write_all(bytes)?;
    Ok(())
}

/// The certificate and private key in this folder, made once.
pub(crate) fn certificate(folder: &Path) -> Result<(Vec<u8>, Vec<u8>)> {
    let (public, private) = (folder.join("certificate.der"), folder.join("key.der"));
    if let (Ok(certificate), Ok(key)) = (fs::read(&public), fs::read(&private)) {
        return Ok((certificate, key));
    }
    fs::create_dir_all(folder)?;
    let made = rcgen::generate_simple_self_signed(vec!["marquee.local".to_string()])
        .map_err(|e| err(e.to_string()))?;
    let (certificate, key) = (made.cert.der().to_vec(), made.signing_key.serialize_der());
    private_file(&private, &key)?;
    private_file(&public, &certificate)?;
    Ok((certificate, key))
}

fn encryption(certificate: Vec<u8>, key: Vec<u8>) -> Result<TlsAcceptor> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .and_then(|config| {
            config.with_no_client_auth().with_single_cert(
                vec![pki_types::CertificateDer::from(certificate)],
                pki_types::PrivatePkcs8KeyDer::from(key).into(),
            )
        })
        .map_err(|e| err(e.to_string()))?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

/// Take connections from the home network, decrypt them and pass them to the HTTP
/// server behind `door`. A slow or silent caller holds up nobody else.
async fn accept(listener: TcpListener, tls: TlsAcceptor, door: Arc<Door>) {
    let places = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        let Ok(place) = Arc::clone(&places).acquire_owned().await else {
            return;
        };
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => {
                // Out of file handles, for example: do not spin.
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        if !marquee_torrent::is_local_ip(peer.ip()) {
            continue;
        }
        let (tls, door) = (tls.clone(), Arc::clone(&door));
        tokio::spawn(async move {
            let _place = place;
            let _ = pass_on(stream, tls, &door).await;
        });
    }
}

/// Answer a device that asks the home network where Marquee is, so that nobody has to
/// type an address on a TV. It says only that Marquee is here and on which computer;
/// pairing comes after.
async fn answer_searches(port: u16, asked_on: u16) {
    // Without this port, a taken one for example, the address can still be typed.
    let Ok(socket) = tokio::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, asked_on)).await else {
        return;
    };
    let answer =
        serde_json::json!({"app": "marquee", "port": port, "name": computer_name()}).to_string();
    let mut question = [0; 16];
    loop {
        match socket.recv_from(&mut question).await {
            Ok((length, peer)) if question[..length] == *b"marquee?" => {
                if marquee_torrent::is_local_ip(peer.ip()) {
                    let _ = socket.send_to(answer.as_bytes(), peer).await;
                }
            }
            Ok(_) => {}
            // Windows reports here that an earlier caller is gone (WSAECONNRESET) or that
            // a question was too long (WSAEMSGSIZE). The next one can be fine.
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(10054 | 10040)) => {}
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

/// What the owner calls this computer, without the network's ending.
pub(crate) fn computer_name() -> String {
    let name = marquee_platform::computer_name();
    match name.split('.').next().unwrap_or_default() {
        "" | "localhost" => "Your computer".to_string(),
        name => name.to_string(),
    }
}

async fn pass_on(stream: TcpStream, tls: TlsAcceptor, door: &Door) -> std::io::Result<()> {
    let _ = stream.set_nodelay(true);
    let handshake = tokio::time::timeout(Duration::from_secs(10), tls.accept(stream));
    let mut device = handshake.await.map_err(std::io::Error::other)??;
    let mut inside = door.connect().await?;
    tokio::io::copy_bidirectional_with_sizes(&mut device, &mut inside.stream, 8 * 1024, 256 * 1024)
        .await?;
    Ok(())
}

fn start_service(core: &Arc<Core>) -> Result<Service> {
    let (certificate, key) = certificate(&core.paths.data_dir.join("devices"))?;
    let digest = Sha256::digest(&certificate);
    let fingerprint = format!("{digest:x}");
    let tls = encryption(certificate, key)?;

    let (http, door) = Door::open()?;
    let (http, door) = (Arc::new(http), Arc::new(door));

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("marquee-devices")
        .build()?;
    // Tests of several cores at once take any free port.
    let ports = if cfg!(test) { 0..=0 } else { PORT..=PORT + 9 };
    let listener = runtime.block_on(async {
        for port in ports {
            if let Ok(listener) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await {
                return Ok(listener);
            }
        }
        Err(err(format!("No free port from {PORT} to {}", PORT + 9)))
    })?;
    let port = listener.local_addr()?.port();
    runtime.spawn(accept(listener, tls, Arc::clone(&door)));
    runtime.spawn(answer_searches(port, if cfg!(test) { port } else { PORT }));

    // The library may close while a device is connected.
    let (server, library) = (Arc::clone(&http), Arc::downgrade(core));
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            if !door.admits(&request) {
                continue;
            }
            let library = Weak::clone(&library);
            std::thread::spawn(move || {
                if let Some(core) = library.upgrade() {
                    handle(&core, request);
                }
            });
        }
    });
    Ok(Service {
        port,
        fingerprint,
        runtime: Some(runtime),
        http,
        computers: crate::computers::start(core),
    })
}

/// Paths on this computer are nobody else's business. A poster or cover is asked for by name.
fn without_paths(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            fields.retain(|name, _| !matches!(name.as_str(), "folders" | "path" | "source"));
            for picture in ["poster", "cover"] {
                if let Some(serde_json::Value::String(path)) = fields.get_mut(picture) {
                    if let Some(at) = path.rfind(['/', '\\']) {
                        path.drain(..=at);
                    }
                }
            }
            fields.values_mut().for_each(without_paths);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(without_paths),
        _ => {}
    }
}

/// Names are shown on other screens.
pub(crate) fn check_name(name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(err("The device needs a name of at most 60 letters"));
    }
    Ok(())
}

/// One request from a device or computer: say hello, pair, ask, or fetch a film.
fn handle(core: &Arc<Core>, mut request: Request) {
    let url = request.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    if let Some(item) = server::Item::parse(path) {
        let secrets = core.device_hashes().unwrap_or_default();
        return server::serve_item(core, &secrets, request, item, query);
    }
    if let Some(game) = path.strip_prefix("/cover/") {
        let known = core.computer_from(server::bearer(&request).as_deref());
        return server::serve_cover(core, request, known.is_some(), game);
    }
    let reply = match (request.method(), path) {
        (Method::Get, "/hello") => Reply::ok(serde_json::json!({
            "app": "marquee", "version": env!("CARGO_PKG_VERSION"), "name": computer_name(),
        })),
        (Method::Post, "/pair") => server::body(&mut request).and_then(|body| {
            let text = |name| body.get(name).and_then(|v| v.as_str()).unwrap_or_default();
            Reply::ok(core.device_pair(text("code"), text("name"))?)
        }),
        (Method::Post, "/pair-computer") => server::body(&mut request)
            .and_then(|body| Reply::ok(crate::computers::admit(core, body)?)),
        (Method::Post, path) if path.starts_with("/api/") => {
            let command = &path["/api/".len()..];
            let token = server::bearer(&request);
            let device = core.device_from(token.as_deref());
            match (device, core.computer_from(token.as_deref())) {
                (Some(secret), _) => server::body(&mut request)
                    .and_then(|args| device_command(core, &secret, command, args)),
                (None, Some(computer)) => server::body(&mut request).and_then(|args| {
                    Reply::ok(crate::computers::command(core, &computer, command, &args)?)
                }),
                (None, None) => Err(AppError::new("UNAUTHORIZED", "This device is not paired")),
            }
        }
        _ => Err(AppError::new("NOT_FOUND", "not found")),
    };
    server::reply(request, reply);
}

fn device_command(
    core: &Arc<Core>,
    secret: &str,
    command: &str,
    args: serde_json::Value,
) -> Result<Reply> {
    if let Some(address) = server::item_url(core, secret, command, &args) {
        return Reply::ok(address?);
    }
    if let Some(answer) = crate::device_games::command(core, secret, command, &args) {
        return Reply::ok(answer?);
    }
    if !ALLOWED.contains(&command) {
        return Err(AppError::new("FORBIDDEN", "Not available on this device"));
    }
    let mut value = crate::api::dispatch(core, command, args)?;
    without_paths(&mut value);
    Reply::ok(value)
}

#[derive(Serialize)]
struct Paired {
    id: String,
    token: String,
}

impl Core {
    fn devices_guard(&self) -> MutexGuard<'_, State> {
        self.devices.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn devices_on(&self) -> Result<bool> {
        Ok(self.with_db(|db| db.get_setting(SETTING))?.as_deref() == Some("1"))
    }

    /// For the program that owns the library, once at its start.
    pub fn devices_resume(self: &Arc<Self>) {
        if let Err(error) = self.devices_on().and_then(|on| match on {
            true => self.devices_start(),
            false => Ok(()),
        }) {
            eprintln!("other devices cannot connect: {}", error.message);
        }
    }

    fn devices_start(self: &Arc<Self>) -> Result<()> {
        let mut state = self.devices_guard();
        if state.service.is_none() {
            state.service = Some(start_service(self)?);
        }
        Ok(())
    }

    pub fn devices_turn(self: &Arc<Self>, on: bool) -> Result<Devices> {
        if on {
            self.devices_start()?;
        } else {
            *self.devices_guard() = State::default();
            self.close_device_host()?;
        }
        self.set_setting(SETTING, if on { "1" } else { "0" })?;
        // Both panels in the settings show this switch.
        self.events.emit(CoreEvent::ComputersChanged);
        self.devices_state()
    }

    pub fn devices_state(&self) -> Result<Devices> {
        let mut state = self.devices_access(CodeFor::Device)?;
        state.devices = self.with_db(|db| {
            let mut statement = db.conn.prepare(
                "SELECT id,name,paired_at,seen_at FROM paired_devices ORDER BY paired_at",
            )?;
            let rows = statement.query_map([], |r| {
                Ok(Device {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    paired_at: r.get(2)?,
                    seen_at: r.get(3)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        Ok(state)
    }

    /// The port and certificate others reach this computer by, while it is on.
    pub(crate) fn devices_identity(&self) -> Option<(u16, String)> {
        let state = self.devices_guard();
        let service = state.service.as_ref()?;
        Some((service.port, service.fingerprint.clone()))
    }

    pub(crate) fn devices_port(&self) -> Option<u16> {
        self.devices_guard().service.as_ref().map(|s| s.port)
    }

    pub(crate) fn wake_computers(&self) {
        if let Some(service) = &self.devices_guard().service {
            let _ = service.computers.send(());
        }
    }

    /// The switch, the address and the code, without the devices.
    pub(crate) fn devices_access(&self, who: CodeFor) -> Result<Devices> {
        let on = self.devices_on()?;
        let mut state = self.devices_guard();
        if state
            .code
            .as_ref()
            .is_some_and(|c| c.made.elapsed() >= CODE_LIFE)
        {
            state.code = None;
        }
        let address = own_address();
        let error = match (&state.service, address) {
            _ if !on => "",
            (None, _) => "Could not start. Turn it off and on again.",
            (_, None) => "This computer is not on a home network.",
            _ => "",
        };
        let service = state.service.as_ref();
        let code = state.code.as_ref().filter(|c| c.who == who);
        Ok(Devices {
            on,
            error: error.to_string(),
            address: service
                .zip(address)
                .map(|(s, ip)| format!("{ip}:{}", s.port))
                .unwrap_or_default(),
            check: service.map(|s| check(&s.fingerprint)).unwrap_or_default(),
            code: code.map(|c| c.digits.clone()),
            code_seconds: code.map_or(0, |c| {
                (CODE_LIFE.saturating_sub(c.made.elapsed())).as_secs()
            }),
            devices: Vec::new(),
        })
    }

    /// Show a code for one new device.
    pub fn devices_code(&self) -> Result<Devices> {
        self.show_code(CodeFor::Device)?;
        self.devices_state()
    }

    pub(crate) fn show_code(&self, who: CodeFor) -> Result<()> {
        let mut state = self.devices_guard();
        if state.service.is_none() {
            return Err(err("Turn on access from other devices first"));
        }
        state.code = Some(Code {
            who,
            digits: new_code(),
            made: Instant::now(),
            tries: 0,
        });
        Ok(())
    }

    /// One code pairs one device, and a few wrong guesses end it.
    pub(crate) fn use_code(&self, who: CodeFor, code: &str) -> Result<()> {
        let mut state = self.devices_guard();
        let wrong = || err("Wrong or old code. Show a new one in Marquee's settings");
        let shown = state.code.as_mut().ok_or_else(wrong)?;
        shown.tries += 1;
        let right = shown.who == who
            && shown.made.elapsed() < CODE_LIFE
            && server::same(code.trim(), &shown.digits);
        if right || shown.tries >= CODE_TRIES {
            state.code = None;
        }
        right.then_some(()).ok_or_else(wrong)
    }

    pub fn devices_code_cancel(&self) -> Result<Devices> {
        self.devices_guard().code = None;
        self.devices_state()
    }

    /// Its secret and the addresses made from it stop working with the next request.
    pub fn devices_remove(&self, id: &str) -> Result<Devices> {
        self.with_db(|db| {
            db.conn
                .execute("DELETE FROM paired_devices WHERE id=?1", [id])?;
            Ok(())
        })?;
        self.renew_stream_key()?;
        self.devices_state()
    }

    fn device_pair(&self, code: &str, name: &str) -> Result<Paired> {
        check_name(name)?;
        let name = name.trim();
        self.use_code(CodeFor::Device, code)?;
        let id = uuid::Uuid::new_v4().to_string();
        let random = || uuid::Uuid::new_v4().simple().to_string();
        let token = format!("{}{}", random(), random());
        self.with_db(|db| {
            let count: usize =
                db.conn
                    .query_row("SELECT COUNT(*) FROM paired_devices", [], |r| r.get(0))?;
            if count >= MAX_DEVICES {
                return Err(err("Too many devices. Remove one in Marquee's settings"));
            }
            db.conn.execute(
                "INSERT INTO paired_devices(id,name,secret_hash,paired_at,seen_at) VALUES(?1,?2,?3,?4,?4)",
                params![id, name, hash(&token), now()],
            )?;
            Ok(())
        })?;
        Ok(Paired { id, token })
    }

    /// The stored hash of a paired device's secret; its item keys are made from it.
    fn device_from(&self, token: Option<&str>) -> Option<String> {
        let hash = hash(token?);
        self.with_db(|db| {
            let seen: Option<i64> = db
                .conn
                .query_row(
                    "SELECT seen_at FROM paired_devices WHERE secret_hash=?1",
                    [&hash],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(seen) = seen else { return Ok(None) };
            if now() - seen > 60 {
                db.conn.execute(
                    "UPDATE paired_devices SET seen_at=?2 WHERE secret_hash=?1",
                    params![hash, now()],
                )?;
            }
            Ok(Some(hash))
        })
        .ok()?
    }

    fn device_hashes(&self) -> Result<Vec<String>> {
        self.with_db(|db| {
            let mut statement = db.conn.prepare("SELECT secret_hash FROM paired_devices")?;
            let rows = statement.query_map([], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }
}

/// `3F9A 01C2`: enough to compare two screens by eye.
pub(crate) fn check(fingerprint: &str) -> String {
    let start = fingerprint[..8].to_uppercase();
    format!("{} {}", &start[..4], &start[4..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::Read;
    use tokio_rustls::rustls::client::danger::{
        HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
    };
    use tokio_rustls::rustls::{DigitallySignedStruct, SignatureScheme};

    /// A device: accepts exactly the certificate it saw while pairing.
    #[derive(Debug)]
    struct Pinned(String);

    impl ServerCertVerifier for Pinned {
        fn verify_server_cert(
            &self,
            certificate: &pki_types::CertificateDer<'_>,
            _: &[pki_types::CertificateDer<'_>],
            _: &pki_types::ServerName<'_>,
            _: &[u8],
            _: pki_types::UnixTime,
        ) -> std::result::Result<ServerCertVerified, rustls::Error> {
            match format!("{:x}", Sha256::digest(certificate)) == self.0 {
                true => Ok(ServerCertVerified::assertion()),
                false => Err(rustls::Error::General("another computer".into())),
            }
        }
        fn verify_tls12_signature(
            &self,
            message: &[u8],
            certificate: &pki_types::CertificateDer<'_>,
            signature: &DigitallySignedStruct,
        ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
            let provider = rustls::crypto::ring::default_provider();
            rustls::crypto::verify_tls12_signature(
                message,
                certificate,
                signature,
                &provider.signature_verification_algorithms,
            )
        }
        fn verify_tls13_signature(
            &self,
            message: &[u8],
            certificate: &pki_types::CertificateDer<'_>,
            signature: &DigitallySignedStruct,
        ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
            let provider = rustls::crypto::ring::default_provider();
            rustls::crypto::verify_tls13_signature(
                message,
                certificate,
                signature,
                &provider.signature_verification_algorithms,
            )
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            rustls::crypto::ring::default_provider()
                .signature_verification_algorithms
                .supported_schemes()
        }
    }

    fn connect(port: u16, fingerprint: &str) -> impl Read + Write {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned(fingerprint.into())))
            .with_no_client_auth();
        let name = "marquee.local".try_into().unwrap();
        let client = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
        let stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        rustls::StreamOwned::new(client, stream)
    }

    fn ask(core: &Core, method: &str, path: &str, token: &str, body: &Value) -> (u16, Vec<u8>) {
        let (port, fingerprint) = {
            let state = core.devices_guard();
            let service = state.service.as_ref().unwrap();
            (service.port, service.fingerprint.clone())
        };
        let body = body.to_string();
        let mut stream = connect(port, &fingerprint);
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: tv\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        let head = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let status = std::str::from_utf8(&answer[9..12]).unwrap();
        (status.parse().unwrap(), answer[head + 4..].to_vec())
    }

    fn json(answer: &(u16, Vec<u8>)) -> Value {
        serde_json::from_slice(&answer.1).unwrap()
    }

    fn library() -> (tempfile::TempDir, Arc<Core>) {
        let folder = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(folder.path().to_path_buf()), false).unwrap();
        (folder, Arc::new(core))
    }

    fn pair(core: &Core) -> (String, String) {
        let code = core.devices_code().unwrap().code.unwrap();
        let answer = ask(
            core,
            "POST",
            "/pair",
            "",
            &json!({"code": code, "name": "TV"}),
        );
        assert_eq!(answer.0, 200);
        let field = |name| json(&answer)[name].as_str().unwrap().to_string();
        (field("id"), field("token"))
    }

    #[test]
    fn a_paired_device_browses_and_plays_and_nothing_more() {
        let (folder, core) = library();
        assert!(core.devices_code().is_err(), "off until turned on");
        core.devices_turn(true).unwrap();
        let (id, token) = pair(&core);

        let clip = folder.path().join("clip.mp4");
        let mut bytes = vec![b'x'; 96 * 1024];
        bytes[..12].copy_from_slice(b"0000ftypabcd");
        fs::write(&clip, &bytes).unwrap();
        let collection = core.media_create("Extras", None).unwrap();
        core.media_import(&collection, vec![clip]).unwrap();

        let list = ask(&core, "POST", "/api/media_collections", &token, &json!({}));
        assert_eq!(list.0, 200);
        let list = json(&list);
        let asset = &list[0]["assets"][0];
        assert!(asset.get("source").is_none(), "{asset}");
        let args = json!({"id": asset["id"]});
        let address = json(&ask(&core, "POST", "/api/media_url", &token, &args));
        let address = address.as_str().unwrap();
        assert_eq!(ask(&core, "GET", address, "", &Value::Null), (200, bytes));

        let films = json(&ask(&core, "POST", "/api/films", &token, &json!({})));
        assert!(films["films"].is_array() && films.get("folders").is_none());

        for command in [
            "library_snapshot",
            "devices_state",
            "launch_game",
            "list_keys",
            "nonsense",
        ] {
            let answer = ask(
                &core,
                "POST",
                &format!("/api/{command}"),
                &token,
                &json!({}),
            );
            assert_eq!(answer.0, 403, "{command}");
        }
        let own = server::load_or_create_token(&core.paths.data_dir.join("server.token")).unwrap();
        for wrong in ["", "x", &hash(&token), &own] {
            assert_eq!(ask(&core, "POST", "/api/films", wrong, &json!({})).0, 401);
        }

        // Removing it also ends the addresses it already has.
        core.devices_remove(&id).unwrap();
        assert_eq!(ask(&core, "GET", address, "", &Value::Null).0, 403);
        assert_eq!(ask(&core, "POST", "/api/films", &token, &json!({})).0, 401);
    }

    #[test]
    fn answers_carry_no_paths() {
        let mut answer = json!({"folders": ["/home/a"], "info": {"x": {"poster": "/home/a/art/film-1.webp"}},
            "films": [{"title": "A/B", "path": "/home/a/x.mkv"}], "empty": {"poster": null}});
        without_paths(&mut answer);
        assert_eq!(
            answer,
            json!({"info": {"x": {"poster": "film-1.webp"}}, "films": [{"title": "A/B"}], "empty": {"poster": null}})
        );
    }

    #[test]
    fn a_code_pairs_once_and_ends_after_wrong_guesses() {
        let (_folder, core) = library();
        core.devices_turn(true).unwrap();
        let code = core.devices_code().unwrap().code.unwrap();
        assert_eq!(code.len(), 6);
        let wrong = if code == "000000" { "000001" } else { "000000" };
        core.device_pair(&code, "TV").unwrap();
        assert!(core.device_pair(&code, "TV").is_err());

        let code = core.devices_code().unwrap().code.unwrap();
        let wrong = if code == wrong { "000002" } else { wrong };
        for _ in 0..CODE_TRIES {
            assert!(core.device_pair(wrong, "TV").is_err());
        }
        assert!(core.device_pair(&code, "TV").is_err());
        assert_eq!(core.devices_state().unwrap().devices.len(), 1);
        assert!(core.device_pair(&code, "").is_err());
    }

    #[test]
    fn it_can_be_turned_off_and_keeps_its_certificate_and_devices() {
        let (_folder, core) = library();
        let on = core.devices_turn(true).unwrap();
        let port = core.devices_guard().service.as_ref().unwrap().port;
        let (_, token) = pair(&core);
        assert!(!core.devices_turn(false).unwrap().on);
        std::thread::sleep(Duration::from_millis(200));
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
        let again = core.devices_turn(true).unwrap();
        assert_eq!((again.check, again.devices.len()), (on.check, 1));
        assert_eq!(ask(&core, "POST", "/api/films", &token, &json!({})).0, 200);
    }

    #[test]
    fn a_search_on_the_network_finds_the_port() {
        let (_folder, core) = library();
        core.devices_turn(true).unwrap();
        let port = core.devices_guard().service.as_ref().unwrap().port;
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        let mut answer = [0; 64];
        let mut ask = || {
            socket.send_to(b"hello", ("127.0.0.1", port))?;
            socket.send_to(b"marquee?", ("127.0.0.1", port))?;
            socket.recv(&mut answer)
        };
        let length = (0..20)
            .find_map(|_| {
                // Windows says at once that nobody listens yet.
                ask()
                    .map_err(|_| std::thread::sleep(Duration::from_millis(100)))
                    .ok()
            })
            .unwrap();
        let answer: Value = serde_json::from_slice(&answer[..length]).unwrap();
        assert_eq!(
            answer,
            json!({"app": "marquee", "port": port, "name": computer_name()})
        );
        assert!(!computer_name().is_empty() && !computer_name().contains('.'));
    }

    #[test]
    fn a_silent_caller_does_not_hold_up_a_device() {
        let (_folder, core) = library();
        core.devices_turn(true).unwrap();
        let port = core.devices_guard().service.as_ref().unwrap().port;
        let _silent: Vec<_> = (0..8)
            .map(|_| std::net::TcpStream::connect(("127.0.0.1", port)).unwrap())
            .collect();
        let started = Instant::now();
        assert_eq!(ask(&core, "GET", "/hello", "", &Value::Null).0, 200);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
