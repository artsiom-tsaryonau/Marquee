//! Local HTTP surface over the same core, so a browser tab shows the same
//! library, launches the same games and receives the same events as the native
//! window. Loopback only; every API and cover request needs the token.

use crate::api;
use crate::error::{AppError, Result};
use crate::films::Playback;
use crate::Core;
use marquee_platform::OpenOptionsExt;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};
use uuid::Uuid;

/// Looks up a built UI file by relative path (`index.html`, `assets/x.js`).
pub type Assets = Arc<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

pub const DEFAULT_PORT: u16 = 47820;
const MAX_BODY: u64 = 1024 * 1024;
const LONG_POLL: Duration = Duration::from_secs(25);
const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'";

pub struct ServerHandle {
    pub addr: SocketAddr,
    pub token: String,
}

impl ServerHandle {
    /// Open this once; the UI keeps the token and removes it from the address bar.
    pub fn url(&self) -> String {
        format!("http://{}/#token={}", self.addr, self.token)
    }

    pub fn media_url(&self, id: &str) -> String {
        format!(
            "http://{}/media/{id}?key={}",
            self.addr,
            media_key(&self.token, id)
        )
    }

    /// The player adds `&start=SECONDS` (and `&enhance=1`) for a converted film.
    pub fn film_url(&self, id: &str) -> String {
        format!(
            "http://{}/film/{id}?key={}",
            self.addr,
            film_key(&self.token, id)
        )
    }

    /// Read-only track capability, never the general API bearer token.
    pub fn music_url(&self, id: &str) -> String {
        format!(
            "http://{}/music/{}?key={}",
            self.addr,
            id,
            music_key(&self.token, id)
        )
    }
}

/// Open only an internally generated, authenticated loopback library address.
/// The browser consumes the fragment; callers never need to copy credentials.
pub fn open_browser(url: &str) -> Result<()> {
    if !browser_address(url) {
        return Err(AppError::new(
            "WEB_BROWSER",
            "Invalid local library address",
        ));
    }
    let (binary, args) = crate::runners::opener(false)
        .ok_or_else(|| AppError::new("WEB_BROWSER", "No default browser opener found"))?;
    let mut child = std::process::Command::new(binary)
        .args(args)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn browser_address(url: &str) -> bool {
    let Some(address) = url
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| url.strip_prefix("http://localhost:"))
    else {
        return false;
    };
    let Some((port, token)) = address.split_once("/#token=") else {
        return false;
    };
    port.parse::<u16>().is_ok_and(|port| port != 0)
        && token.len() == 64
        && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn music_key(token: &str, id: &str) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "{:x}",
        Sha256::digest(format!("marquee-music:{token}:{id}"))
    )
}

fn media_key(token: &str, id: &str) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "{:x}",
        Sha256::digest(format!("marquee-game-media:{token}:{id}"))
    )
}

fn film_key(token: &str, id: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(format!("marquee-film:{token}:{id}")))
}

/// The desktop window has another origin than this server, and a video with subtitles
/// must be allowed to load across it. The address already carries the film's own key.
fn any_origin() -> Header {
    header("Access-Control-Allow-Origin", "*")
}

/// Without `start` the file itself, with ranges. With it, a conversion from that
/// second on: its length is not known, so the player seeks by asking again.
fn serve_film(core: &Core, req: Request, id: &str, query: &str) {
    if let Some(track) = query_value(query, "subtitles") {
        let start = query_value(query, "start").unwrap_or("0").parse::<f64>();
        let (Ok(track), Ok(start)) = (track.parse::<usize>(), start) else {
            return respond_error(req, 400, AppError::new("BAD_REQUEST", "bad subtitles"));
        };
        let headers = vec![
            header("Content-Type", "text/vtt; charset=utf-8"),
            header("Cache-Control", "no-store"),
            header("X-Content-Type-Options", "nosniff"),
            any_origin(),
        ];
        return match core.film_subtitles(id, track, start) {
            Ok(text) => {
                let _ = req.respond(Response::new(StatusCode(200), headers, text, None, None));
            }
            Err(e) => respond_error(req, 404, e),
        };
    }
    if let Some(sheet) = query_value(query, "preview") {
        let made = sheet
            .parse()
            .map_err(|_| AppError::new("BAD_REQUEST", "bad preview"))
            .and_then(|sheet| core.film_previews(id, sheet));
        return match made {
            Ok(jpeg) => respond(req, 200, "image/jpeg", jpeg, true),
            Err(e) => respond_error(req, 404, e),
        };
    }
    if query_value(query, "still").is_some() {
        return match core.film_still(id) {
            Ok(jpeg) => respond(req, 200, "image/jpeg", jpeg, true),
            Err(e) => respond_error(req, 404, e),
        };
    }
    let Some(start) = query_value(query, "start") else {
        return match core.film_open(id) {
            Ok((file, mime)) => serve_file(req, file, mime, Some(any_origin())),
            Err(e) => respond_error(req, 404, e),
        };
    };
    let Ok(start) = start.parse::<f64>() else {
        return respond_error(req, 400, AppError::new("BAD_REQUEST", "bad start"));
    };
    let headers = vec![
        header("Content-Type", "video/mp4"),
        header("Accept-Ranges", "none"),
        header("Cache-Control", "no-store"),
        any_origin(),
        header("Referrer-Policy", "no-referrer"),
        header("X-Content-Type-Options", "nosniff"),
    ];
    if *req.method() == Method::Head {
        let mut response = Response::empty(StatusCode(200));
        headers.into_iter().for_each(|h| response.add_header(h));
        let _ = req.respond(response);
        return;
    }
    let track = |name| query_value(query, name).and_then(|id| id.parse().ok());
    let playback = Playback {
        start,
        enhance: query_value(query, "enhance") == Some("1"),
        sound: track("audio"),
        burn: track("burn"),
    };
    match core.film_convert(id, playback) {
        // When the player goes away the write fails and dropping the reader stops ffmpeg.
        Ok(film) => {
            let _ = req.respond(Response::new(StatusCode(200), headers, film, None, None));
        }
        Err(e) => respond_error(req, 404, e),
    }
}

/// One capability for the cover directory. It cannot authorize `/api/`.
fn art_key(token: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(format!("marquee-art:{token}")))
}

fn audio_range(value: Option<&str>, size: u64) -> Option<(u64, u64, bool)> {
    if size == 0 {
        return None;
    }
    let Some(value) = value else {
        return Some((0, size - 1, false));
    };
    let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
    if start.is_empty() {
        let count = end.parse::<u64>().ok()?;
        return (count > 0).then_some((size.saturating_sub(count), size - 1, true));
    }
    let start = start.parse::<u64>().ok()?;
    let end = if end.is_empty() {
        size - 1
    } else {
        end.parse::<u64>().ok()?.min(size - 1)
    };
    (start < size && start <= end).then_some((start, end, true))
}

fn serve_music(core: &Core, req: Request, id: &str) {
    let Ok((file, mime)) = core.music_open(id) else {
        return respond(req, 404, "text/plain", b"Track unavailable".to_vec(), true);
    };
    serve_file(req, file, mime, None);
}

fn serve_file(req: Request, mut file: fs::File, mime: &str, extra: Option<Header>) {
    let Ok(size) = file.metadata().map(|m| m.len()) else {
        return respond(req, 404, "text/plain", b"Track unavailable".to_vec(), true);
    };
    let range = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str());
    let Some((start, end, partial)) = audio_range(range, size) else {
        let mut response = Response::empty(StatusCode(416));
        response.add_header(header("Content-Range", &format!("bytes */{size}")));
        let _ = req.respond(response);
        return;
    };
    if file.seek(SeekFrom::Start(start)).is_err() {
        return respond(req, 404, "text/plain", b"Track unavailable".to_vec(), true);
    }
    let length = end - start + 1;
    let mut headers = vec![
        header("Content-Type", mime),
        header("Accept-Ranges", "bytes"),
        header("Cache-Control", "no-store"),
        header("Referrer-Policy", "no-referrer"),
        header("X-Content-Type-Options", "nosniff"),
    ];
    headers.extend(extra);
    if partial {
        headers.push(header(
            "Content-Range",
            &format!("bytes {start}-{end}/{size}"),
        ));
    }
    // tiny_http otherwise switches files >=32 KiB to chunked transfer and
    // drops Content-Length. WebKit/GStreamer can then identify an ordinary
    // MP4 as a live broadcast rather than a finite, seekable file.
    let _ = req.respond(
        Response::new(
            StatusCode(if partial { 206 } else { 200 }),
            headers,
            file.take(length),
            Some(length as usize),
            None,
        )
        .with_chunked_threshold(usize::MAX),
    );
}

pub fn load_or_create_token(path: &Path) -> Result<String> {
    if let Ok(existing) = fs::read_to_string(path) {
        let existing = existing.trim().to_string();
        if existing.len() >= 32 {
            if marquee_platform::is_private(path).is_ok_and(|private| !private) {
                let _ = marquee_platform::set_mode(path, 0o600);
            }
            return Ok(existing);
        }
    }
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    marquee_platform::restrict(path)?;
    std::io::Write::write_all(&mut file, token.as_bytes())?;
    Ok(token)
}

/// Serve the built UI from a directory (`apps/desktop/dist`).
pub fn dir_assets(dir: PathBuf) -> Assets {
    Arc::new(move |rel: &str| {
        let rel = Path::new(rel);
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return None;
        }
        let bytes = fs::read(dir.join(rel)).ok()?;
        Some((bytes, mime_for(rel).to_string()))
    })
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("woff2") => "font/woff2",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// Library API, covers, music, media and the browser UI.
    Full,
    /// Music and game-media bytes only. The desktop window uses this.
    MediaOnly,
}

pub fn start(core: Arc<Core>, assets: Option<Assets>, port: Option<u16>) -> Result<ServerHandle> {
    start_on(core, assets, port, Surface::Full)
}

pub fn start_on(
    core: Arc<Core>,
    assets: Option<Assets>,
    port: Option<u16>,
    surface: Surface,
) -> Result<ServerHandle> {
    let token = load_or_create_token(&core.paths.data_dir.join("server.token"))?;
    let base = port.unwrap_or(DEFAULT_PORT);
    let mut bound = None;
    for candidate in base..base.saturating_add(10) {
        if let Ok(server) = Server::http(("127.0.0.1", candidate)) {
            bound = Some((server, candidate));
            break;
        }
    }
    let (server, _) = bound.ok_or_else(|| {
        AppError::new(
            "SERVER_BIND",
            format!("no free local port from {base} to {}", base + 9),
        )
    })?;
    // Port zero requests an OS-selected port. URLs and Host validation must use
    // the bound port rather than the requested candidate.
    let addr = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| AppError::new("SERVER_BIND", "No local TCP address assigned"))?;
    let port = addr.port();
    let shared_token = token.clone();
    thread::spawn(move || {
        for request in server.incoming_requests() {
            let core = Arc::clone(&core);
            let token = shared_token.clone();
            let assets = assets.clone();
            thread::spawn(move || handle(&core, &token, port, assets.as_ref(), surface, request));
        }
    });
    Ok(ServerHandle { addr, token })
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("static header is valid")
}

fn respond(req: Request, status: u16, content_type: &str, body: Vec<u8>, api: bool) {
    let mut response = Response::from_data(body).with_status_code(StatusCode(status));
    response.add_header(header("Content-Type", content_type));
    response.add_header(header("X-Content-Type-Options", "nosniff"));
    response.add_header(header("Referrer-Policy", "no-referrer"));
    if api {
        response.add_header(header("Cache-Control", "no-store"));
    } else {
        response.add_header(header("Content-Security-Policy", CSP));
        response.add_header(header("Cache-Control", "no-cache"));
    }
    let _ = req.respond(response);
}

fn respond_json(req: Request, status: u16, value: &impl serde::Serialize) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    respond(req, status, "application/json", body, true);
}

fn respond_error(req: Request, status: u16, err: AppError) {
    respond_json(req, status, &err);
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn header_value(req: &Request, name: &str) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str().to_string())
}

fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}

fn host_ok(req: &Request, port: u16) -> bool {
    // Rejects DNS-rebinding: only the loopback names we bound are accepted.
    match header_value(req, "Host") {
        Some(host) => host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}"),
        None => false,
    }
}

pub(crate) fn bearer(req: &Request) -> Option<String> {
    header_value(req, "Authorization").and_then(|v| v.strip_prefix("Bearer ").map(str::to_string))
}

fn authorized(req: &Request, token: &str) -> bool {
    bearer(req).is_some_and(|t| same(&t, token))
}

/// The JSON a request carries; nothing at all is `null`.
pub(crate) fn body(req: &mut Request) -> Result<serde_json::Value> {
    let mut text = String::new();
    req.as_reader()
        .take(MAX_BODY)
        .read_to_string(&mut text)
        .map_err(|_| AppError::new("BAD_REQUEST", "unreadable body"))?;
    if text.trim().is_empty() {
        return Ok(serde_json::Value::Null);
    }
    serde_json::from_str(&text).map_err(|err| AppError::new("BAD_REQUEST", err.to_string()))
}

/// A successful answer as JSON.
pub(crate) struct Reply(serde_json::Value);

impl Reply {
    pub(crate) fn ok(value: impl serde::Serialize) -> Result<Self> {
        Ok(Self(serde_json::to_value(value)?))
    }
}

pub(crate) fn reply(req: Request, reply: Result<Reply>) {
    match reply {
        Ok(Reply(value)) => respond_json(req, 200, &value),
        Err(e) => {
            let status = match e.code.as_str() {
                "UNAUTHORIZED" => 401,
                "FORBIDDEN" => 403,
                "NOT_FOUND" => 404,
                _ => 400,
            };
            respond_error(req, status, e);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Media,
    Film,
    Music,
    Art,
}

/// Something a player or an image loads by address, with a key of its own in it:
/// neither can send the bearer token.
#[derive(Clone, Copy)]
pub(crate) struct Item<'a> {
    kind: Kind,
    id: &'a str,
}

impl<'a> Item<'a> {
    pub(crate) fn parse(path: &'a str) -> Option<Self> {
        let (kind, id) = path.strip_prefix('/')?.split_once('/')?;
        let kind = match kind {
            "media" => Kind::Media,
            "film" => Kind::Film,
            "music" => Kind::Music,
            "art" => Kind::Art,
            _ => return None,
        };
        Some(Self { kind, id })
    }

    fn key(self, secret: &str) -> String {
        match self.kind {
            Kind::Media => media_key(secret, self.id),
            Kind::Film => film_key(secret, self.id),
            Kind::Music => music_key(secret, self.id),
            Kind::Art => art_key(secret),
        }
    }

    fn valid(self) -> bool {
        match self.kind {
            Kind::Art => {
                !self.id.is_empty()
                    && !self.id.starts_with('.')
                    && self
                        .id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            }
            _ => Uuid::parse_str(self.id).is_ok(),
        }
    }
}

/// Serve an item whose key was made from one of `secrets`.
pub(crate) fn serve_item(
    core: &Core,
    secrets: &[String],
    req: Request,
    item: Item<'_>,
    query: &str,
) {
    if !matches!(req.method(), Method::Get | Method::Head) {
        return respond(req, 405, "text/plain", b"use GET or HEAD".to_vec(), true);
    }
    let supplied = query_value(query, "key").unwrap_or_default();
    let allowed = secrets.iter().any(|s| same(supplied, &item.key(s)));
    match (item.kind, allowed, item.valid()) {
        (_, true, true) => {}
        (Kind::Art, true, false) => {
            return respond(req, 404, "text/plain", b"not found".to_vec(), true)
        }
        (Kind::Art, false, _) => {
            return respond_error(
                req,
                401,
                AppError::new("UNAUTHORIZED", "missing or wrong token"),
            )
        }
        _ => return respond(req, 403, "text/plain", b"forbidden".to_vec(), true),
    }
    match item.kind {
        Kind::Film => serve_film(core, req, item.id, query),
        Kind::Music => serve_music(core, req, item.id),
        Kind::Media => match core.media_open(item.id) {
            Ok((file, mime)) => serve_file(req, file, &mime, None),
            Err(_) => respond(req, 404, "text/plain", b"Media unavailable".to_vec(), true),
        },
        Kind::Art => serve_art(core, req, item.id),
    }
}

fn serve_art(core: &Core, req: Request, name: &str) {
    let local = core.paths.cache_dir.join("art").join(name);
    let instance = core.paths.data_dir.join("cache/art").join(name);
    let small = |art: &Path| art.with_file_name(crate::small_covers::FOLDER).join(name);
    let file = [small(&local), small(&instance), local, instance]
        .into_iter()
        .find(|f| f.is_file())
        .or_else(|| crate::film_info::scene_file(&core.paths.cache_dir, name))
        .unwrap_or_default();
    match fs::read(&file) {
        Ok(bytes) => respond(req, 200, mime_for(&file), bytes, true),
        Err(_) => respond(req, 404, "text/plain", b"not found".to_vec(), true),
    }
}

/// A game's cover for a paired computer.
pub(crate) fn serve_cover(core: &Core, req: Request, allowed: bool, game: &str) {
    if !allowed {
        let error = AppError::new("UNAUTHORIZED", "This computer is not paired");
        return respond_error(req, 401, error);
    }
    match core.cover_for_computer(game) {
        Some((path, bytes)) => respond(req, 200, mime_for(&path), bytes, true),
        None => respond_error(req, 404, AppError::new("NOT_FOUND", "not found")),
    }
}

/// The commands that answer with an item's address or key, made from `secret`.
pub(crate) fn item_url(
    core: &Core,
    secret: &str,
    command: &str,
    args: &serde_json::Value,
) -> Option<Result<String>> {
    let id = |name| args.get(name).and_then(serde_json::Value::as_str);
    let (path, key, found) = match command {
        "art_key" => return Some(Ok(art_key(secret))),
        "media_url" => {
            let id = id("id").unwrap_or_default();
            let found = core.media_open(id).map(drop);
            (format!("/media/{id}"), media_key(secret, id), found)
        }
        "film_url" => {
            let id = id("id").unwrap_or_default();
            (
                format!("/film/{id}"),
                film_key(secret, id),
                core.film_ready(id),
            )
        }
        "music_url" => {
            let id = id("track_id").unwrap_or_default();
            let found = core.music_open(id).map(drop);
            (format!("/music/{id}"), music_key(secret, id), found)
        }
        _ => return None,
    };
    Some(found.map(|()| format!("{path}?key={key}")))
}

fn handle(
    core: &Arc<Core>,
    token: &str,
    port: u16,
    assets: Option<&Assets>,
    surface: Surface,
    mut req: Request,
) {
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((url.as_str(), ""));
    let (path, query) = (path.to_string(), query.to_string());
    let method = req.method().clone();

    if !host_ok(&req, port) {
        return respond(req, 403, "text/plain", b"forbidden".to_vec(), true);
    }

    if let Some(item) = Item::parse(&path) {
        if item.kind != Kind::Art || surface == Surface::Full {
            return serve_item(core, &[token.to_string()], req, item, &query);
        }
    }

    if surface == Surface::MediaOnly {
        return respond(req, 404, "text/plain", b"not found".to_vec(), true);
    }

    if let Some(cmd) = path.strip_prefix("/api/") {
        if !authorized(&req, token) {
            return respond_error(
                req,
                401,
                AppError::new("UNAUTHORIZED", "missing or wrong token"),
            );
        }
        if cmd == "events" && method == Method::Get {
            let after = query_value(&query, "after").and_then(|v| v.parse::<u64>().ok());
            let hub = core.hub();
            let (seq, events) = match after {
                // First call: report where the stream is, do not replay history.
                None => (hub.seq(), Vec::new()),
                Some(after) => hub.wait_after(after, LONG_POLL),
            };
            return respond_json(
                req,
                200,
                &serde_json::json!({ "seq": seq, "events": events }),
            );
        }
        if method != Method::Post {
            return respond_error(req, 405, AppError::new("BAD_REQUEST", "use POST"));
        }
        let args = match body(&mut req) {
            Ok(args) => args,
            Err(err) => return respond_error(req, 400, err),
        };
        if let Some(address) = item_url(core, token, cmd, &args) {
            return match address {
                Ok(address) => respond_json(req, 200, &address),
                Err(e) => respond_error(req, 404, e),
            };
        }
        return match api::dispatch(core, cmd, args) {
            Ok(value) => respond_json(req, 200, &value),
            Err(err) => respond_error(req, 400, err),
        };
    }

    if method != Method::Get {
        return respond(req, 405, "text/plain", b"method not allowed".to_vec(), true);
    }

    let Some(assets) = assets else {
        return respond(
            req,
            404,
            "text/plain",
            b"This Marquee instance serves no UI. Use the Vite dev server or build the UI first."
                .to_vec(),
            false,
        );
    };
    let rel = path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    let found = assets(rel).or_else(|| {
        // Single-page app: unknown routes without a file extension get the shell.
        if Path::new(rel).extension().is_none() {
            assets("index.html")
        } else {
            None
        }
    });
    match found {
        Some((bytes, mime)) => respond(req, 200, &mime, bytes, false),
        None => respond(
            req,
            404,
            "text/plain",
            b"UI files not found. Run `pnpm build` in apps/desktop.".to_vec(),
            false,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    #[test]
    fn browser_opener_accepts_only_complete_internal_loopback_addresses() {
        let token = "a".repeat(64);
        assert!(browser_address(&format!(
            "http://127.0.0.1:47820/#token={token}"
        )));
        assert!(browser_address(&format!(
            "http://localhost:47821/#token={token}"
        )));
        for url in [
            format!("http://remote.example:47820/#token={token}"),
            format!("http://127.0.0.1:0/#token={token}"),
            format!("http://127.0.0.1:70000/#token={token}"),
            format!("http://127.0.0.1:47820/?token={token}"),
            "http://127.0.0.1:47820/".into(),
            "file:///etc/passwd".into(),
            "http://127.0.0.1:47820/#token=bad".into(),
        ] {
            assert!(!browser_address(&url), "{url}");
            assert!(open_browser(&url).is_err());
        }
    }

    fn request(addr: SocketAddr, raw: &str) -> String {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = stream.read_to_string(&mut out);
        out
    }

    fn start_test_server(dir: &Path) -> (Arc<Core>, ServerHandle) {
        let core = Arc::new(Core::open_isolated(Some(dir.to_path_buf()), false).unwrap());
        let handle = start(Arc::clone(&core), None, Some(0)).unwrap();
        (core, handle)
    }

    #[test]
    fn large_media_has_fixed_lengths_for_full_head_and_range_responses() {
        let dir = tempfile::tempdir().unwrap();
        let (core, h) = start_test_server(dir.path());
        let mut payload = vec![b'x'; 96 * 1024];
        payload[..12].copy_from_slice(b"0000ftypabcd");
        let source = dir.path().join("large.mp4");
        fs::write(&source, &payload).unwrap();
        let collection = core.media_create("Extras", None).unwrap();
        core.media_import(&collection, vec![source]).unwrap();
        let asset = core.media_collections(None).unwrap()[0].assets[0]
            .id
            .clone();
        let url = h.media_url(&asset);
        let path = url.strip_prefix(&format!("http://{}", h.addr)).unwrap();
        for (method, range, length, status) in [
            ("GET", "", 98304, 200),
            ("HEAD", "", 98304, 200),
            ("GET", "Range: bytes=32768-73727\r\n", 40960, 206),
            ("HEAD", "Range: bytes=32768-73727\r\n", 40960, 206),
        ] {
            let response = request(
                h.addr,
                &format!(
                    "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{range}\r\n",
                    h.addr
                ),
            );
            let (headers, body) = response.split_once("\r\n\r\n").unwrap();
            let headers = headers.to_ascii_lowercase();
            assert!(headers.starts_with(&format!("http/1.1 {status}")));
            assert!(
                headers.contains(&format!("content-length: {length}\r\n"))
                    || headers.ends_with(&format!("content-length: {length}"))
            );
            assert!(!headers.contains("transfer-encoding"));
            assert!(headers.contains("accept-ranges: bytes"));
            assert_eq!(body.len(), if method == "HEAD" { 0 } else { length });
            if status == 206 {
                assert!(headers.contains("content-range: bytes 32768-73727/98304"));
            }
        }
    }

    #[test]
    fn game_media_capabilities_are_item_scoped_seekable_and_revoked_by_removal() {
        let dir = tempfile::tempdir().unwrap();
        let (core, h) = start_test_server(dir.path());
        let source = dir.path().join("clip.mp4");
        fs::write(&source, b"0000ftyp0123456789abcdef").unwrap();
        let collection = core.media_create("Extras", Some("game")).unwrap();
        core.media_import(&collection, vec![source]).unwrap();
        let asset = core.media_collections(None).unwrap()[0].assets[0]
            .id
            .clone();
        let url = h.media_url(&asset);
        let path = url.strip_prefix(&format!("http://{}", h.addr)).unwrap();
        let get = |path: &str, method: &str, range: &str| {
            request(
                h.addr,
                &format!(
                    "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{range}\r\n",
                    h.addr
                ),
            )
        };
        assert!(get(path, "GET", "Range: bytes=8-11\r\n").starts_with("HTTP/1.1 206"));
        assert!(get(path, "GET", "Range: bytes=8-11\r\n").ends_with("0123"));
        let head = get(path, "HEAD", "");
        assert!(head.starts_with("HTTP/1.1 200"));
        assert!(!head.ends_with("abcdef"));
        assert!(get(
            &format!("/media/{asset}?key={}", music_key(&h.token, &asset)),
            "GET",
            ""
        )
        .starts_with("HTTP/1.1 403"));
        let other = Uuid::new_v4().to_string();
        assert!(get(&path.replace(&asset, &other), "GET", "").starts_with("HTTP/1.1 403"));
        assert!(get(path, "GET", "Range: bytes=999-\r\n").starts_with("HTTP/1.1 416"));
        core.media_remove(&asset).unwrap();
        assert!(get(path, "GET", "").starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn music_capabilities_are_track_scoped_and_support_seek_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let (core, h) = start_test_server(dir.path());
        let source = dir.path().join("audio.wav");
        fs::write(&source, b"RIFF1234WAVEabcdefghijklmnop").unwrap();
        let album = core
            .music_save_album(crate::music::AlbumDraft {
                game_key: "game".into(),
                album_id: None,
                title: "OST".into(),
                artist: String::new(),
                source_url: String::new(),
            })
            .unwrap();
        core.music_import(&album, vec![source]).unwrap();
        let id = core.music_albums(None).unwrap()[0].tracks[0].id.clone();
        let url = h.music_url(&id);
        let path = url.strip_prefix(&format!("http://{}", h.addr)).unwrap();
        let get = |path: &str, range: &str| {
            request(
                h.addr,
                &format!(
                    "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{range}\r\n",
                    h.addr
                ),
            )
        };
        let partial = get(path, "Range: bytes=12-15\r\n");
        assert!(partial.starts_with("HTTP/1.1 206"));
        assert!(partial.contains("bytes 12-15/28"));
        assert!(partial.ends_with("abcd"));
        assert!(get(path, "Range: bytes=99-\r\n").starts_with("HTTP/1.1 416"));
        assert!(get(path, "Range: bytes=-4\r\n").ends_with("mnop"));
        assert!(get(&format!("/music/{id}?key=bad"), "").starts_with("HTTP/1.1 403"));
        assert!(
            get(&path.replace(&id, &Uuid::new_v4().to_string()), "").starts_with("HTTP/1.1 403")
        );
        assert!(!url.contains(&h.token));
        let unauthorized=request(h.addr,&format!("POST /api/music_albums HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",h.addr,music_key(&h.token,&id)));
        assert!(unauthorized.starts_with("HTTP/1.1 401"));
        assert_eq!(audio_range(Some("bytes=1-2,4-5"), 28), None);
    }

    #[test]
    fn api_requires_the_token_and_the_right_host() {
        let dir = tempfile::tempdir().unwrap();
        let (_core, h) = start_test_server(dir.path());
        let host = h.addr;
        let post = |extra: &str, host_header: &str, path: &str| {
            request(
                host,
                &format!(
                    "POST {path} HTTP/1.1\r\nHost: {host_header}\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n"
                ),
            )
        };
        let own = format!("127.0.0.1:{}", host.port());
        assert!(post("", &own, "/api/health").starts_with("HTTP/1.1 401"));
        assert!(
            post("Authorization: Bearer nope\r\n", &own, "/api/health").starts_with("HTTP/1.1 401")
        );
        assert!(post(
            "Authorization: Bearer x\r\n",
            "evil.example:80",
            "/api/health"
        )
        .starts_with("HTTP/1.1 403"));
        let ok = post(
            &format!("Authorization: Bearer {}\r\n", h.token),
            &own,
            "/api/health",
        );
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        assert!(ok.contains("ok:0:"));
    }

    #[test]
    fn instance_cache_covers_remain_visible_when_the_desktop_uses_xdg_cache() {
        let dir = tempfile::tempdir().unwrap();
        let mut core = Core::open_isolated(Some(dir.path().to_path_buf()), false).unwrap();
        let instance = core.paths.cache_dir.join("art");
        fs::create_dir_all(&instance).unwrap();
        fs::write(instance.join("test.png"), b"cover-bytes").unwrap();
        core.paths.cache_dir = dir.path().join("other-cache");
        let h = start(Arc::new(core), None, Some(0)).unwrap();
        let own = format!("127.0.0.1:{}", h.addr.port());
        let response = request(
            h.addr,
            &format!(
                "GET /art/test.png?key={} HTTP/1.1\r\nHost: {own}\r\nConnection: close\r\n\r\n",
                art_key(&h.token)
            ),
        );
        assert!(response.starts_with("HTTP/1.1 200") && response.ends_with("cover-bytes"));
        let response = request(
            h.addr,
            &format!("GET /art/test.png HTTP/1.1\r\nHost: {own}\r\nConnection: close\r\n\r\n"),
        );
        assert!(response.starts_with("HTTP/1.1 401"));
    }

    #[test]
    fn unknown_commands_and_art_traversal_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let (_core, h) = start_test_server(dir.path());
        let own = format!("127.0.0.1:{}", h.addr.port());
        let unknown = request(
            h.addr,
            &format!(
                "POST /api/rm_rf HTTP/1.1\r\nHost: {own}\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                h.token
            ),
        );
        assert!(unknown.starts_with("HTTP/1.1 400") && unknown.contains("BAD_REQUEST"));
        let traversal = request(
            h.addr,
            &format!(
                "GET /art/..%2f..%2flibrary.db?key={} HTTP/1.1\r\nHost: {own}\r\nConnection: close\r\n\r\n",
                art_key(&h.token)
            ),
        );
        assert!(traversal.starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn token_is_stable_across_runs_and_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server.token");
        let first = load_or_create_token(&path).unwrap();
        assert_eq!(first, load_or_create_token(&path).unwrap());
        assert!(first.len() >= 32);
        #[cfg(unix)]
        {
            assert!(marquee_platform::is_private(&path).unwrap());
            let loose = dir.path().join("loose.token");
            fs::write(&loose, &first).unwrap();
            marquee_platform::set_mode(&loose, 0o644).unwrap();
            assert_eq!(load_or_create_token(&loose).unwrap(), first);
            assert!(marquee_platform::is_private(&loose).unwrap());
        }
    }

    #[test]
    fn cover_key_is_not_an_api_token_and_query_tokens_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let (core, h) = start_test_server(dir.path());
        let own = format!("127.0.0.1:{}", h.addr.port());
        let post = |extra: &str, path: &str| {
            request(
                h.addr,
                &format!(
                    "POST {path} HTTP/1.1\r\nHost: {own}\r\n{extra}Content-Length: 2\r\nConnection: close\r\n\r\n{{}}"
                ),
            )
        };
        let key = post(
            &format!("Authorization: Bearer {}\r\n", h.token),
            "/api/art_key",
        );
        assert!(key.starts_with("HTTP/1.1 200"), "{key}");
        let body = key.split("\r\n\r\n").nth(1).unwrap();
        assert!(!body.contains(&h.token));
        assert!(body.contains(&art_key(&h.token)));
        assert!(post(
            &format!("Authorization: Bearer {}\r\n", art_key(&h.token)),
            "/api/health"
        )
        .starts_with("HTTP/1.1 401"));
        assert!(request(
            h.addr,
            &format!(
                "POST /api/health?token={} HTTP/1.1\r\nHost: {own}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                h.token
            ),
        )
        .starts_with("HTTP/1.1 401"));
        assert!(request(
            h.addr,
            &format!(
                "GET /art/missing.png?token={} HTTP/1.1\r\nHost: {own}\r\nConnection: close\r\n\r\n",
                h.token
            ),
        )
        .starts_with("HTTP/1.1 401"));
        let _ = core;
    }

    #[test]
    fn desktop_media_server_does_not_serve_the_library_api() {
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(dir.path().to_path_buf()), false).unwrap());
        let h = start_on(Arc::clone(&core), None, Some(0), Surface::MediaOnly).unwrap();
        let own = format!("127.0.0.1:{}", h.addr.port());
        let response = request(
            h.addr,
            &format!(
                "POST /api/health HTTP/1.1\r\nHost: {own}\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                h.token
            ),
        );
        assert!(response.starts_with("HTTP/1.1 404"), "{response}");
        let art = request(
            h.addr,
            &format!(
                "GET /art/x.png?key={} HTTP/1.1\r\nHost: {own}\r\nConnection: close\r\n\r\n",
                art_key(&h.token)
            ),
        );
        assert!(art.starts_with("HTTP/1.1 404"), "{art}");
    }
}
