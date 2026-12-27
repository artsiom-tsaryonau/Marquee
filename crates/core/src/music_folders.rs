//! Music that stays in the owner's own folders. One folder with songs is one album.
//!
//! Each file is read once, when it is new or has changed; listing the library reads
//! only the database, because a USB disk with thousands of songs is slow to ask.
use crate::error::{AppError, Result};
use crate::music_metadata::Tags;
use crate::Core;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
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

pub(crate) fn ensure_tables(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS music_folders(path TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS music_folder_albums(directory TEXT PRIMARY KEY,folder TEXT NOT NULL,
            album_id TEXT NOT NULL UNIQUE,cover TEXT);
         CREATE TABLE IF NOT EXISTS music_folder_files(path TEXT PRIMARY KEY,folder TEXT NOT NULL,
            size INTEGER NOT NULL,modified INTEGER NOT NULL,duration REAL);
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
}

/// Songs by album folder, and the pictures beside them.
#[derive(Default)]
struct Walk {
    albums: BTreeMap<PathBuf, Vec<Song>>,
    pictures: HashMap<PathBuf, Vec<PathBuf>>,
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
                        path,
                    });
            }
            _ => {}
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
            Some(tags) => readable.push((*song, tags)),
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
        let (known, covered) = self.with_db(|db| {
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
            Ok((known, covered))
        })?;
        let mut scan = MusicScan::default();
        for folder in &folders {
            if !Path::new(folder).is_dir() {
                continue;
            }
            let mut found = Walk::default();
            walk(Path::new(folder), Path::new(folder), 0, &mut found);
            scan.unreadable += found.unreadable;
            let fresh: Vec<(&PathBuf, Vec<&Song>)> = found
                .albums
                .iter()
                .filter_map(|(directory, songs)| {
                    let new: Vec<&Song> = songs
                        .iter()
                        .filter(|s| known.get(&s.text) != Some(&(s.size, s.modified)))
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
                    if known.contains_key(&song.text) {
                        // A song the owner took out of the album stays out.
                        save.prepare_cached("UPDATE music_tracks SET title=?2 WHERE media=?1")?
                            .execute(params![media, title(song, tags)])?;
                        scan.updated += 1;
                        continue;
                    }
                    let place = i64::from(if song.disc > 0 { song.disc } else { tags.disc }) * 1000
                        + i64::from(tags.track);
                    save.prepare_cached("INSERT OR IGNORE INTO music_tracks(id,album_id,title,media,position) VALUES(?1,?2,?3,?4,?5)")?
                        .execute(params![Uuid::new_v4().to_string(), id, title(song, tags), media, place])?;
                    scan.added += 1;
                }
            }
            save.commit()?;
            Ok(())
        })
    }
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
    let folder = clean(
        &album
            .directory
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
    );
    let Some(title) = shared(songs().map(|t| t.album.as_ref())) else {
        return Ok((folder, artist));
    };
    // Two editions of an album have the same name in their songs, not in their folders.
    let taken: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM music_albums a JOIN music_folder_albums f ON f.album_id=a.id
          WHERE a.title=?1 COLLATE NOCASE AND a.artist=?2 COLLATE NOCASE)",
        [&title, &artist],
        |r| r.get(0),
    )?;
    Ok((if taken { folder } else { title }, artist))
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
}
