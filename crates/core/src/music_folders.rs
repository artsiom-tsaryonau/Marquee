//! Music that stays in the owner's own folders. One folder with songs is one album.
//!
//! Each file is read once, when it is new or has changed; listing the library reads
//! only the database, because a USB disk with thousands of songs is slow to ask.
use crate::error::{AppError, Result};
use crate::music_metadata::Tags;
use crate::music_names::tidy;
use crate::music_sheet::{self, Sheet};
use crate::Core;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use uuid::Uuid;

/// Marks a track that is a file in a folder, not a copy in Marquee's storage.
pub(crate) const IN_PLACE: &str = "file:";
const MAX_DEPTH: usize = 8;
const MAX_FILES: usize = 200_000;
/// An old disk serves a few readers well and many badly.
const READERS: usize = 4;
const COVER: u32 = 400;
/// Scans of a booklet can be large; more than this is not worth the wait.
const MAX_COVER_FILE: u64 = 20 * 1024 * 1024;
/// Songs cut out of long files, about sixty hours of them.
const MAX_PIECES: u64 = 20 * 1024 * 1024 * 1024;
const TIDIED: &str = "music_names_tidied";

/// One song at a time is cut out of its file.
static CUTTING: Mutex<()> = Mutex::new(());

pub(crate) fn ensure_tables(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS music_folders(path TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS music_folder_albums(directory TEXT PRIMARY KEY,folder TEXT NOT NULL,
            album_id TEXT NOT NULL UNIQUE,cover TEXT);
         CREATE TABLE IF NOT EXISTS music_folder_files(path TEXT PRIMARY KEY,folder TEXT NOT NULL,
            size INTEGER NOT NULL,modified INTEGER NOT NULL,duration REAL);
         CREATE TABLE IF NOT EXISTS music_pieces(media TEXT PRIMARY KEY,path TEXT NOT NULL,
            start REAL NOT NULL,length REAL);
         CREATE INDEX IF NOT EXISTS music_pieces_path ON music_pieces(path);
         CREATE INDEX IF NOT EXISTS music_folder_files_folder ON music_folder_files(folder);",
    )?;
    Ok(())
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct MusicScan {
    pub albums: usize,
    pub added: usize,
    pub updated: usize,
    pub unreadable: usize,
}

fn err(message: &str) -> AppError {
    AppError::new("MUSIC_FOLDER", message)
}

/// The type a browser is told, for the formats it can play as they are.
pub(crate) fn mime(path: &Path) -> Option<&'static str> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp3" => "audio/mpeg",
            "flac" => "audio/flac",
            "ogg" | "opus" => "audio/ogg",
            "wav" => "audio/wav",
            "m4a" => "audio/mp4",
            _ => return None,
        },
    )
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["jpg", "jpeg", "png"].contains(&e.to_ascii_lowercase().as_str()))
}

/// `CD1`, `CD 2 [Bonus Disc]`, `Disc 3`: one part of the album in the folder above.
fn disc(name: &str) -> Option<u32> {
    let name = name.to_lowercase();
    let rest = ["cd", "disc", "disk", "диск"]
        .iter()
        .find_map(|word| name.strip_prefix(word))?;
    let rest = rest.trim_start_matches([' ', '-', '_', '.', '#']);
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let next = rest[digits..].chars().next();
    if digits > 2 || next.is_some_and(char::is_alphanumeric) {
        return None;
    }
    rest[..digits].parse().ok()
}

struct Song {
    path: PathBuf,
    text: String,
    size: i64,
    modified: i64,
    disc: u32,
    /// Where its songs begin, when it is a whole album not yet cut.
    sheet: Option<Sheet>,
}

/// Songs by album folder, and the pictures beside them.
#[derive(Default)]
struct Walk {
    albums: BTreeMap<PathBuf, Vec<Song>>,
    pictures: HashMap<PathBuf, Vec<PathBuf>>,
    sheets: HashMap<PathBuf, Vec<PathBuf>>,
    songs: usize,
    unreadable: usize,
}

fn walk(folder: &Path, directory: &Path, depth: usize, found: &mut Walk) {
    let Ok(entries) = fs::read_dir(directory) else {
        found.unreadable += 1;
        return;
    };
    // The chosen folder itself is never a part of something above it.
    let part = (directory != folder)
        .then(|| disc(&directory.file_name()?.to_string_lossy()))
        .flatten();
    let album = match (part, directory.parent()) {
        (Some(_), Some(parent)) => parent,
        _ => directory,
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        // `file_type` does not follow links, so a link cannot lead out of the folder.
        match entry.file_type() {
            Ok(kind) if kind.is_dir() && depth < MAX_DEPTH => {
                walk(folder, &path, depth + 1, found);
            }
            Ok(kind) if kind.is_file() && is_picture(&path) => {
                found
                    .pictures
                    .entry(directory.to_path_buf())
                    .or_default()
                    .push(path);
            }
            Ok(kind)
                if kind.is_file()
                    && path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("cue")) =>
            {
                found
                    .sheets
                    .entry(directory.to_path_buf())
                    .or_default()
                    .push(path);
            }
            Ok(kind) if kind.is_file() && mime(&path).is_some() && found.songs < MAX_FILES => {
                let (Some(text), Ok(meta)) = (path.to_str().map(str::to_owned), entry.metadata())
                else {
                    found.unreadable += 1;
                    continue;
                };
                found.songs += 1;
                found
                    .albums
                    .entry(album.to_path_buf())
                    .or_default()
                    .push(Song {
                        text,
                        size: meta.len() as i64,
                        modified: meta
                            .modified()
                            .ok()
                            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                            .map_or(0, |d| d.as_secs() as i64),
                        disc: part.unwrap_or(0),
                        sheet: None,
                        path,
                    });
            }
            _ => {}
        }
    }
}

impl Walk {
    /// Finds the sheets of the files that `wanted` names. Most sheets lie beside songs
    /// that are files already; those are not opened.
    fn read_sheets(&mut self, wanted: impl Fn(&Song) -> bool) {
        for songs in self.albums.values_mut() {
            let mut beside: HashMap<PathBuf, usize> = HashMap::new();
            for song in songs.iter() {
                if let Some(parent) = song.path.parent() {
                    *beside.entry(parent.to_path_buf()).or_default() += 1;
                }
            }
            for song in songs.iter_mut() {
                let Some(parent) = song.path.parent() else {
                    continue;
                };
                song.sheet = self
                    .sheets
                    .get(parent)
                    .filter(|sheets| beside[parent] <= sheets.len())
                    .filter(|_| wanted(song))
                    .and_then(|sheets| music_sheet::of(&song.path, sheets));
            }
        }
    }
}

/// How likely a picture is the front of the album; lower is better.
fn cover_rank(path: &Path) -> Option<u32> {
    let name = path.file_stem()?.to_string_lossy().to_lowercase();
    if ["cover", "folder", "front"].contains(&name.as_str()) {
        return Some(0);
    }
    if [
        "back", "cd", "disc", "disk", "inlay", "inside", "tray", "booklet", "matrix", "obi",
        "spectr", "spek", "audition",
    ]
    .iter()
    .any(|word| name.contains(word))
    {
        return None;
    }
    Some(if name.contains("front") || name.contains("cover") {
        1
    } else {
        2
    })
}

/// Pictures that may be the cover, best first: beside the songs, then in a folder
/// such as `Covers` or `Scans`, then in the parts of the album.
fn cover_files(album: &Path, pictures: &HashMap<PathBuf, Vec<PathBuf>>) -> Vec<PathBuf> {
    let mut found: Vec<(u32, u32, &PathBuf)> = Vec::new();
    for (directory, files) in pictures {
        let away = if directory == album {
            0
        } else if directory.parent() == Some(album) {
            1
        } else {
            continue;
        };
        // Any picture will do when it is the only one; among many it is a guess.
        let few = files.len() <= 3;
        found.extend(files.iter().filter_map(|file| {
            let rank = cover_rank(file)?;
            (rank < 2 || few).then_some((rank, away, file))
        }));
    }
    found.sort();
    found.into_iter().take(4).map(|f| f.2.clone()).collect()
}

fn thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader.decode().ok()?.thumbnail(COVER, COVER).to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
        .encode_image(&picture)
        .ok()?;
    Some(jpeg)
}

/// The value most songs share, if at least half of them do.
fn shared<'a>(values: impl Iterator<Item = Option<&'a String>>) -> Option<String> {
    let (mut counts, mut total) = (BTreeMap::<&str, usize>::new(), 0);
    for value in values {
        total += 1;
        if let Some(value) = value {
            *counts.entry(value).or_default() += 1;
        }
    }
    let (value, count) = counts.into_iter().max_by_key(|(_, n)| *n)?;
    (count * 2 >= total).then(|| value.to_owned())
}

struct Read<'a> {
    directory: &'a Path,
    songs: Vec<(&'a Song, Tags)>,
    unreadable: usize,
    cover: Option<Vec<u8>>,
}

fn read<'a>(
    directory: &'a Path,
    songs: &[&'a Song],
    pictures: &HashMap<PathBuf, Vec<PathBuf>>,
    wants_cover: bool,
    tags: &(impl Fn(&Path) -> Option<Tags> + Sync),
) -> Read<'a> {
    let mut readable = Vec::new();
    let mut unreadable = 0;
    for song in songs {
        match tags(&song.path) {
            Some(mut tags) => {
                if let Some(sheet) = &song.sheet {
                    tags.album = sheet.title.clone().or(tags.album);
                    tags.artist = sheet.artist.clone().or(tags.artist);
                }
                readable.push((*song, tags));
            }
            None => unreadable += 1,
        }
    }
    let cover = wants_cover.then(|| {
        cover_files(directory, pictures)
            .into_iter()
            .filter(|p| fs::metadata(p).is_ok_and(|m| m.len() <= MAX_COVER_FILE))
            .find_map(|p| thumbnail(&fs::read(p).ok()?))
            .or_else(|| {
                readable.iter().take(2).find_map(|(song, _)| {
                    let extension = song.path.extension()?.to_str()?.to_ascii_lowercase();
                    let file = fs::File::open(&song.path).ok()?;
                    thumbnail(&crate::music_metadata::artwork(file, &extension)?)
                })
            })
    });
    Read {
        directory,
        songs: readable,
        unreadable,
        cover: cover.flatten(),
    }
}

impl Core {
    pub fn music_folders(&self) -> Result<Vec<String>> {
        self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT path FROM music_folders ORDER BY path")?;
            let folders = statement
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(folders)
        })
    }

    pub fn music_add_folder(&self, path: &Path) -> Result<MusicScan> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(err("Choose a folder on the Marquee computer"));
        }
        let path = marquee_platform::canonicalize(path)?;
        if path.parent().is_none() {
            return Err(err(
                "Choose the folder that holds your music, not the whole disk",
            ));
        }
        let text = path
            .to_str()
            .ok_or_else(|| err("This folder's name is not readable text"))?;
        if self.music_folders()?.iter().any(|known| {
            known != text && (path.starts_with(known) || Path::new(known).starts_with(&path))
        }) {
            return Err(err(
                "This folder is inside another music folder, or holds one",
            ));
        }
        self.with_db(|db| {
            db.conn.execute(
                "INSERT OR IGNORE INTO music_folders(path) VALUES(?1)",
                [text],
            )?;
            Ok(())
        })?;
        self.music_scan()
    }

    /// The music folder that each album is in.
    pub(crate) fn music_places(&self) -> Result<HashMap<String, PathBuf>> {
        self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT album_id,folder FROM music_folder_albums")?;
            let rows =
                statement.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?.into())))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Forgets the folder and its albums. The files are not touched.
    pub fn music_remove_folder(&self, path: &str) -> Result<()> {
        let covers = self.with_db(|db| {
            let forget = db.conn.unchecked_transaction()?;
            let covers = forget
                .prepare("SELECT cover FROM music_folder_albums WHERE folder=?1 AND cover IS NOT NULL")?
                .query_map([path], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let albums = "SELECT album_id FROM music_folder_albums WHERE folder=?1";
            // An album that also holds copied songs keeps those.
            forget.execute(&format!("DELETE FROM music_tracks WHERE album_id IN ({albums}) AND substr(media,1,5)='{IN_PLACE}'"), [path])?;
            let empty = format!("({albums}) AND album_id NOT IN (SELECT album_id FROM music_tracks)");
            forget.execute(&format!("DELETE FROM music_links WHERE album_id IN {empty}"), [path])?;
            forget.execute(&format!("DELETE FROM music_album_artwork WHERE album_id IN {empty}"), [path])?;
            forget.execute(&format!("DELETE FROM music_albums WHERE id IN ({albums}) AND id NOT IN (SELECT album_id FROM music_tracks)"), [path])?;
            forget.execute("DELETE FROM music_folder_albums WHERE folder=?1", [path])?;
            // Whole songs still play from an own album; one cut from a long file cannot.
            forget.execute("DELETE FROM music_tracks WHERE media IN (SELECT media FROM music_pieces
                WHERE path IN (SELECT path FROM music_folder_files WHERE folder=?1))", [path])?;
            forget.execute("DELETE FROM music_pieces WHERE path IN (SELECT path FROM music_folder_files WHERE folder=?1)", [path])?;
            forget.execute("DELETE FROM music_folder_files WHERE folder=?1", [path])?;
            forget.execute("DELETE FROM music_folders WHERE path=?1", [path])?;
            forget.commit()?;
            Ok(covers)
        })?;
        for cover in covers {
            let _ = fs::remove_file(self.paths.cache_dir.join("art").join(cover));
        }
        Ok(())
    }

    /// The owner moved this folder: everything known about its songs moves along, with
    /// own albums that use them, names, order and covers.
    pub fn music_move_folder(&self, from: &str, to: &Path) -> Result<MusicScan> {
        if !to.is_absolute() || !to.is_dir() {
            return Err(err("Choose a folder on the Marquee computer"));
        }
        let to = marquee_platform::canonicalize(to)?;
        let new = to
            .to_str()
            .ok_or_else(|| err("This folder's name is not readable text"))?;
        let folders = self.music_folders()?;
        if !folders.iter().any(|known| known == from) {
            return Err(err("This music folder is no longer in the list"));
        }
        if folders
            .iter()
            .any(|known| to.starts_with(known) || Path::new(known).starts_with(&to))
        {
            return Err(err(
                "This folder is inside another music folder, or holds one",
            ));
        }
        self.with_db(|db| {
            let files = db
                .conn
                .prepare("SELECT path FROM music_folder_files WHERE folder=?1")?
                .query_map([from], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?;
            let there = |path: &String| {
                Path::new(path)
                    .strip_prefix(from)
                    .is_ok_and(|rest| to.join(rest).is_file())
            };
            if !files.is_empty() && !files.iter().any(there) {
                return Err(err(
                    "None of this folder's songs are there. Choose the folder that was moved",
                ));
            }
            let moved = db.conn.unchecked_transaction()?;
            let mine = "(SELECT path FROM music_folder_files WHERE folder=?1)";
            for sql in [
                // A song's name is its path, or its path with `#3` for a part of it.
                format!("UPDATE music_tracks SET media='{IN_PLACE}'||?2||substr(media,length(?1)+{0}) WHERE media IN
                    (SELECT '{IN_PLACE}'||path FROM music_folder_files WHERE folder=?1
                     UNION SELECT media FROM music_pieces WHERE path IN {mine})", IN_PLACE.len() + 1),
                format!("UPDATE music_pieces SET media='{IN_PLACE}'||?2||substr(media,length(?1)+{0}),
                    path=?2||substr(path,length(?1)+1) WHERE path IN {mine}", IN_PLACE.len() + 1),
                "UPDATE music_folder_albums SET directory=?2||substr(directory,length(?1)+1),folder=?2 WHERE folder=?1".into(),
                "UPDATE music_folder_files SET path=?2||substr(path,length(?1)+1),folder=?2 WHERE folder=?1".into(),
                "UPDATE music_folders SET path=?2 WHERE path=?1".into(),
            ] {
                moved.execute(&sql, [from, new])?;
            }
            moved.commit()?;
            Ok(())
        })?;
        self.music_scan()
    }

    /// Reads what is new or changed. Files that are gone keep their place: a disk
    /// that is not connected looks the same as deleted songs.
    pub fn music_scan(&self) -> Result<MusicScan> {
        let ffprobe = std::sync::OnceLock::new();
        self.music_scan_with(&|path| {
            let own = crate::music_metadata::tags(path);
            if own.as_ref().is_some_and(|tags| tags.duration.is_some()) {
                return own;
            }
            // M4A, MP3 without its length in the header, and damaged headers.
            let ffprobe =
                ffprobe.get_or_init(|| crate::films::tool(&self.paths.data_dir, "ffprobe").ok());
            ffprobe
                .as_deref()
                .and_then(|ffprobe| crate::music_metadata::probe_tags(ffprobe, path))
                .or(own)
        })
    }

    pub(crate) fn music_scan_with(
        &self,
        tags: &(impl Fn(&Path) -> Option<Tags> + Sync),
    ) -> Result<MusicScan> {
        let folders = self.music_folders()?;
        self.tidy_albums()?;
        let (known, covered, cut) = self.with_db(|db| {
            let known = db
                .conn
                .prepare("SELECT path,size,modified FROM music_folder_files")?
                .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
                .collect::<rusqlite::Result<HashMap<String, (i64, i64)>>>()?;
            let covered = db
                .conn
                .prepare("SELECT directory FROM music_folder_albums WHERE cover IS NOT NULL")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<HashSet<String>>>()?;
            let cut = db
                .conn
                .prepare("SELECT DISTINCT path FROM music_pieces")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<HashSet<String>>>()?;
            Ok((known, covered, cut))
        })?;
        let mut scan = MusicScan::default();
        for folder in &folders {
            if !Path::new(folder).is_dir() {
                continue;
            }
            let mut found = Walk::default();
            walk(Path::new(folder), Path::new(folder), 0, &mut found);
            scan.unreadable += found.unreadable;
            let changed = |s: &Song| known.get(&s.text) != Some(&(s.size, s.modified));
            found.read_sheets(|song| changed(song) || !cut.contains(&song.text));
            let fresh: Vec<(&PathBuf, Vec<&Song>)> = found
                .albums
                .iter()
                .filter_map(|(directory, songs)| {
                    let new: Vec<&Song> = songs
                        .iter()
                        .filter(|s| changed(s) || s.sheet.is_some())
                        .collect();
                    (!new.is_empty()).then_some((directory, new))
                })
                .collect();
            let next = AtomicUsize::new(0);
            let (send, receive) = std::sync::mpsc::channel();
            std::thread::scope(|scope| {
                for _ in 0..READERS.min(fresh.len()) {
                    let (send, next, fresh, found, covered) =
                        (send.clone(), &next, &fresh, &found, &covered);
                    scope.spawn(move || {
                        while let Some((directory, songs)) =
                            fresh.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            let wants = directory.to_str().is_some_and(|d| !covered.contains(d));
                            let album = read(directory, songs, &found.pictures, wants, tags);
                            // The receiver is gone when saving failed; stop reading.
                            if send.send(album).is_err() {
                                return;
                            }
                        }
                    });
                }
                drop(send);
                // Albums appear while the rest is still being read.
                while let Ok(first) = receive.recv() {
                    let batch: Vec<_> = std::iter::once(first).chain(receive.try_iter()).collect();
                    self.save_albums(folder, batch, &known, &mut scan)?;
                }
                Ok::<_, AppError>(())
            })?;
        }
        Ok(scan)
    }

    fn save_albums(
        &self,
        folder: &str,
        batch: Vec<Read>,
        known: &HashMap<String, (i64, i64)>,
        scan: &mut MusicScan,
    ) -> Result<()> {
        let art = self.paths.cache_dir.join("art");
        fs::create_dir_all(&art)?;
        self.with_db(|db| {
            let save = db.conn.unchecked_transaction()?;
            // The folder may have been forgotten while its songs were read.
            let wanted: bool = save.query_row(
                "SELECT EXISTS(SELECT 1 FROM music_folders WHERE path=?1)",
                [folder],
                |r| r.get(0),
            )?;
            if !wanted {
                return Ok(());
            }
            for album in batch {
                scan.unreadable += album.unreadable;
                let Some(directory) = album.directory.to_str() else {
                    scan.unreadable += album.songs.len();
                    continue;
                };
                if album.songs.is_empty() {
                    continue;
                }
                let existing: Option<String> = save
                    .query_row(
                        "SELECT album_id FROM music_folder_albums WHERE directory=?1",
                        [directory],
                        |r| r.get(0),
                    )
                    .optional()?;
                let id = match existing {
                    Some(id) => id,
                    None => {
                        let id = Uuid::new_v4().to_string();
                        let (title, artist) = self::name(&save, &album)?;
                        save.execute("INSERT INTO music_albums(id,title,artist,source_url) VALUES(?1,?2,?3,'')", params![id, title, artist])?;
                        save.execute("INSERT INTO music_folder_albums(directory,folder,album_id) VALUES(?1,?2,?3)", params![directory, folder, id])?;
                        scan.albums += 1;
                        id
                    }
                };
                if let Some(jpeg) = &album.cover {
                    let name = format!("music-{id}.jpg");
                    if fs::write(art.join(&name), jpeg).is_ok() {
                        save.execute("UPDATE music_folder_albums SET cover=?2 WHERE album_id=?1", params![id, name])?;
                    }
                }
                for (song, tags) in &album.songs {
                    save.prepare_cached("INSERT INTO music_folder_files(path,folder,size,modified,duration) VALUES(?1,?2,?3,?4,?5)
                        ON CONFLICT(path) DO UPDATE SET size=?3,modified=?4,duration=?5")?
                        .execute(params![song.text, folder, song.size, song.modified, tags.duration])?;
                    let media = format!("{IN_PLACE}{}", song.text);
                    let disc = i64::from(if song.disc > 0 { song.disc } else { tags.disc }) * 1000;
                    let sheet = song.sheet.as_ref().filter(|sheet| {
                        let last = sheet.songs.last().map_or(0.0, |s| s.start);
                        tags.duration.is_none_or(|length| last < length)
                    });
                    if let Some(sheet) = sheet {
                        // The whole file was one long song before; if its owner took it
                        // out, its songs stay out too.
                        let listed = save.execute("DELETE FROM music_tracks WHERE media=?1", [&media])? > 0
                            || !known.contains_key(&song.text);
                        save.execute("UPDATE music_albums SET artist=?2 WHERE id=?1 AND artist=''", params![id, tags.artist.as_deref().unwrap_or_default()])?;
                        save.execute("DELETE FROM music_pieces WHERE path=?1", [&song.text])?;
                        for (i, piece) in sheet.songs.iter().enumerate() {
                            let end = sheet.songs.get(i + 1).map(|next| next.start).or(tags.duration);
                            let media = format!("{media}#{}", piece.number);
                            let title = piece.title.clone().unwrap_or_else(|| format!("Track {}", piece.number));
                            save.prepare_cached("INSERT OR REPLACE INTO music_pieces(media,path,start,length) VALUES(?1,?2,?3,?4)")?
                                .execute(params![media, song.text, piece.start, end.map(|end| end - piece.start)])?;
                            if listed {
                                scan.added += save.prepare_cached("INSERT OR IGNORE INTO music_tracks(id,album_id,title,media,position) VALUES(?1,?2,?3,?4,?5)")?
                                    .execute(params![Uuid::new_v4().to_string(), id, title, media, disc + i64::from(piece.number)])?;
                            }
                        }
                        continue;
                    }
                    if known.contains_key(&song.text) {
                        // A song the owner took out of the album stays out.
                        save.prepare_cached("UPDATE music_tracks SET title=?2 WHERE media=?1 AND named=0")?
                            .execute(params![media, title(song, tags)])?;
                        scan.updated += 1;
                        continue;
                    }
                    let place = disc + i64::from(tags.track);
                    save.prepare_cached("INSERT OR IGNORE INTO music_tracks(id,album_id,title,media,position) VALUES(?1,?2,?3,?4,?5)")?
                        .execute(params![Uuid::new_v4().to_string(), id, title(song, tags), media, place])?;
                    scan.added += 1;
                }
            }
            save.commit()?;
            Ok(())
        })
    }

    /// Albums that were listed before names were tidied, once.
    fn tidy_albums(&self) -> Result<()> {
        self.with_db(|db| {
            if db.get_setting(TIDIED)?.is_some() {
                return Ok(());
            }
            let save = db.conn.unchecked_transaction()?;
            let albums = save
                .prepare("SELECT a.id,a.title,a.artist,
                      (SELECT COUNT(DISTINCT position/1000) FROM music_tracks WHERE album_id=a.id)
                    FROM music_albums a JOIN music_folder_albums f ON f.album_id=a.id ORDER BY a.title")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<rusqlite::Result<Vec<(String, String, String, i64)>>>()?;
            let mut spellings: HashMap<String, BTreeMap<&str, usize>> = HashMap::new();
            for (_, _, artist, _) in &albums {
                *spellings.entry(artist.to_lowercase()).or_default().entry(artist).or_default() += 1;
            }
            for (id, title, artist, discs) in &albums {
                let usual = spellings[&artist.to_lowercase()].iter().max_by_key(|(_, n)| **n);
                let usual = usual.map_or(artist.as_str(), |(name, _)| *name);
                let (mut short, year) = tidy(title, *discs > 1);
                if short != *title && taken(&save, &short, usual)? {
                    short = match year {
                        Some(year) => format!("{short} ({year})"),
                        None => title.clone(),
                    };
                }
                if short != *title || usual != artist {
                    save.execute("UPDATE music_albums SET title=?2,artist=?3 WHERE id=?1", params![id, short, usual])?;
                }
            }
            save.execute("INSERT OR REPLACE INTO settings(key,value) VALUES(?1,'1')", [TIDIED])?;
            save.commit()?;
            Ok(())
        })
    }

    /// One song of a long file as a file of its own, so that every player can play it.
    /// It is cut when it is first played.
    pub(crate) fn music_piece(
        &self,
        track: &str,
        path: &Path,
        start: f64,
        length: Option<f64>,
    ) -> Result<PathBuf> {
        let folder = self.paths.cache_dir.join("music-songs");
        let name = crate::film_previews::mark(path, track)?;
        let file = folder.join(format!("{name}.flac"));
        let _one = CUTTING.lock().unwrap_or_else(|e| e.into_inner());
        if file.is_file() {
            return Ok(file);
        }
        fs::create_dir_all(&folder)?;
        let part = folder.join(format!("{name}.part"));
        let ffmpeg = crate::films::tool(&self.paths.data_dir, "ffmpeg")?;
        let mut cut = marquee_platform::Limited::new(&ffmpeg, 120);
        let command = cut.command();
        command
            .args(["-v", "error", "-nostdin", "-y"])
            .args(["-protocol_whitelist", "file"])
            .args(["-ss", &format!("{start:.3}")])
            .args(crate::films::input(path));
        if let Some(length) = length {
            command.args(["-t", &format!("{length:.3}")]);
        }
        command
            .args(["-map", "0:a:0", "-map_metadata", "-1"])
            .args(["-compression_level", "2", "-f", "flac"])
            .arg(&part);
        let made = cut.output()?;
        if !made.status.success() {
            let _ = fs::remove_file(&part);
            return Err(err("This song could not be cut out of its album's file"));
        }
        fs::rename(&part, &file)?;
        // A song that is playing cannot be deleted on Windows; the next time will do.
        let _ = crate::film_previews::prune(&folder, MAX_PIECES);
        Ok(file)
    }
}

/// Whether an album in a folder has this name already.
fn taken(db: &Connection, title: &str, artist: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM music_albums a JOIN music_folder_albums f ON f.album_id=a.id
          WHERE a.title=?1 COLLATE NOCASE AND a.artist=?2 COLLATE NOCASE)",
        [title, artist],
        |r| r.get(0),
    )?)
}

fn clean(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).take(300).collect();
    text.trim().to_owned()
}

fn title(song: &Song, tags: &Tags) -> String {
    tags.title
        .clone()
        .unwrap_or_else(|| clean(&song.path.file_stem().unwrap_or_default().to_string_lossy()))
}

/// An album's title and artist: what its songs agree on, else the folder's name.
fn name(db: &Connection, album: &Read) -> Result<(String, String)> {
    let songs = || album.songs.iter().map(|(_, tags)| tags);
    let artist = shared(songs().map(|t| t.album_artist.as_ref()))
        .or_else(|| shared(songs().map(|t| t.artist.as_ref())))
        .unwrap_or_else(|| {
            if songs().any(|t| t.artist.is_some()) {
                "Various Artists".into()
            } else {
                String::new()
            }
        });
    // A band is spelled as it was the first time.
    let artist = db
        .prepare_cached("SELECT DISTINCT artist FROM music_albums")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?
        .into_iter()
        .find(|known| known.to_lowercase() == artist.to_lowercase())
        .unwrap_or(artist);
    let discs = album
        .songs
        .iter()
        .map(|(song, tags)| if song.disc > 0 { song.disc } else { tags.disc })
        .collect::<HashSet<_>>()
        .len()
        > 1;
    let folder = clean(
        &album
            .directory
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
    );
    let from_tags = shared(songs().map(|t| t.album.as_ref()));
    let (title, year) = tidy(from_tags.as_ref().unwrap_or(&folder), discs);
    if !taken(db, &title, &artist)? {
        return Ok((title, artist));
    }
    // Two editions of an album have the same name in their songs, not in their folders.
    let (other, folder_year) = tidy(&folder, discs);
    Ok(match folder_year.or(year) {
        _ if other != title && !taken(db, &other, &artist)? => (other, artist),
        Some(year) => (format!("{title} ({year})"), artist),
        None => (folder, artist),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn put(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    /// `Artist - Album - 3 - Title.mp3` stands in for the tags inside a file.
    fn tags(path: &Path) -> Option<Tags> {
        let stem = path.file_stem()?.to_str()?;
        if stem == "damaged" {
            return None;
        }
        let parts: Vec<&str> = stem.split(" - ").collect();
        let [artist, album, track, title] = parts[..] else {
            return Some(Tags::default());
        };
        Some(Tags {
            title: Some(title.into()),
            artist: Some(artist.into()),
            album: Some(album.into()),
            track: track.parse().unwrap(),
            duration: Some(60.0),
            ..Tags::default()
        })
    }

    #[test]
    fn parts_of_an_album_are_recognised() {
        assert_eq!(disc("CD1"), Some(1));
        assert_eq!(disc("CD2 [Bonus Disc]"), Some(2));
        assert_eq!(disc("Disc 3"), Some(3));
        for album in ["CD", "Disco 1999", "CD1999", "Discovery", "2001 - Toxicity"] {
            assert_eq!(disc(album), None, "{album}");
        }
    }

    #[test]
    fn a_folder_of_music_is_listed_where_it_is() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("library")), true).unwrap();
        let music = temp.path().join("music");
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(600, 600)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        put(&music, "One/Band - First - 2 - Later.mp3", b"b");
        let song = put(&music, "One/Band - First - 1 - Opening.mp3", b"a");
        put(&music, "One/Covers/front.png", png.get_ref());
        put(&music, "One (Vinyl)/Band - First - 1 - Opening.flac", b"c");
        put(&music, "Two/CD2/Band - Second - 1 - Fourth.m4a", b"d");
        put(&music, "Two/CD1/Band - Second - 9 - Third.m4a", b"e");
        put(&music, "Two/damaged.mp3", b"f");
        put(&music, "Two/notes.txt", b"g");
        let folder = marquee_platform::canonicalize(&music).unwrap();
        let folder = folder.to_str().unwrap();
        core.with_db(|db| {
            db.conn
                .execute("INSERT INTO music_folders VALUES(?1)", [folder])?;
            Ok(())
        })
        .unwrap();
        let scan = core.music_scan_with(&tags).unwrap();
        assert_eq!(
            scan,
            MusicScan {
                albums: 3,
                added: 5,
                updated: 0,
                unreadable: 1
            }
        );
        let albums = core.music_albums(None).unwrap();
        let titles: Vec<_> = albums.iter().map(|a| a.title.as_str()).collect();
        assert!(titles.contains(&"First") && titles.contains(&"Second"));
        // The second edition is told apart by its folder.
        assert!(titles.iter().any(|t| t.starts_with("One")), "{titles:?}");
        let second = albums.iter().find(|a| a.title == "Second").unwrap();
        let order: Vec<_> = second.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(order, ["Third", "Fourth"]);
        assert_eq!(second.tracks[0].duration_seconds, Some(60.0));
        assert!(second.tracks[0].available);
        let one = albums.iter().find(|a| a.cover.is_some()).unwrap();
        assert!(core
            .paths
            .cache_dir
            .join("art")
            .join(one.cover.as_ref().unwrap())
            .is_file());
        // Nothing was copied, and the song plays from its own folder.
        assert!(!core.paths.data_dir.join("music").exists());
        let first = albums
            .iter()
            .find(|a| a.artist == "Band" && a.tracks.len() == 2 && a.title != "Second")
            .unwrap();
        assert_eq!(first.tracks[0].title, "Opening");
        assert_eq!(
            core.music_open(&first.tracks[0].id).unwrap().1,
            "audio/mpeg"
        );

        // Read once: the next scan reads the damaged file only.
        let again = core.music_scan_with(&|p| {
            assert!(p.ends_with("damaged.mp3"));
            None
        });
        assert_eq!(
            again.unwrap(),
            MusicScan {
                unreadable: 1,
                ..Default::default()
            }
        );
        // A changed song is read again, and one taken out stays out.
        fs::write(&song, b"longer").unwrap();
        core.music_remove_track(&first.id, &first.tracks[0].id)
            .unwrap();
        assert_eq!(core.music_scan_with(&tags).unwrap().updated, 1);
        let left = core.music_albums(None).unwrap();
        assert_eq!(
            left.iter().find(|a| a.id == first.id).unwrap().tracks.len(),
            1
        );

        // A disk that is not connected: everything stays listed, nothing plays.
        let away = temp.path().join("away");
        fs::rename(&music, &away).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        core.music_scan_with(&tags).unwrap();
        let offline = core.music_albums(None).unwrap();
        assert_eq!(offline.len(), 3);
        assert!(offline.iter().flat_map(|a| &a.tracks).all(|t| !t.available));
        core.music_remove_folder(folder).unwrap();
        assert!(core.music_albums(None).unwrap().is_empty());
        assert!(away.join("One").is_dir());
    }

    #[test]
    fn own_albums_take_songs_from_folders_and_follow_them() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("library")), true).unwrap();
        let music = temp.path().join("music");
        put(&music, "One/Me - One - 1 - Rain.mp3", b"a");
        let snow = put(&music, "One/Me - One - 2 - Snow.mp3", b"b");
        put(&music, "Two/Me - Two - 1 - Wind.mp3", b"c");
        let old = marquee_platform::canonicalize(&music).unwrap();
        let old = old.to_str().unwrap();
        core.with_db(|db| {
            db.conn
                .execute("INSERT INTO music_folders VALUES(?1)", [old])?;
            Ok(())
        })
        .unwrap();
        core.music_scan_with(&tags).unwrap();
        let own = core
            .music_save_album(crate::music::AlbumDraft {
                game_key: String::new(),
                album_id: None,
                title: "Mine".into(),
                artist: String::new(),
                source_url: String::new(),
            })
            .unwrap();
        let album = |id: &str| {
            let albums = core.music_albums(None).unwrap();
            albums.into_iter().find(|a| a.id == id).unwrap()
        };
        let song = |name: &str| {
            let albums = core.music_albums(None).unwrap();
            let mut songs = albums
                .iter()
                .filter(|a| a.in_folder)
                .flat_map(|a| &a.tracks);
            songs.find(|t| t.title == name).unwrap().id.clone()
        };
        let names =
            |id: &str| -> Vec<String> { album(id).tracks.into_iter().map(|t| t.title).collect() };
        let chosen = [song("Wind"), song("Snow"), song("Rain")];
        assert_eq!(core.music_add_songs(&own, &chosen).unwrap(), 3);
        assert_eq!(core.music_add_songs(&own, &chosen).unwrap(), 0);
        assert_eq!(names(&own), ["Wind", "Snow", "Rain"]);
        assert!(!album(&own).in_folder);
        // Nothing was copied.
        assert!(!core.paths.data_dir.join("music").exists());

        let ids: Vec<String> = album(&own).tracks.into_iter().map(|t| t.id).collect();
        core.music_rename_track(&own, &ids[1], " First snow ")
            .unwrap();
        assert!(core.music_rename_track(&own, &ids[1], " ").is_err());
        let order = [ids[1].clone(), ids[0].clone(), ids[2].clone()];
        core.music_order(&own, &order).unwrap();
        assert!(core.music_order(&own, &order[..2]).is_err());
        assert_eq!(names(&own), ["First snow", "Wind", "Rain"]);
        // A scan of the changed file keeps the owner's name for it.
        fs::write(&snow, b"longer").unwrap();
        assert_eq!(core.music_scan_with(&tags).unwrap().updated, 1);
        assert_eq!(names(&own), ["First snow", "Wind", "Rain"]);

        // Albums that are folders are neither filled nor deleted by hand.
        let folder = core.music_albums(None).unwrap();
        let folder = folder.iter().find(|a| a.in_folder).unwrap();
        assert!(core.music_add_songs(&folder.id, &chosen).is_err());
        assert!(core.music_delete_album(&folder.id).is_err());

        // The folder is moved: a wrong place is refused, the right one keeps everything.
        let new = temp.path().join("better/songs");
        fs::create_dir_all(new.parent().unwrap()).unwrap();
        fs::rename(&music, &new).unwrap();
        assert!(album(&own).tracks.iter().all(|t| !t.available));
        let wrong = temp.path().join("empty");
        fs::create_dir(&wrong).unwrap();
        assert!(core.music_move_folder(old, &wrong).is_err());
        assert_eq!(core.music_move_folder(old, &new).unwrap().added, 0);
        assert_eq!(names(&own), ["First snow", "Wind", "Rain"]);
        assert_eq!(core.music_albums(None).unwrap().len(), 3);
        for track in album(&own).tracks {
            assert!(track.available);
            core.music_open(&track.id).unwrap();
        }

        core.music_delete_album(&own).unwrap();
        assert_eq!(core.music_albums(None).unwrap().len(), 2);
        assert!(new.join("Two/Me - Two - 1 - Wind.mp3").is_file());
    }

    #[test]
    fn one_file_albums_are_cut_into_songs() {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(temp.path().join("library")), true).unwrap();
        let music = temp.path().join("music");
        let song = music.join("Moon (1990)/Band - Moon.flac");
        fs::create_dir_all(song.parent().unwrap()).unwrap();
        let ffmpeg = crate::runners::which("ffmpeg");
        match &ffmpeg {
            Some(ffmpeg) => {
                let made = std::process::Command::new(ffmpeg)
                    .args(["-v", "error", "-f", "lavfi", "-i", "sine=d=9"])
                    .arg(&song)
                    .status();
                assert!(made.unwrap().success());
            }
            None => fs::write(&song, b"a").unwrap(),
        }
        let folder = marquee_platform::canonicalize(&music).unwrap();
        let folder = folder.to_str().unwrap();
        core.with_db(|db| {
            db.conn
                .execute("INSERT INTO music_folders VALUES(?1)", [folder])?;
            Ok(())
        })
        .unwrap();
        let whole = |_: &Path| {
            Some(Tags {
                duration: Some(9.0),
                ..Tags::default()
            })
        };
        // Listed as one song, as it was before Marquee read sheets.
        core.music_scan_with(&whole).unwrap();
        assert_eq!(core.music_albums(None).unwrap()[0].tracks.len(), 1);
        put(
            &music,
            "Moon (1990)/a.cue",
            b"PERFORMER \"Band\"\nTITLE \"Moon\"\nFILE \"Band - Moon.wav\" WAVE\nTRACK 01 AUDIO\nTITLE \"One\"\nINDEX 01 00:00:00\nTRACK 02 AUDIO\nTITLE \"Two\"\nINDEX 01 00:05:00",
        );
        assert_eq!(core.music_scan_with(&whole).unwrap().added, 2);
        let albums = core.music_albums(None).unwrap();
        assert_eq!((albums.len(), albums[0].artist.as_str()), (1, "Band"));
        let songs: Vec<_> = albums[0]
            .tracks
            .iter()
            .map(|t| (t.title.as_str(), t.duration_seconds, t.available))
            .collect();
        assert_eq!(songs, [("One", Some(5.0), true), ("Two", Some(4.0), true)]);
        assert_eq!(
            core.music_scan_with(&|_| panic!("read twice")).unwrap(),
            MusicScan::default()
        );
        if ffmpeg.is_some() {
            let path = core
                .music_piece(&albums[0].tracks[1].id, &song, 5.0, Some(4.0))
                .unwrap();
            let length = crate::music_metadata::duration(fs::File::open(path).unwrap(), "flac");
            assert!((length.unwrap() - 4.0).abs() < 0.05);
            let (_, mime) = core.music_open(&albums[0].tracks[1].id).unwrap();
            assert_eq!(mime, "audio/flac");
        }
        core.music_remove_folder(folder).unwrap();
        let left: i64 = core
            .with_db(|db| {
                Ok(db
                    .conn
                    .query_row("SELECT COUNT(*) FROM music_pieces", [], |r| r.get(0))?)
            })
            .unwrap();
        assert_eq!(left, 0);
    }
}
