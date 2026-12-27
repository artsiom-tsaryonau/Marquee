//! The owner's other computers: each keeps its own library and shows the others' games
//! next to its own.
//!
//! Computers pair the way a TV does ([`crate::devices`]): a code shown on one is typed
//! on the other, and the certificate is remembered. They have their own table and their
//! own short list of requests ([`command`]); a TV or phone gains nothing here. Pairing
//! goes both ways, and either side can end it.
//!
//! Every computer asks the others for their list of games and keeps the last one, so a
//! computer that is off still shows, marked as offline. What is sent: names, facts and
//! covers of games. Never files, folders, saves, firmware or keys.

use crate::error::{AppError, Result};
use crate::model::CoreEvent;
use crate::sessions::EventSink;
use crate::Core;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

mod client;
mod games;
mod media;
use client::Client;
pub(crate) use games::Listing;
use games::{merge, Copy};
use media::Media;
pub use media::SharedMedia;

const MAX_COMPUTERS: usize = 16;
const MAX_GAMES: usize = 50_000;
/// How often the others are asked.
const ROUND: Duration = Duration::from_secs(30);
/// Longest time one round reads files to know them by content.
const HASH_TIME: Duration = Duration::from_secs(5);
/// Larger files have a serial, or stay separate until the owner links them.
const HASH_LIMIT: u64 = 512 * 1024 * 1024;
const COVER_PREFIX: &str = "pc-";
const OWN_ID: &str = "computer_id";

pub(crate) fn ensure_tables(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS paired_computers(id TEXT PRIMARY KEY,name TEXT NOT NULL,
            os TEXT NOT NULL,fingerprint TEXT NOT NULL,address TEXT NOT NULL,
            secret_hash TEXT NOT NULL,paired_at INTEGER NOT NULL,seen_at INTEGER NOT NULL,
            same_as TEXT,ended INTEGER NOT NULL DEFAULT 0,
            tag TEXT NOT NULL DEFAULT '',games TEXT NOT NULL DEFAULT '[]');
         CREATE TABLE IF NOT EXISTS computer_links(a_computer TEXT NOT NULL,a_game TEXT NOT NULL,
            b_computer TEXT NOT NULL,b_game TEXT NOT NULL,
            PRIMARY KEY(a_computer,a_game,b_computer,b_game));
         CREATE TABLE IF NOT EXISTS computer_media(computer TEXT PRIMARY KEY,media TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS media_hashes(media_id TEXT PRIMARY KEY,size_bytes INTEGER NOT NULL,
            mtime INTEGER NOT NULL,sha256 TEXT NOT NULL);",
    )?;
    Ok(())
}

#[derive(Default)]
pub(crate) struct State {
    online: Mutex<HashSet<String>>,
    /// One round at a time.
    round: Mutex<()>,
}

/// A paired computer as stored here.
#[derive(Clone)]
struct Known {
    id: String,
    name: String,
    os: String,
    fingerprint: String,
    address: String,
    seen_at: i64,
    same_as: Option<String>,
    ended: bool,
    tag: String,
}

#[derive(Serialize, Debug, Clone)]
pub struct Computer {
    pub id: String,
    pub name: String,
    pub os: String,
    pub online: bool,
    pub seen_at: i64,
    /// The other system of the same computer, when the owner said so.
    pub same_as: Option<String>,
    /// The other side ended the pairing.
    pub ended: bool,
    pub games: usize,
}

#[derive(Serialize, Debug)]
pub struct Computers {
    /// The same switch as for a TV or phone.
    pub on: bool,
    pub error: String,
    pub address: String,
    pub check: String,
    pub code: Option<String>,
    pub code_seconds: u64,
    pub name: String,
    pub os: &'static str,
    pub computers: Vec<Computer>,
}

/// A game that at least one other computer has.
#[derive(Serialize, Debug)]
pub struct SharedGame {
    /// The same while the same copies are there.
    pub id: String,
    /// This library's entries of the game.
    pub local: Vec<String>,
    pub copies: Vec<Copy>,
    pub cover_path: Option<PathBuf>,
    #[serde(flatten)]
    pub about: Listing,
}

#[derive(Serialize, Debug)]
pub struct SharedLibrary {
    pub name: String,
    pub os: &'static str,
    pub computers: Vec<Computer>,
    pub games: Vec<SharedGame>,
    /// Entries of this library that the owner linked by hand.
    pub linked: Vec<String>,
    /// The disks of this library's games.
    pub drives: BTreeMap<String, String>,
}

/// A computer that answered on the network and is not paired yet.
#[derive(Serialize, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub address: String,
}

/// What the owner compares before typing the code.
#[derive(Serialize, Debug)]
pub struct Look {
    pub name: String,
    pub address: String,
    pub fingerprint: String,
    pub check: String,
}

/// A game on one computer; `computer` is empty for this one.
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub computer: String,
    pub game: String,
}

/// What two computers tell each other while pairing. `token` is what the receiver uses
/// to call the sender.
#[derive(Serialize, Deserialize)]
struct Introduction {
    #[serde(default)]
    code: String,
    id: String,
    name: String,
    os: String,
    token: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    fingerprint: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Catalogue {
    name: String,
    os: String,
    tag: String,
    /// Left out when the asker already has this list.
    games: Option<Vec<Listing>>,
    /// The same for films and music. Left out by an older Marquee.
    #[serde(default)]
    media: Option<Media>,
}

fn err(message: impl Into<String>) -> AppError {
    AppError::new("COMPUTERS", message.into())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn secret() -> String {
    let random = || uuid::Uuid::new_v4().simple().to_string();
    format!("{}{}", random(), random())
}

fn hash(secret: &str) -> String {
    format!("{:x}", Sha256::digest(format!("marquee-computer:{secret}")))
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Introduction {
    fn check(&self, own: &str) -> Result<()> {
        if self.id == own {
            return Err(err(
                "This is the same library. Pair another computer's Marquee",
            ));
        }
        if uuid::Uuid::parse_str(&self.id).is_err() || !is_hex(&self.token, 64) {
            return Err(err("That computer gave an unexpected answer"));
        }
        crate::devices::check_name(&self.name)
    }
}

fn known_os(os: &str) -> &'static str {
    ["windows", "linux", "macos"]
        .into_iter()
        .find(|known| *known == os)
        .unwrap_or_default()
}

/// `192.168.1.20` or `192.168.1.20:47831`.
fn parse_address(text: &str) -> Result<SocketAddr> {
    let text = text.trim();
    let address = text
        .parse::<SocketAddr>()
        .or_else(|_| {
            text.parse::<IpAddr>()
                .map(|ip| (ip, crate::devices::PORT).into())
        })
        .map_err(|_| err("Type the address as the other computer shows it"))?;
    if !marquee_torrent::is_local_ip(address.ip()) || address.port() == 0 {
        return Err(err("Only a computer in your home network can be used"));
    }
    Ok(address)
}

/// This computer's address as `other` sees it. Nothing is sent.
fn address_towards(other: IpAddr) -> Option<IpAddr> {
    let any: IpAddr = match other {
        IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        IpAddr::V6(_) => std::net::Ipv6Addr::UNSPECIFIED.into(),
    };
    let socket = UdpSocket::bind((any, 0)).ok()?;
    socket.connect((other, 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    marquee_torrent::is_local_ip(ip).then_some(ip)
}

/// Ask the network where Marquee is; the answers of the next second.
fn search(targets: &[SocketAddr]) -> Vec<Found> {
    let own = crate::devices::own_address().unwrap_or(Ipv4Addr::UNSPECIFIED.into());
    // From the address of the home network: Windows would otherwise pick any adapter.
    let Ok(socket) =
        UdpSocket::bind((own, 0)).or_else(|_| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)))
    else {
        return Vec::new();
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(150)));
    let started = Instant::now();
    let mut asked = 0;
    let mut found = Vec::new();
    let mut answer = [0; 512];
    while started.elapsed() < Duration::from_millis(1200) && found.len() < 32 {
        // A datagram can get lost, so ask twice.
        if asked == 0 || asked == 1 && started.elapsed() > Duration::from_millis(400) {
            asked += 1;
            for target in targets {
                let _ = socket.send_to(b"marquee?", target);
            }
        }
        let Ok((length, peer)) = socket.recv_from(&mut answer) else {
            continue;
        };
        let Ok(said) = serde_json::from_slice::<Value>(&answer[..length]) else {
            continue;
        };
        let port = said["port"].as_u64().and_then(|p| u16::try_from(p).ok());
        let (Some("marquee"), Some(port), Some(name)) =
            (said["app"].as_str(), port, said["name"].as_str())
        else {
            continue;
        };
        if port == 0
            || !marquee_torrent::is_local_ip(peer.ip())
            || crate::devices::check_name(name).is_err()
        {
            continue;
        }
        let one = Found {
            name: name.to_string(),
            address: SocketAddr::new(peer.ip(), port).to_string(),
        };
        if !found.contains(&one) {
            found.push(one);
        }
    }
    found
}

fn search_targets() -> Vec<SocketAddr> {
    // Tests must not disturb the real network.
    if cfg!(test) {
        return Vec::new();
    }
    vec![(Ipv4Addr::BROADCAST, crate::devices::PORT).into()]
}

/// Asks the other computers from time to time, until the returned end is dropped.
pub(crate) fn start(core: &Arc<Core>) -> Sender<()> {
    let (wake, woken) = std::sync::mpsc::channel();
    let core = Arc::downgrade(core);
    let run = move |woken: Receiver<()>, core: Weak<Core>| {
        let mut pause = Duration::ZERO;
        loop {
            match woken.recv_timeout(pause) {
                Err(RecvTimeoutError::Disconnected) => return,
                Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            }
            while woken.try_recv().is_ok() {}
            let Some(core) = core.upgrade() else { return };
            let finished = core.computers_round();
            pause = if finished { ROUND } else { HASH_TIME };
        }
    };
    // Tests ask by themselves.
    if !cfg!(test) {
        std::thread::spawn(move || run(woken, core));
    }
    wake
}

/// A request of a paired computer. These, a game's cover, and nothing else.
pub(crate) fn command(
    core: &Arc<Core>,
    computer: &str,
    command: &str,
    args: &Value,
) -> Result<Value> {
    let text = |name| args.get(name).and_then(Value::as_str).unwrap_or_default();
    match command {
        "catalogue" => core.computer_catalogue(computer, text("have"), text("address")),
        "unpair" => {
            core.computer_ended(computer)?;
            Ok(Value::Null)
        }
        _ => Err(AppError::new("FORBIDDEN", "Not available to a computer")),
    }
}

/// Another computer types the code shown here.
pub(crate) fn admit(core: &Arc<Core>, body: Value) -> Result<Value> {
    let them: Introduction =
        serde_json::from_value(body).map_err(|_| err("The request is not complete"))?;
    let own = core.computer_id()?;
    them.check(&own)?;
    let address = parse_address(&them.address)?;
    if !is_hex(&them.fingerprint, 64) {
        return Err(err("The request is not complete"));
    }
    core.use_code(crate::devices::CodeFor::Computer, &them.code)?;
    let token = secret();
    core.computer_save(&them, address, &them.fingerprint, &token)?;
    core.events.emit(CoreEvent::ComputersChanged);
    core.wake_computers();
    Ok(serde_json::to_value(Introduction {
        code: String::new(),
        id: own,
        name: crate::devices::computer_name(),
        os: std::env::consts::OS.to_string(),
        token,
        address: String::new(),
        fingerprint: String::new(),
    })?)
}

impl Core {
    /// Names this library to other computers; made once.
    fn computer_id(&self) -> Result<String> {
        self.with_db(|db| {
            if let Some(id) = db.get_setting(OWN_ID)? {
                return Ok(id);
            }
            let id = uuid::Uuid::new_v4().to_string();
            db.set_setting(OWN_ID, &id)?;
            Ok(id)
        })
    }

    fn computer_token_path(&self, id: &str) -> PathBuf {
        self.paths.data_dir.join("devices/computers").join(id)
    }

    /// Remember a computer. `ours` is the secret it calls this one with; only a hash of
    /// it is kept.
    fn computer_save(
        &self,
        them: &Introduction,
        address: SocketAddr,
        fingerprint: &str,
        ours: &str,
    ) -> Result<()> {
        let count: usize = self.with_db(|db| {
            Ok(db.conn.query_row(
                "SELECT COUNT(*) FROM paired_computers WHERE id<>?1",
                [&them.id],
                |r| r.get(0),
            )?)
        })?;
        if count >= MAX_COMPUTERS {
            return Err(err("Too many computers. Remove one in Marquee's settings"));
        }
        let path = self.computer_token_path(&them.id);
        fs::create_dir_all(path.parent().unwrap_or(&path))?;
        crate::devices::private_file(&path, them.token.as_bytes())?;
        self.with_db(|db| {
            db.conn.execute(
                "INSERT INTO paired_computers(id,name,os,fingerprint,address,secret_hash,paired_at,seen_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?7)
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name,os=excluded.os,
                    fingerprint=excluded.fingerprint,address=excluded.address,
                    secret_hash=excluded.secret_hash,paired_at=excluded.paired_at,
                    seen_at=excluded.seen_at,ended=0,tag='',games='[]'",
                params![
                    them.id,
                    them.name.trim(),
                    known_os(&them.os),
                    fingerprint,
                    address.to_string(),
                    hash(ours),
                    crate::devices::now()
                ],
            )?;
            Ok(())
        })
    }

    fn known_computers(&self) -> Result<Vec<Known>> {
        self.with_db(|db| {
            let mut statement = db.conn.prepare(
                "SELECT id,name,os,fingerprint,address,seen_at,same_as,ended,tag
                 FROM paired_computers ORDER BY rowid",
            )?;
            let rows = statement.query_map([], |r| {
                Ok(Known {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    os: r.get(2)?,
                    fingerprint: r.get(3)?,
                    address: r.get(4)?,
                    seen_at: r.get(5)?,
                    same_as: r.get(6)?,
                    ended: r.get(7)?,
                    tag: r.get(8)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    fn known_computer(&self, id: &str) -> Result<Known> {
        self.known_computers()?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| err("That computer is not paired"))
    }

    /// The last list of games each computer gave.
    fn computer_lists(&self) -> Result<Vec<(String, Vec<Listing>)>> {
        let lists: Vec<(String, String)> = self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT id,games FROM paired_computers WHERE ended=0 ORDER BY rowid")?;
            let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        Ok(lists
            .into_iter()
            .map(|(id, games)| (id, serde_json::from_str(&games).unwrap_or_default()))
            .collect())
    }

    fn computer_media_lists(&self) -> Result<Vec<(String, Media)>> {
        let lists: Vec<(String, String)> = self.with_db(|db| {
            let mut statement = db.conn.prepare(
                "SELECT computer,media FROM computer_media
                 JOIN paired_computers p ON p.id=computer WHERE ended=0 ORDER BY p.rowid",
            )?;
            let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        Ok(lists
            .into_iter()
            .map(|(id, media)| (id, serde_json::from_str(&media).unwrap_or_default()))
            .collect())
    }

    /// The paired computer that holds this secret.
    pub(crate) fn computer_from(&self, token: Option<&str>) -> Option<String> {
        let hash = hash(token?);
        self.with_db(|db| {
            Ok(db
                .conn
                .query_row(
                    "SELECT id FROM paired_computers WHERE secret_hash=?1 AND ended=0",
                    [hash],
                    |r| r.get(0),
                )
                .optional()?)
        })
        .ok()?
    }

    fn computer_catalogue(&self, computer: &str, have: &str, address: &str) -> Result<Value> {
        // Its address can change; its certificate is compared before anything is sent.
        if let Ok(address) = parse_address(address) {
            self.with_db(|db| {
                db.conn.execute(
                    "UPDATE paired_computers SET address=?2 WHERE id=?1 AND address<>?2",
                    params![computer, address.to_string()],
                )?;
                Ok(())
            })?;
        }
        if !lock(&self.computers.online).contains(computer) {
            self.wake_computers();
        }
        // The first list should already say which files are the same.
        if have.is_empty() {
            self.hash_media()?;
        }
        let games: Vec<_> = self
            .own_games()?
            .into_iter()
            .filter(|(_, here)| *here)
            .map(|(game, _)| game)
            .collect();
        let media = self.own_media()?;
        let tag = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&(&games, &media))?)
        );
        Ok(serde_json::to_value(Catalogue {
            name: crate::devices::computer_name(),
            os: std::env::consts::OS.to_string(),
            media: (tag != have).then_some(media),
            games: (tag != have).then_some(games),
            tag,
        })?)
    }

    /// The other side removed this computer: its games are no longer shown, and it has
    /// no more access here. The entry stays until the owner removes it or pairs again.
    fn computer_ended(&self, id: &str) -> Result<()> {
        self.with_db(|db| {
            db.conn.execute(
                "UPDATE paired_computers SET ended=1,secret_hash='',tag='',games='[]' WHERE id=?1",
                [id],
            )?;
            db.conn
                .execute("DELETE FROM computer_media WHERE computer=?1", [id])?;
            Ok(())
        })?;
        let _ = fs::remove_file(self.computer_token_path(id));
        lock(&self.computers.online).remove(id);
        self.events.emit(CoreEvent::ComputersChanged);
        Ok(())
    }

    fn computer_client(&self, computer: &Known, address: SocketAddr) -> Result<Client> {
        let token = fs::read_to_string(self.computer_token_path(&computer.id))
            .map_err(|_| err("Pair that computer again"))?;
        Client::new(address, Some(&computer.fingerprint), &token)
    }

    /// Ask one computer for its games. True when something here changed.
    fn computer_visit(&self, computer: &Known, address: SocketAddr) -> Result<bool> {
        let client = self.computer_client(computer, address)?;
        let own = address_towards(address.ip())
            .zip(self.devices_port())
            .map(|(ip, port)| SocketAddr::new(ip, port).to_string());
        let answer = client.post(
            "/api/catalogue",
            &json!({"have": computer.tag, "address": own}),
        )?;
        let said: Catalogue = serde_json::from_value(answer)
            .map_err(|_| err("That computer gave an unexpected answer"))?;
        let name = match crate::devices::check_name(&said.name) {
            Ok(()) => said.name.trim(),
            Err(_) => &computer.name,
        };
        let os = known_os(&said.os);
        let games = said.games.map(|games| {
            games
                .into_iter()
                .filter(Listing::valid)
                .take(MAX_GAMES)
                .collect::<Vec<_>>()
        });
        let changed = games.is_some() || name != computer.name || os != computer.os;
        let games = games.map(|g| serde_json::to_string(&g)).transpose()?;
        let media = said
            .media
            .map(|media| serde_json::to_string(&media.checked()));
        let media = media.transpose()?;
        self.with_db(|db| {
            db.conn.execute(
                "UPDATE paired_computers SET name=?2,os=?3,address=?4,seen_at=?5,
                    tag=CASE WHEN ?7 IS NULL THEN tag ELSE ?6 END,games=COALESCE(?7,games)
                 WHERE id=?1 AND ended=0",
                params![
                    computer.id,
                    name,
                    os,
                    address.to_string(),
                    crate::devices::now(),
                    said.tag,
                    games
                ],
            )?;
            if let Some(media) = media {
                db.conn.execute(
                    "INSERT OR REPLACE INTO computer_media(computer,media)
                     SELECT id,?2 FROM paired_computers WHERE id=?1 AND ended=0",
                    params![computer.id, media],
                )?;
            }
            Ok(())
        })?;
        Ok(changed)
    }

    /// Ask every computer once, look for those that moved, and get new covers. False
    /// while files are still being read to know them by content.
    pub(crate) fn computers_round(&self) -> bool {
        let _one = lock(&self.computers.round);
        let computers: Vec<_> = match self.known_computers() {
            Ok(known) => known.into_iter().filter(|c| !c.ended).collect(),
            Err(_) => return true,
        };
        if computers.is_empty() || self.devices_port().is_none() {
            return true;
        }
        let finished = self.hash_media().unwrap_or(true);
        let visit =
            |computer: &Known, address: SocketAddr| match self.computer_visit(computer, address) {
                Ok(changed) => Some(changed),
                Err(error) if error.code == "UNAUTHORIZED" => {
                    let _ = self.computer_ended(&computer.id);
                    Some(true)
                }
                Err(_) => None,
            };
        let visits: Vec<_> = std::thread::scope(|scope| {
            let visit = &visit;
            let asked: Vec<_> = computers
                .iter()
                .map(|c| scope.spawn(move || visit(c, c.address.parse().ok()?)))
                .collect();
            asked
                .into_iter()
                .map(|thread| thread.join().ok().flatten())
                .collect()
        });
        let mut answered: HashMap<&str, bool> = HashMap::new();
        for (computer, visited) in computers.iter().zip(visits) {
            if let Some(changed) = visited {
                answered.insert(&computer.id, changed);
            }
        }
        if answered.len() < computers.len() {
            // A router can give out new addresses. The certificate tells who is who.
            for found in search(&search_targets()) {
                let Ok(address) = found.address.parse::<SocketAddr>() else {
                    continue;
                };
                for computer in &computers {
                    if !answered.contains_key(computer.id.as_str())
                        && computer.address != found.address
                    {
                        if let Some(changed) = visit(computer, address) {
                            answered.insert(&computer.id, changed);
                        }
                    }
                }
            }
        }
        let still: HashSet<_> = match self.known_computers() {
            Ok(known) => known
                .into_iter()
                .filter(|c| !c.ended)
                .map(|c| c.id)
                .collect(),
            Err(_) => return finished,
        };
        let online: HashSet<String> = answered
            .keys()
            .map(|id| id.to_string())
            .filter(|id| still.contains(id) && self.devices_port().is_some())
            .collect();
        let mut changed = answered.values().any(|changed| *changed);
        {
            let mut before = lock(&self.computers.online);
            changed |= *before != online;
            *before = online;
        }
        if changed {
            self.events.emit(CoreEvent::ComputersChanged);
        }
        if self.computer_covers().unwrap_or(false) {
            self.events.emit(CoreEvent::ComputersChanged);
        }
        finished
    }

    fn computers_online(&self) -> HashSet<String> {
        match self.devices_port() {
            Some(_) => lock(&self.computers.online).clone(),
            None => HashSet::new(),
        }
    }

    fn computer_views(&self, counts: &HashMap<String, usize>) -> Result<Vec<Computer>> {
        let online = self.computers_online();
        Ok(self
            .known_computers()?
            .into_iter()
            .map(|c| Computer {
                online: !c.ended && online.contains(&c.id),
                games: counts.get(&c.id).copied().unwrap_or(0),
                id: c.id,
                name: c.name,
                os: c.os,
                seen_at: c.seen_at,
                same_as: c.same_as,
                ended: c.ended,
            })
            .collect())
    }

    pub fn computers_state(&self) -> Result<Computers> {
        let access = self.devices_access(crate::devices::CodeFor::Computer)?;
        let counts = self
            .computer_lists()?
            .into_iter()
            .map(|(id, games)| (id, games.len()))
            .collect();
        Ok(Computers {
            on: access.on,
            error: access.error,
            address: access.address,
            check: access.check,
            code: access.code,
            code_seconds: access.code_seconds,
            name: crate::devices::computer_name(),
            os: std::env::consts::OS,
            computers: self.computer_views(&counts)?,
        })
    }

    /// Show a code for one other computer.
    pub fn computers_code(&self) -> Result<Computers> {
        self.show_code(crate::devices::CodeFor::Computer)?;
        self.computers_state()
    }

    pub fn computers_code_cancel(&self) -> Result<Computers> {
        self.devices_code_cancel()?;
        self.computers_state()
    }

    /// Other computers with Marquee in the home network.
    pub fn computers_find(&self) -> Result<Vec<Found>> {
        let own = crate::devices::own_address()
            .zip(self.devices_port())
            .map(|(ip, port)| SocketAddr::new(ip, port).to_string());
        let mut found = search(&search_targets());
        found.retain(|f| Some(&f.address) != own.as_ref());
        found.sort_by(|a, b| a.name.cmp(&b.name).then(a.address.cmp(&b.address)));
        Ok(found)
    }

    /// Who is at this address, before the code is typed.
    pub fn computers_look(&self, address: &str) -> Result<Look> {
        let address = parse_address(address)?;
        let client = Client::new(address, None, "")?;
        let said = client.get("/hello")?;
        let name = said["name"].as_str().unwrap_or_default();
        if said["app"] != "marquee" || crate::devices::check_name(name).is_err() {
            return Err(err("No Marquee answered at that address"));
        }
        let fingerprint = client.fingerprint().unwrap_or_default();
        if !is_hex(&fingerprint, 64) {
            return Err(err("No Marquee answered at that address"));
        }
        Ok(Look {
            name: name.to_string(),
            address: address.to_string(),
            check: crate::devices::check(&fingerprint),
            fingerprint,
        })
    }

    /// Pair with the computer that showed `code`. Both then list each other's games.
    pub fn computers_pair(
        &self,
        address: &str,
        fingerprint: &str,
        code: &str,
    ) -> Result<Computers> {
        let address = parse_address(address)?;
        let (port, ours) = self
            .devices_identity()
            .ok_or_else(|| err("Turn on access from your other devices first"))?;
        if !is_hex(fingerprint, 64) {
            return Err(err("Look for the other computer again"));
        }
        if fingerprint == ours {
            return Err(err("That is this computer"));
        }
        let own_ip = address_towards(address.ip())
            .ok_or_else(|| err("This computer is not on a home network"))?;
        let own = self.computer_id()?;
        let token = secret();
        let client = Client::new(address, Some(fingerprint), "")?;
        let answer = client.post(
            "/pair-computer",
            &serde_json::to_value(Introduction {
                code: code.split_whitespace().collect(),
                id: own.clone(),
                name: crate::devices::computer_name(),
                os: std::env::consts::OS.to_string(),
                token: token.clone(),
                address: SocketAddr::new(own_ip, port).to_string(),
                fingerprint: ours,
            })?,
        )?;
        let them: Introduction = serde_json::from_value(answer)
            .map_err(|_| err("That computer gave an unexpected answer"))?;
        them.check(&own)?;
        self.computer_save(&them, address, fingerprint, &token)?;
        self.events.emit(CoreEvent::ComputersChanged);
        self.wake_computers();
        self.computers_state()
    }

    /// End the pairing on both sides, or here only when the other one is off: it then
    /// finds out by itself. Only the list of its games goes; no game is touched.
    pub fn computers_remove(&self, id: &str) -> Result<Computers> {
        let computer = self.known_computer(id)?;
        let client = computer
            .address
            .parse()
            .ok()
            .and_then(|address| self.computer_client(&computer, address).ok());
        self.with_db(|db| {
            db.conn
                .execute("DELETE FROM paired_computers WHERE id=?1", [id])?;
            db.conn
                .execute("DELETE FROM computer_media WHERE computer=?1", [id])?;
            db.conn.execute(
                "UPDATE paired_computers SET same_as=NULL WHERE same_as=?1",
                [id],
            )?;
            db.conn.execute(
                "DELETE FROM computer_links WHERE a_computer=?1 OR b_computer=?1",
                [id],
            )?;
            Ok(())
        })?;
        let _ = fs::remove_file(self.computer_token_path(id));
        lock(&self.computers.online).remove(id);
        let _ = self.prune_covers();
        if let Some(client) = client {
            std::thread::spawn(move || client.post("/api/unpair", &json!({})));
        }
        self.events.emit(CoreEvent::ComputersChanged);
        self.computers_state()
    }

    /// Say that a computer is the other system of one that starts either of two.
    pub fn computers_same(&self, id: &str, other: Option<&str>) -> Result<Computers> {
        self.known_computer(id)?;
        if let Some(other) = other {
            let other = self.known_computer(other)?;
            if other.id == id || other.same_as.is_some() {
                return Err(err("Choose another computer"));
            }
        }
        self.with_db(|db| {
            // One step only: what pointed at this one follows it.
            db.conn.execute(
                "UPDATE paired_computers SET same_as=?2 WHERE id=?1 OR (same_as=?1 AND ?2 IS NOT NULL)",
                params![id, other],
            )?;
            Ok(())
        })?;
        self.events.emit(CoreEvent::ComputersChanged);
        self.computers_state()
    }

    /// Ask the other computers now.
    pub fn computers_refresh(&self) -> Result<Computers> {
        self.computers_round();
        self.computers_state()
    }

    fn computer_links(&self) -> Result<Vec<(Place, Place)>> {
        self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT a_computer,a_game,b_computer,b_game FROM computer_links")?;
            let rows = statement.query_map([], |r| {
                Ok((
                    Place {
                        computer: r.get(0)?,
                        game: r.get(1)?,
                    },
                    Place {
                        computer: r.get(2)?,
                        game: r.get(3)?,
                    },
                ))
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// The owner says that two copies are the same game.
    pub fn computers_link(&self, a: Place, b: Place) -> Result<()> {
        if a == b {
            return Err(err("Choose two different copies"));
        }
        let own = self.own_games()?;
        let lists = self.computer_lists()?;
        let system = |place: &Place| {
            let here = own.iter().map(|(game, _)| ("", game));
            let there = lists
                .iter()
                .flat_map(|(id, games)| games.iter().map(move |game| (id.as_str(), game)));
            here.chain(there)
                .find(|(computer, game)| *computer == place.computer && game.id == place.game)
                .map(|(_, game)| game.system.clone())
                .ok_or_else(|| err("That game is no longer in the list"))
        };
        if system(&a)? != system(&b)? {
            return Err(err("Both copies must be for the same system"));
        }
        self.with_db(|db| {
            db.conn.execute(
                "INSERT OR IGNORE INTO computer_links(a_computer,a_game,b_computer,b_game) VALUES(?1,?2,?3,?4)",
                params![a.computer, a.game, b.computer, b.game],
            )?;
            Ok(())
        })?;
        self.events.emit(CoreEvent::ComputersChanged);
        Ok(())
    }

    /// Undo the owner's links of one copy.
    pub fn computers_unlink(&self, copy: Place) -> Result<()> {
        self.with_db(|db| {
            db.conn.execute(
                "DELETE FROM computer_links WHERE (a_computer=?1 AND a_game=?2) OR (b_computer=?1 AND b_game=?2)",
                params![copy.computer, copy.game],
            )?;
            Ok(())
        })?;
        self.events.emit(CoreEvent::ComputersChanged);
        Ok(())
    }

    /// Every game another computer has, with this library's own entry where there is one.
    pub fn computers_library(&self) -> Result<SharedLibrary> {
        let lists = self.computer_lists()?;
        let counts = lists
            .iter()
            .map(|(id, games)| (id.clone(), games.len()))
            .collect();
        let computers = self.computer_views(&counts)?;
        let links = self.computer_links()?;
        let own: Vec<_> = self
            .own_games()?
            .into_iter()
            .map(|(game, _)| game)
            .collect();
        let drives = own
            .iter()
            .filter_map(|game| Some((game.id.clone(), game.drive.as_ref()?.to_string())))
            .collect();
        let covers = self.stored_covers();
        let games = merge(&own, &lists, &links)
            .into_iter()
            .map(|group| SharedGame {
                cover_path: group
                    .copies
                    .iter()
                    .find_map(|c| covers.get(&cover_name(&c.computer, &c.game, &c.cover)?))
                    .cloned(),
                id: group.id,
                local: group.local,
                copies: group.copies,
                about: group.about,
            })
            .collect();
        let linked: BTreeSet<String> = links
            .into_iter()
            .flat_map(|(a, b)| [a, b])
            .filter(|place| place.computer.is_empty())
            .map(|place| place.game)
            .collect();
        Ok(SharedLibrary {
            name: crate::devices::computer_name(),
            os: std::env::consts::OS,
            computers,
            games,
            linked: linked.into_iter().collect(),
            drives,
        })
    }

    /// The covers of other computers' games kept here, by name without the ending.
    fn stored_covers(&self) -> HashMap<String, PathBuf> {
        let Ok(folder) = fs::read_dir(self.paths.cache_dir.join("art")) else {
            return HashMap::new();
        };
        folder
            .flatten()
            .map(|entry| entry.path())
            .filter_map(|path| {
                let name = path.file_stem()?.to_str()?;
                name.starts_with(COVER_PREFIX)
                    .then(|| (name.to_string(), path.clone()))
            })
            .collect()
    }

    /// Covers are kept only for games this library has no entry for.
    fn wanted_covers(&self) -> Result<HashMap<String, (String, String)>> {
        let lists = self.computer_lists()?;
        let own: Vec<_> = self
            .own_games()?
            .into_iter()
            .map(|(game, _)| game)
            .collect();
        Ok(merge(&own, &lists, &self.computer_links()?)
            .into_iter()
            .filter(|group| group.local.is_empty())
            .flat_map(|group| group.copies)
            .filter_map(|copy| {
                let name = cover_name(&copy.computer, &copy.game, &copy.cover)?;
                Some((name, (copy.computer, copy.game)))
            })
            .collect())
    }

    fn prune_covers(&self) -> Result<()> {
        let wanted = self.wanted_covers()?;
        for (name, path) in self.stored_covers() {
            if !wanted.contains_key(&name) {
                let _ = fs::remove_file(path);
            }
        }
        Ok(())
    }

    /// Fetch what is missing from the computers that are on. True when any came.
    fn computer_covers(&self) -> Result<bool> {
        self.prune_covers()?;
        let stored = self.stored_covers();
        let online = self.computers_online();
        let mut missing: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (name, (computer, game)) in self.wanted_covers()? {
            if online.contains(&computer) && !stored.contains_key(&name) {
                missing.entry(computer).or_default().push((name, game));
            }
        }
        let folder = self.paths.cache_dir.join("art");
        let mut any = false;
        for (computer, covers) in missing {
            let computer = self.known_computer(&computer)?;
            let Ok(address) = computer.address.parse() else {
                continue;
            };
            let client = self.computer_client(&computer, address)?;
            fs::create_dir_all(&folder)?;
            for (name, game) in covers {
                match client.cover(&game) {
                    Ok(bytes) => {
                        let Some(ending) = image_ending(&bytes) else {
                            continue;
                        };
                        let mut file = tempfile::NamedTempFile::new_in(&folder)?;
                        file.write_all(&bytes)?;
                        file.persist(folder.join(format!("{name}.{ending}")))
                            .map_err(|e| e.error)?;
                        any = true;
                    }
                    // It went off, or ended the pairing: the next round sorts it out.
                    Err(e) if e.code != "COMPUTERS" => break,
                    Err(_) => {}
                }
            }
        }
        Ok(any)
    }

    /// The cover another computer asks for, by the game's id.
    pub(crate) fn cover_for_computer(&self, game: &str) -> Option<(PathBuf, Vec<u8>)> {
        let snapshot = self.snapshot().ok()?;
        let edition = snapshot.editions.into_iter().find(|e| e.id == game)?;
        let path = edition.cover_path?;
        let bytes = fs::read(&path).ok()?;
        image_ending(&bytes).map(|_| (path, bytes))
    }

    /// Read small files that have no serial, so that the same file on another computer
    /// is known to be the same. False when there is more to read.
    fn hash_media(&self) -> Result<bool> {
        let started = Instant::now();
        let known = self.media_hashes()?;
        let snapshot = self.snapshot()?;
        for media in snapshot.media {
            if !media.available
                || games::serial_key(media.serial.as_deref()).is_some()
                || media.size_bytes == 0
                || media.size_bytes > HASH_LIMIT
                || known.get(&media.id).is_some_and(|(size, time, _)| {
                    (*size, *time) == (media.size_bytes, media.mtime)
                })
                || !media.path.is_file()
            {
                continue;
            }
            if started.elapsed() > HASH_TIME {
                return Ok(false);
            }
            let Ok(mut file) = fs::File::open(&media.path) else {
                continue;
            };
            let mut hasher = Sha256::new();
            if std::io::copy(&mut file, &mut hasher).is_err() {
                continue;
            }
            let digest = format!("{:x}", hasher.finalize());
            self.with_db(|db| {
                db.conn.execute(
                    "INSERT OR REPLACE INTO media_hashes(media_id,size_bytes,mtime,sha256) VALUES(?1,?2,?3,?4)",
                    params![media.id, media.size_bytes, media.mtime, digest],
                )?;
                Ok(())
            })?;
        }
        Ok(true)
    }

    fn media_hashes(&self) -> Result<HashMap<String, (u64, i64, String)>> {
        self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT media_id,size_bytes,mtime,sha256 FROM media_hashes")?;
            let rows =
                statement.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?;
            Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
        })
    }

    /// This library's games as the other computers see them, and whether to tell them:
    /// the files are here, or on a disk that is known but not connected.
    fn own_games(&self) -> Result<Vec<(Listing, bool)>> {
        let hashes = self.media_hashes()?;
        let snapshot = self.snapshot()?;
        let mut drives = self.drives()?;
        let media: HashMap<_, _> = snapshot.media.iter().map(|m| (m.id.as_str(), m)).collect();
        Ok(snapshot
            .editions
            .iter()
            .filter(|e| e.disc_of.is_none())
            .map(|e| {
                let file = e.media_id.as_deref().and_then(|id| media.get(id));
                let hash = file.and_then(|m| {
                    let (size, time, hash) = hashes.get(&m.id)?;
                    ((*size, *time) == (m.size_bytes, m.mtime)).then(|| hash.clone())
                });
                let cover = e.cover_path.as_ref().and_then(|path| {
                    let about = fs::metadata(path).ok()?;
                    let time = about.modified().ok()?;
                    let time = time.duration_since(std::time::UNIX_EPOCH).ok()?;
                    let seen = format!("{}:{}", about.len(), time.as_millis());
                    Some(short_hash(&seen))
                });
                let info = e.info.clone().unwrap_or_default();
                let drive = file.and_then(|m| Core::game_drive(&mut drives, &m.path));
                let installer = e.installer.as_deref();
                let drive = drive.or_else(|| {
                    let path = installer?;
                    drives.of(match path.is_file() {
                        true => path.parent()?,
                        false => path,
                    })
                });
                let away = e.missing && drive.as_ref().is_some_and(|(_, here)| !here);
                let told = match installer {
                    Some(path) => path.exists(),
                    None => !e.missing && e.wanted.is_none(),
                };
                let game = Listing {
                    id: e.id.clone(),
                    system: e.system.clone(),
                    title: e.title.clone(),
                    serial: e.serial.clone(),
                    region: e.region.clone(),
                    hash,
                    bytes: file.map(|m| m.size_bytes).unwrap_or(0),
                    discs: e.disc_count,
                    cover,
                    year: info.year,
                    genre: info.genre,
                    developer: info.developer,
                    publisher: info.publisher,
                    players: info.players,
                    description: info.description,
                    drive: drive.map(|(drive, _)| drive),
                    away,
                    installer: installer.is_some(),
                };
                (game, told || away)
            })
            .collect())
    }
}

fn short_hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))[..20].to_string()
}

/// A new cover gets a new name. Nothing of the other computer's text goes into it.
fn cover_name(computer: &str, game: &str, cover: &Option<String>) -> Option<String> {
    let cover = cover.as_ref()?;
    Some(format!(
        "{COVER_PREFIX}{}",
        short_hash(&json!([computer, game, cover]).to_string())
    ))
}

fn image_ending(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
