//! Games for the owner's other devices: the list, and starting one on this computer's
//! private screen, from where the device receives it as a Moonlight stream.
//!
//! The streaming host knows its callers by certificate, and a running game belongs to the
//! one that started it. All the owner's devices therefore share one, which they get over
//! the connection they are already paired on: a game started on the TV continues on the
//! phone, and nobody types a second code.
use crate::error::Result;
use crate::Core;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rusqlite::OptionalExtension;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

/// The stream's own ports are fixed; the device takes the address it already uses.
const STREAM_PORT: u16 = 47989;

/// A screen that has not said it is there for this long is gone.
const SILENCE: Duration = Duration::from_secs(4);

/// The game has one picture, and the streaming host mixes two receivers up. So the
/// devices take turns: the one that asks last gets it, once the one before has left.
#[derive(Default)]
pub(crate) struct Turn {
    device: String,
    /// When it last said that it shows the game.
    seen: Option<Instant>,
    leaving: Option<(String, Instant)>,
}

impl Turn {
    fn take(&mut self, device: &str) {
        if self.device == device {
            return;
        }
        let before = std::mem::replace(&mut self.device, device.to_string());
        if let Some(seen) = self.seen.take() {
            self.leaving = Some((before, seen));
        }
        self.leaving.take_if(|(before, _)| before == device);
    }

    /// The device shows the game and asks whether it still may.
    fn still(&mut self, device: &str, now: Instant) -> bool {
        // After a restart nobody is remembered.
        if self.device.is_empty() {
            self.device = device.to_string();
        }
        match &mut self.leaving {
            _ if self.device == device => self.seen = Some(now),
            Some((before, seen)) if before == device => *seen = now,
            _ => {}
        }
        self.device == device
    }

    fn left(&mut self, device: &str) {
        self.leaving.take_if(|(before, _)| before == device);
        if self.device == device {
            self.seen = None;
        }
    }

    fn free(&self, now: Instant) -> bool {
        !matches!(&self.leaving, Some((_, seen)) if now.duration_since(*seen) < SILENCE)
    }
}

#[derive(Serialize)]
struct Game {
    id: String,
    title: String,
    system: String,
    /// The system's id; the touch buttons follow it.
    console: String,
    /// Asked for at `/art/`.
    cover: Option<String>,
    year: Option<i64>,
    genre: Option<String>,
    players: Option<i64>,
    developer: Option<String>,
    description: Option<String>,
    favorite: bool,
    last_played_at: Option<String>,
    playtime_seconds: i64,
    /// Whether its emulator is installed and takes a device's controller. The others are
    /// for looking at.
    streams: bool,
    /// More than one can be changed while playing.
    discs: u32,
}

/// `None` for a command that is not about games.
pub(crate) fn command(
    core: &Arc<Core>,
    secret: &str,
    command: &str,
    args: &Value,
) -> Option<Result<Value>> {
    let text = |name| args.get(name).and_then(Value::as_str).unwrap_or_default();
    Some(match command {
        "games" => core
            .device_game_list()
            .and_then(|games| Ok(serde_json::to_value(games)?)),
        "game_play" => core.headless_launch_for_device(text("id")).map(|()| {
            core.device_turn().take(secret);
            Value::Null
        }),
        "game_state" => core.device_game_state(),
        "game_key" => {
            core.device_turn().still(secret, Instant::now());
            core.device_stream_key()
        }
        "game_here" => core.device_game_here(secret),
        "game_left" => {
            core.device_turn().left(secret);
            Ok(Value::Null)
        }
        "game_stop" => core.headless_stop().map(|()| Value::Null),
        _ => return None,
    })
}

impl Core {
    fn device_turn(&self) -> MutexGuard<'_, Turn> {
        self.device_turn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Asked every second by the device that shows the game, so this has to be cheap.
    fn device_game_here(&self, secret: &str) -> Result<Value> {
        let next = {
            let mut turn = self.device_turn();
            let here = turn.still(secret, Instant::now());
            (!here).then(|| turn.device.clone())
        };
        let name: Option<String> = match &next {
            Some(device) => self.with_db(|db| {
                Ok(db
                    .conn
                    .query_row(
                        "SELECT name FROM paired_devices WHERE secret_hash=?1",
                        [device],
                        |r| r.get(0),
                    )
                    .optional()?)
            })?,
            None => None,
        };
        Ok(json!({ "here": next.is_none(), "next": name, "running": self.streamed_game_runs()? }))
    }

    fn device_game_list(&self) -> Result<Vec<Game>> {
        let snapshot = self.snapshot()?;
        let ready: HashSet<String> = snapshot
            .editions
            .iter()
            .map(|e| &e.system)
            .collect::<HashSet<_>>()
            .into_iter()
            .filter(|system| {
                crate::runners::pick_for_system(&snapshot.runners, system)
                    .and_then(|runner| crate::runners::emulator_for_runner(&runner.id))
                    .is_some_and(|emulator| emulator.gamepad)
            })
            .cloned()
            .collect();
        let names: HashMap<_, _> = snapshot
            .systems
            .into_iter()
            .map(|system| (system.id, system.display_name))
            .collect();
        Ok(snapshot
            .editions
            .into_iter()
            .filter(|e| !e.missing && e.wanted.is_none() && e.disc_of.is_none())
            .map(|e| {
                let info = e.info;
                Game {
                    streams: ready.contains(&e.system),
                    console: e.system.clone(),
                    system: names.get(&e.system).cloned().unwrap_or(e.system),
                    cover: e
                        .cover_path
                        .and_then(|path| Some(path.file_name()?.to_str()?.to_string())),
                    year: info.as_ref().and_then(|i| i.year),
                    genre: info.as_ref().and_then(|i| i.genre.clone()),
                    players: info.as_ref().and_then(|i| i.players),
                    developer: info.as_ref().and_then(|i| i.developer.clone()),
                    description: info.and_then(|i| i.description),
                    id: e.id,
                    // "Sonic 2", not "Sonic 2 (World) (Rev B)": this is read from a sofa.
                    title: Some(crate::romart::plain_title(&e.title))
                        .filter(|title| !title.is_empty())
                        .unwrap_or(e.title),
                    favorite: e.favorite,
                    last_played_at: e.last_played_at,
                    playtime_seconds: e.playtime_seconds,
                    discs: e.disc_count,
                }
            })
            .collect())
    }

    fn device_game_state(&self) -> Result<Value> {
        let status = self.headless_status(None)?;
        // While it starts, not answering yet is no error.
        let error = match status["busy"] == true {
            true => None,
            false => status
                .pointer("/error/message")
                .or(status.get("host_error").filter(|e| !e.is_null())),
        };
        Ok(json!({
            "starting": status["busy"],
            "ready": self.device_turn().free(Instant::now())
                && status["host_running"] == true
                && status["busy"] == false
                && status["app_id"].is_string(),
            "game": status["active_edition_id"],
            "playing": status["game_running"],
            "error": error,
            "port": STREAM_PORT,
            "app": crate::streaming::headless::APP,
        }))
    }

    /// What a device needs to receive the stream, and to know the host by.
    fn device_stream_key(&self) -> Result<Value> {
        let (certificate, key) = self.stream_certificate()?;
        let host = self
            .streaming_connection()?
            .data_dir
            .join("streaming/wolf/state/cert.pem");
        Ok(json!({
            "certificate": STANDARD.encode(certificate),
            "key": STANDARD.encode(key),
            "host": std::fs::read_to_string(host)?,
        }))
    }

    fn stream_key_folder(&self) -> PathBuf {
        self.paths.data_dir.join("devices/stream")
    }

    /// The certificate and private key the devices share, made when first needed.
    fn stream_certificate(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        crate::devices::certificate(&self.stream_key_folder())
    }

    /// The public half, as the host's start wants it.
    pub(crate) fn device_stream_certificate(&self) -> Result<String> {
        Ok(STANDARD.encode(self.stream_certificate()?.0))
    }

    /// A removed device still has the shared key, so the others get a new one.
    pub(crate) fn renew_stream_key(&self) -> Result<()> {
        match std::fs::remove_dir_all(self.stream_key_folder()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => self.close_device_host(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core(folder: &std::path::Path) -> Arc<Core> {
        Arc::new(Core::open_isolated(Some(folder.to_path_buf()), true).unwrap())
    }

    #[test]
    fn the_list_has_no_paths_and_leaves_out_what_cannot_be_played() {
        let temp = tempfile::tempdir().unwrap();
        let core = core(temp.path());
        let game = temp.path().join("Sonic (World) (Rev B).md");
        std::fs::write(&game, b"SEGA").unwrap();
        core.with_db(|db| {
            db.conn.execute_batch(
                "INSERT INTO editions(id,system,scan_title,imported_at) VALUES
                    ('a','genesis','Sonic (World) (Rev B)','2026-01-01'),
                    ('b','ps2','No files','2026-01-01');
                 INSERT INTO wanted(edition_id,status) VALUES('b','wishlist');",
            )?;
            db.upsert_media("m", "a", "rom", &game, 4, 1, None, None, None, None)?;
            db.conn
                .execute("UPDATE editions SET media_id='m' WHERE id='a'", [])?;
            Ok(())
        })
        .unwrap();
        let games = core.device_game_list().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Sonic");
        assert_eq!(games[0].console, "genesis");
        assert!(!games[0].streams, "no emulator is installed");
        let text = serde_json::to_string(&games).unwrap();
        assert!(!text.contains(temp.path().to_str().unwrap()), "{text}");
    }

    #[test]
    fn a_game_moves_to_the_next_screen_when_the_one_before_has_left() {
        let (mut turn, now) = (Turn::default(), Instant::now());
        turn.take("tv");
        assert!(turn.free(now) && turn.still("tv", now));
        turn.take("phone");
        assert!(!turn.free(now) && !turn.still("tv", now));
        turn.left("tv");
        assert!(turn.free(now) && turn.still("phone", now));
        // One that was switched off never says that it left.
        turn.take("tv");
        assert!(!turn.free(now) && turn.free(now + SILENCE));
        // Taking it back does not wait for itself.
        turn.take("phone");
        assert!(turn.free(now));
    }

    #[test]
    fn devices_share_one_key_until_one_of_them_is_removed() {
        let temp = tempfile::tempdir().unwrap();
        let core = core(temp.path());
        let first = core.device_stream_certificate().unwrap();
        assert_eq!(core.device_stream_certificate().unwrap(), first);
        core.with_db(|db| {
            db.conn
                .execute_batch("INSERT INTO paired_devices VALUES('gone','TV','hash',1,1);")?;
            Ok(())
        })
        .unwrap();
        core.devices_remove("gone").unwrap();
        assert_ne!(core.device_stream_certificate().unwrap(), first);
    }
}
