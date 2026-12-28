//! Explicit soundtrack attachments. Owned audio never enters the game scanner.
use crate::error::{AppError, Result};
use crate::Core;
use base64::Engine;
use marquee_platform::OpenOptionsExt;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_BATCH: u64 = 1024 * 1024 * 1024;

pub fn ensure_tables(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS music_albums (id TEXT PRIMARY KEY, title TEXT NOT NULL, artist TEXT NOT NULL, source_url TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS music_links (game_key TEXT NOT NULL, album_id TEXT NOT NULL REFERENCES music_albums(id), PRIMARY KEY(game_key,album_id));
        CREATE TABLE IF NOT EXISTS music_tracks (id TEXT PRIMARY KEY, album_id TEXT NOT NULL REFERENCES music_albums(id), title TEXT NOT NULL, media TEXT NOT NULL, position INTEGER NOT NULL, UNIQUE(album_id,media));")?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS music_media_metadata (media TEXT PRIMARY KEY, size INTEGER NOT NULL, modified TEXT NOT NULL, duration_seconds REAL);")?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS music_album_artwork (album_id TEXT PRIMARY KEY REFERENCES music_albums(id), data_url TEXT NOT NULL, source TEXT NOT NULL);")?;
    if db
        .prepare("SELECT named FROM music_tracks LIMIT 0")
        .is_err()
    {
        // Titles the owner wrote; a later scan leaves them alone.
        db.execute_batch("ALTER TABLE music_tracks ADD COLUMN named INTEGER NOT NULL DEFAULT 0")?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    /// The file's name without its ending, for songs in the owner's own folders.
    pub file: Option<String>,
    pub available: bool,
    pub duration_seconds: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub source_url: String,
    /// A picture in the art folder, for albums in the owner's own folders.
    pub cover: Option<String>,
    pub cover_data_url: Option<String>,
    pub cover_source: Option<String>,
    /// The disk with its folder.
    pub drive: Option<String>,
    /// One of the owner's folders, not an album put together in Marquee.
    pub in_folder: bool,
    /// Where that folder is, from the library folder on: `Music/Band/Album`.
    pub place: Option<String>,
    pub game_keys: Vec<String>,
    pub tracks: Vec<Track>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlbumDraft {
    pub game_key: String,
    pub album_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub source_url: String,
}

fn text(value: &str, max: usize, required: bool) -> Result<()> {
    if value.len() > max
        || (required && value.trim().is_empty())
        || value.chars().any(char::is_control)
    {
        return Err(AppError::new(
            "MUSIC_INPUT",
            "Soundtrack details are empty, too long or contain control characters",
        ));
    }
    Ok(())
}

/// A folder in the library, named from the library folder on.
pub(crate) fn place(directory: &str, folder: &str) -> String {
    let (directory, folder) = (Path::new(directory), Path::new(folder));
    let from = folder.parent().unwrap_or(folder);
    let names = directory.strip_prefix(from).unwrap_or(directory).iter();
    let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
    names.join("/")
}

fn validate_url(value: &str) -> Result<()> {
    if value.is_empty() {
        return Ok(());
    }
    let parsed = ureq::get(value)
        .request_url()
        .map_err(|_| AppError::new("MUSIC_URL", "Enter an HTTPS source page URL"))?;
    if parsed.scheme() != "https"
        || !parsed.as_url().username().is_empty()
        || parsed.as_url().password().is_some()
    {
        return Err(AppError::new(
            "MUSIC_URL",
            "Use an HTTPS source page without embedded credentials",
        ));
    }
    Ok(())
}

fn search_url(title: &str) -> Result<String> {
    text(title, 300, true)?;
    let query = format!("{title} official soundtrack OST");
    Ok(ureq::get("https://www.youtube.com/results")
        .query("search_query", &query)
        .request_url()
        .map_err(|_| AppError::new("MUSIC_URL", "Cannot build soundtrack search"))?
        .as_url()
        .to_string())
}

pub(crate) fn open_browser(url: &str) -> Result<()> {
    validate_url(url)?;
    let (binary, args) = crate::runners::opener(false)
        .ok_or_else(|| AppError::new("MUSIC_BROWSER", "No browser opener found"))?;
    let mut child = std::process::Command::new(binary)
        .args(args)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn media_name(value: &str) -> Result<&'static str> {
    let (hash, ext) = value
        .split_once('.')
        .ok_or_else(|| AppError::new("MUSIC_MEDIA", "Invalid music identity"))?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::new("MUSIC_MEDIA", "Invalid music identity"));
    }
    match ext {
        "mp3" => Ok("audio/mpeg"),
        "flac" => Ok("audio/flac"),
        "ogg" => Ok("audio/ogg"),
        "wav" => Ok("audio/wav"),
        _ => Err(AppError::new("MUSIC_MEDIA", "Unsupported audio format")),
    }
}

fn storage(root: &Path) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in ["music", "media"] {
        path.push(part);
        if !path.exists() {
            fs::create_dir(&path)?;
        }
        if !fs::symlink_metadata(&path)?.is_dir() {
            return Err(AppError::new(
                "MUSIC_PATH",
                "The music folder was redirected",
            ));
        }
        marquee_platform::set_mode(&path, 0o700)?;
    }
    Ok(path)
}

fn open_regular(path: &Path) -> Result<File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(marquee_platform::O_NOFOLLOW | marquee_platform::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(AppError::new("MUSIC_FILE", "Choose a regular audio file"));
    }
    Ok(file)
}

fn normalize_cover(bytes: &[u8]) -> Result<String> {
    let invalid = || {
        AppError::new(
            "MUSIC_ART",
            "Choose a valid JPEG or PNG image up to 4 MiB and 4096 pixels per side",
        )
    };
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(invalid());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| invalid())?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Jpeg | image::ImageFormat::Png)
    ) {
        return Err(invalid());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| invalid())?
        .thumbnail(512, 512)
        .to_rgb8();
    let mut jpeg = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
        .encode_image(&image)
        .map_err(|_| invalid())?;
    if jpeg.len() > 256 * 1024 {
        return Err(invalid());
    }
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    ))
}

fn copy_audio(source: &Path, destination: &Path, total: &mut u64) -> Result<(String, String)> {
    if !source.is_absolute() {
        return Err(AppError::new(
            "MUSIC_FILE",
            "Choose an absolute local audio path",
        ));
    }
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    media_name(&format!("{}.{}", "0".repeat(64), ext))?;
    let mut input = open_regular(source)?;
    let size = input.metadata()?.len();
    if size == 0 || size > MAX_FILE || total.saturating_add(size) > MAX_BATCH {
        return Err(AppError::new(
            "MUSIC_SIZE",
            "Limit audio to 512 MiB per file and 1 GiB per import",
        ));
    }
    let mut head = [0; 12];
    let count = input.read(&mut head)?;
    let valid = match ext.as_str() {
        "mp3" => {
            head.starts_with(b"ID3") || (count >= 2 && head[0] == 0xff && head[1] & 0xe0 == 0xe0)
        }
        "flac" => head.starts_with(b"fLaC"),
        "ogg" => head.starts_with(b"OggS"),
        "wav" => head.starts_with(b"RIFF") && &head[8..12] == b"WAVE",
        _ => false,
    };
    if !valid {
        return Err(AppError::new(
            "MUSIC_FORMAT",
            "The file header does not match its audio extension",
        ));
    }
    input.seek(SeekFrom::Start(0))?;
    let mut temp = tempfile::NamedTempFile::new_in(destination)?;
    let mut hash = Sha256::new();
    let mut copied = 0;
    let mut buffer = [0; 65536];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        copied += count as u64;
        if copied > MAX_FILE || total.saturating_add(copied) > MAX_BATCH {
            return Err(AppError::new(
                "MUSIC_SIZE",
                "Audio grew beyond the import limit",
            ));
        }
        hash.update(&buffer[..count]);
        temp.write_all(&buffer[..count])?;
    }
    *total += copied;
    let name = format!("{:x}.{ext}", hash.finalize());
    let target = destination.join(&name);
    match temp.persist_noclobber(&target) {
        Ok(_) => (),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            let mut existing = open_regular(&target)?;
            if existing.metadata()?.len() != copied {
                return Err(AppError::new(
                    "MUSIC_INTEGRITY",
                    "Stored music has an unexpected size",
                ));
            }
            let mut hash = Sha256::new();
            loop {
                let n = existing.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
            }
            if format!("{:x}.{ext}", hash.finalize()) != name {
                return Err(AppError::new(
                    "MUSIC_INTEGRITY",
                    "Stored music does not match its identity",
                ));
            }
        }
        Err(e) => return Err(e.error.into()),
    }
    Ok((
        name,
        source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(300)
            .filter(|c| !c.is_control())
            .collect(),
    ))
}

/// Refuses albums that are a folder: their songs are what is in the folder.
fn own_album(db: &Connection, album: &str) -> Result<()> {
    let (exists, folder): (bool, bool) = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM music_albums WHERE id=?1),
                EXISTS(SELECT 1 FROM music_folder_albums WHERE album_id=?1)",
        [album],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if !exists {
        return Err(AppError::new("MUSIC_ALBUM", "Select an existing album"));
    }
    if folder {
        return Err(AppError::new(
            "MUSIC_ALBUM",
            "This album is one of your folders. Make a new album to choose its songs yourself",
        ));
    }
    Ok(())
}

impl Core {
    pub fn music_set_cover(&self, album: &str, path: Option<PathBuf>) -> Result<()> {
        let cover = if let Some(path) = path {
            if !path.is_absolute() {
                return Err(AppError::new(
                    "MUSIC_ART",
                    "Choose an absolute local image path",
                ));
            }
            let file = open_regular(&path)?;
            let mut bytes = vec![];
            file.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
            Some(normalize_cover(&bytes)?)
        } else {
            None
        };
        self.with_db(|db| {
            let exists: bool = db.conn.query_row("SELECT EXISTS(SELECT 1 FROM music_albums WHERE id=?1)", [album], |r| r.get(0))?;
            if !exists { return Err(AppError::new("MUSIC_ALBUM", "Select an existing album")); }
            if let Some(cover) = cover {
                db.conn.execute("INSERT INTO music_album_artwork(album_id,data_url,source) VALUES(?1,?2,'Chosen locally') ON CONFLICT(album_id) DO UPDATE SET data_url=excluded.data_url,source=excluded.source",params![album,cover])?;
            } else { db.conn.execute("DELETE FROM music_album_artwork WHERE album_id=?1", [album])?; }
            Ok(())
        })
    }
    pub fn music_find(&self, title: &str) -> Result<()> {
        open_browser(&search_url(title)?)
    }

    pub fn music_open_source(&self, album: &str) -> Result<()> {
        let url = self.with_db(|db| {
            Ok(db.conn.query_row(
                "SELECT source_url FROM music_albums WHERE id=?1",
                [album],
                |r| r.get::<_, String>(0),
            )?)
        })?;
        if url.is_empty() {
            return Err(AppError::new("MUSIC_URL", "This album has no source page"));
        }
        open_browser(&url)
    }
    fn music_media_info(&self, media: &str) -> (bool, Option<f64>) {
        let Ok((file, _)) = self.music_open_name(media) else {
            return (false, None);
        };
        let Ok(metadata) = file.metadata() else {
            return (false, None);
        };
        let size = metadata.len();
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|time| time.as_nanos().to_string())
            .unwrap_or_default();
        let cached = self.with_db(|db| Ok(db.conn.query_row("SELECT duration_seconds FROM music_media_metadata WHERE media=?1 AND size=?2 AND modified=?3",params![media,size,modified],|row|row.get::<_,Option<f64>>(0)).optional()?));
        if let Ok(Some(duration)) = cached {
            return (true, duration);
        }
        let extension = media.rsplit('.').next().unwrap_or("");
        let duration = crate::music_metadata::duration(file, extension);
        let _ = self.with_db(|db| { db.conn.execute("INSERT INTO music_media_metadata(media,size,modified,duration_seconds) VALUES(?1,?2,?3,?4) ON CONFLICT(media) DO UPDATE SET size=excluded.size,modified=excluded.modified,duration_seconds=excluded.duration_seconds",params![media,size,modified,duration])?; Ok(()) });
        (true, duration)
    }

    pub fn music_albums(&self, game_key: Option<&str>) -> Result<Vec<Album>> {
        /// What the database knows of a song: file, and its length if in place.
        type Row = (String, String, String, Option<f64>, Option<String>);
        let art = self.paths.cache_dir.join("art");
        let (mut albums, mut tracks) = self.with_db(|db| {
            let wanted = "(?1 IS NULL OR id IN (SELECT album_id FROM music_links WHERE game_key=?1))";
            let mut albums = db
                .conn
                .prepare(&format!("SELECT id,title,artist,source_url,data_url,source,cover,directory,folder FROM music_albums
                    LEFT JOIN music_album_artwork art ON art.album_id=id
                    LEFT JOIN music_folder_albums place ON place.album_id=id
                    WHERE {wanted} ORDER BY title COLLATE NOCASE,id"))?
                .query_map([game_key], |r| {
                    let (chosen, cover): (Option<String>, Option<String>) = (r.get(4)?, r.get(6)?);
                    let folder: (Option<String>, Option<String>) = (r.get(7)?, r.get(8)?);
                    Ok(Album {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        artist: r.get(2)?,
                        source_url: r.get(3)?,
                        cover: cover
                            .filter(|_| chosen.is_none())
                            .map(|name| art.join(name).to_string_lossy().into_owned()),
                        cover_data_url: chosen,
                        cover_source: r.get(5)?,
                        drive: None,
                        in_folder: false,
                        place: folder
                            .0
                            .zip(folder.1)
                            .map(|(directory, folder)| place(&directory, &folder)),
                        game_keys: vec![],
                        tracks: vec![],
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            // Whole tables at once: one question per album is slow for a large library.
            let mut links: HashMap<String, Vec<String>> = HashMap::new();
            let mut statement = db
                .conn
                .prepare("SELECT album_id,game_key FROM music_links ORDER BY game_key")?;
            for row in statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
                let (album, key): (String, String) = row?;
                links.entry(album).or_default().push(key);
            }
            for album in &mut albums {
                album.game_keys = links.remove(&album.id).unwrap_or_default();
            }
            let mut tracks: HashMap<String, Vec<Row>> = HashMap::new();
            let mut statement = db.conn.prepare(&format!("SELECT album_id,t.id,title,t.media,IFNULL(length,duration),folder FROM music_tracks t
                LEFT JOIN music_pieces piece ON piece.media=t.media
                LEFT JOIN music_folder_files file ON file.path=IFNULL(piece.path,CASE WHEN substr(t.media,1,5)='file:' THEN substr(t.media,6) END)
                WHERE album_id IN (SELECT id FROM music_albums WHERE {wanted}) ORDER BY position,t.media,t.id"))?;
            for row in statement.query_map([game_key], |r| {
                Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            })? {
                let (album, track): (String, Row) = row?;
                tracks.entry(album).or_default().push(track);
            }
            Ok((albums, tracks))
        })?;
        let (places, mut drives) = (self.music_places()?, self.drives()?);
        // One look at each folder says whether its disk is connected.
        let mut connected: HashMap<String, bool> = HashMap::new();
        for album in &mut albums {
            let place = places.get(&album.id);
            album.in_folder = place.is_some();
            album.drive = place
                .and_then(|folder| drives.of(folder))
                .map(|(drive, _)| drive.to_string());
            for (id, title, media, duration, folder) in tracks.remove(&album.id).unwrap_or_default()
            {
                let (available, duration_seconds) = match folder {
                    Some(folder) => {
                        let there = connected
                            .entry(folder)
                            .or_insert_with_key(|folder| Path::new(folder).is_dir());
                        (*there, duration)
                    }
                    None => self.music_media_info(&media),
                };
                let file = media
                    .strip_prefix(crate::music_folders::IN_PLACE)
                    .and_then(|path| Path::new(path).file_stem())
                    .map(|stem| stem.to_string_lossy().into_owned());
                album.tracks.push(Track {
                    id,
                    title,
                    file,
                    available,
                    duration_seconds,
                });
            }
        }
        Ok(albums)
    }

    pub fn music_save_album(&self, draft: AlbumDraft) -> Result<String> {
        text(&draft.game_key, 512, false)?;
        text(&draft.title, 300, true)?;
        text(&draft.artist, 300, false)?;
        text(&draft.source_url, 2048, false)?;
        validate_url(&draft.source_url)?;
        let id = draft.album_id.unwrap_or_else(|| Uuid::new_v4().to_string());
        Uuid::parse_str(&id).map_err(|_| AppError::new("MUSIC_INPUT", "Invalid album identity"))?;
        self.with_db(|db| {
            let tx = db.conn.unchecked_transaction()?;
            tx.execute("INSERT INTO music_albums(id,title,artist,source_url) VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET title=excluded.title,artist=excluded.artist,source_url=excluded.source_url",params![id,draft.title.trim(),draft.artist.trim(),draft.source_url])?;
            if !draft.game_key.is_empty() {
                tx.execute("INSERT OR IGNORE INTO music_links(game_key,album_id) VALUES(?1,?2)",params![draft.game_key,id])?;
            }
            tx.commit()?; Ok(id)
        })
    }

    pub fn music_link(&self, game_key: &str, album: &str, linked: bool) -> Result<()> {
        text(game_key, 512, true)?;
        self.with_db(|db| {
            if linked {
                db.conn.execute(
                    "INSERT OR IGNORE INTO music_links(game_key,album_id) VALUES(?1,?2)",
                    params![game_key, album],
                )?;
            } else {
                db.conn.execute(
                    "DELETE FROM music_links WHERE game_key=?1 AND album_id=?2",
                    params![game_key, album],
                )?;
            }
            Ok(())
        })
    }

    pub fn music_import(&self, album: &str, paths: Vec<PathBuf>) -> Result<usize> {
        if paths.is_empty() || paths.len() > 200 {
            return Err(AppError::new(
                "MUSIC_INPUT",
                "Choose between 1 and 200 audio files",
            ));
        }
        self.with_db(|db| {
            let exists: bool = db.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM music_albums WHERE id=?1)",
                [album],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(AppError::new(
                    "MUSIC_ALBUM",
                    "Select an existing soundtrack",
                ));
            }
            Ok(())
        })?;
        let destination = storage(&self.paths.data_dir)?;
        let mut total = 0;
        let mut copied = vec![];
        for source in paths {
            copied.push(copy_audio(&source, &destination, &mut total)?);
        }
        for (media, title) in &mut copied {
            if let Ok((file, _)) = self.music_open_name(media) {
                if let Some(embedded) =
                    crate::music_metadata::title(file, media.rsplit('.').next().unwrap_or_default())
                {
                    *title = embedded;
                }
            }
        }
        let has_cover = self.with_db(|db| {
            Ok(db.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM music_album_artwork WHERE album_id=?1)",
                [album],
                |r| r.get::<_, bool>(0),
            )?)
        })?;
        let embedded = if has_cover {
            None
        } else {
            copied.iter().take(8).find_map(|(name, _)| {
                let (file, _) = self.music_open_name(name).ok()?;
                let bytes = crate::music_metadata::artwork(file, name.rsplit('.').next()?)?;
                normalize_cover(&bytes).ok()
            })
        };
        self.with_db(|db| {
            let tx=db.conn.unchecked_transaction()?;
            let start: i64=tx.query_row("SELECT COALESCE(MAX(position)+1,0) FROM music_tracks WHERE album_id=?1",[album],|r|r.get(0))?;
            let mut added=0;
            for (i,(media,title)) in copied.iter().enumerate() { added+=tx.execute("INSERT OR IGNORE INTO music_tracks(id,album_id,title,media,position) VALUES(?1,?2,?3,?4,?5)",params![Uuid::new_v4().to_string(),album,title,media,start+i as i64])?; }
            if let Some(cover) = embedded { tx.execute("INSERT OR IGNORE INTO music_album_artwork(album_id,data_url,source) VALUES(?1,?2,'Embedded audio artwork')", params![album,cover])?; }
            tx.commit()?; Ok(added)
        })
    }

    /// Puts songs from other albums into this one. The files are neither copied nor moved.
    pub fn music_add_songs(&self, album: &str, songs: &[String]) -> Result<usize> {
        if songs.is_empty() || songs.len() > 5000 {
            return Err(AppError::new(
                "MUSIC_INPUT",
                "Choose between 1 and 5000 songs",
            ));
        }
        self.with_db(|db| {
            let tx = db.conn.unchecked_transaction()?;
            own_album(&tx, album)?;
            let start: i64 = tx.query_row(
                "SELECT COALESCE(MAX(position)+1,0) FROM music_tracks WHERE album_id=?1",
                [album],
                |r| r.get(0),
            )?;
            let mut added = 0;
            for (i, song) in songs.iter().enumerate() {
                added += tx
                    .prepare_cached(
                        "INSERT OR IGNORE INTO music_tracks(id,album_id,title,media,position,named)
                         SELECT ?1,?2,title,media,?3,named FROM music_tracks WHERE id=?4",
                    )?
                    .execute(params![
                        Uuid::new_v4().to_string(),
                        album,
                        start + i as i64,
                        song
                    ])?;
            }
            tx.commit()?;
            Ok(added)
        })
    }

    pub fn music_rename_track(&self, album: &str, track: &str, title: &str) -> Result<()> {
        text(title, 300, true)?;
        self.with_db(|db| {
            let changed = db.conn.execute(
                "UPDATE music_tracks SET title=?3,named=1 WHERE album_id=?1 AND id=?2",
                params![album, track, title.trim()],
            )?;
            if changed == 0 {
                return Err(AppError::new(
                    "MUSIC_MISSING",
                    "This song is no longer in the album",
                ));
            }
            Ok(())
        })
    }

    /// Puts the songs of an own album in this order.
    pub fn music_order(&self, album: &str, tracks: &[String]) -> Result<()> {
        self.with_db(|db| {
            let tx = db.conn.unchecked_transaction()?;
            own_album(&tx, album)?;
            let mut known = tx
                .prepare("SELECT id FROM music_tracks WHERE album_id=?1")?
                .query_map([album], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?;
            let mut wanted = tracks.to_vec();
            known.sort();
            wanted.sort();
            if known != wanted {
                return Err(AppError::new(
                    "MUSIC_CHANGED",
                    "The album has changed. Try again",
                ));
            }
            for (i, track) in tracks.iter().enumerate() {
                tx.execute(
                    "UPDATE music_tracks SET position=?2 WHERE id=?1",
                    params![track, i as i64],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// Forgets an own album. Its audio files stay.
    pub fn music_delete_album(&self, album: &str) -> Result<()> {
        self.with_db(|db| {
            let tx = db.conn.unchecked_transaction()?;
            own_album(&tx, album)?;
            for table in ["music_links", "music_album_artwork", "music_tracks"] {
                tx.execute(&format!("DELETE FROM {table} WHERE album_id=?1"), [album])?;
            }
            tx.execute("DELETE FROM music_albums WHERE id=?1", [album])?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn music_remove_track(&self, album: &str, track: &str) -> Result<()> {
        self.with_db(|db| {
            db.conn.execute(
                "DELETE FROM music_tracks WHERE album_id=?1 AND id=?2",
                params![album, track],
            )?;
            Ok(())
        })
    }

    fn music_open_name(&self, name: &str) -> Result<(File, &'static str)> {
        if let Some(path) = name.strip_prefix(crate::music_folders::IN_PLACE) {
            let path = Path::new(path);
            let mime = crate::music_folders::mime(path)
                .ok_or_else(|| AppError::new("MUSIC_MEDIA", "Unsupported audio format"))?;
            return Ok((open_regular(path)?, mime));
        }
        let mime = media_name(name)?;
        let directory = storage(&self.paths.data_dir)?;
        Ok((open_regular(&directory.join(name))?, mime))
    }

    pub fn music_open(&self, track: &str) -> Result<(File, &'static str)> {
        let (name, piece) = self
            .with_db(|db| {
                Ok(db
                    .conn
                    .query_row(
                        "SELECT t.media,path,start,length FROM music_tracks t
                         LEFT JOIN music_pieces piece ON piece.media=t.media WHERE id=?1",
                        [track],
                        |r| {
                            let path: Option<String> = r.get(1)?;
                            let piece = match path {
                                Some(path) => Some((path, r.get(2)?, r.get(3)?)),
                                None => None,
                            };
                            Ok((r.get::<_, String>(0)?, piece))
                        },
                    )
                    .optional()?)
            })?
            .ok_or_else(|| AppError::new("MUSIC_MISSING", "Track is no longer attached"))?;
        match piece {
            Some((path, start, length)) => Ok((
                open_regular(&self.music_piece(track, Path::new(&path), start, length)?)?,
                "audio/flac",
            )),
            None => self.music_open_name(&name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_embedded_titles_without_overwriting_existing_track_edits() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(dir.path().join("library")), true).unwrap();
        let id = album(&core);
        let source = dir.path().join("download-id.mp3");
        fs::write(
            &source,
            crate::music_metadata::tests::tagged_mp3("Opening Theme"),
        )
        .unwrap();
        assert_eq!(core.music_import(&id, vec![source.clone()]).unwrap(), 1);
        let tracks = core.music_albums(None).unwrap().remove(0).tracks;
        assert_eq!(tracks[0].title, "Opening Theme");
        core.with_db(|db| {
            db.conn.execute(
                "UPDATE music_tracks SET title='My title' WHERE id=?1",
                [&tracks[0].id],
            )?;
            Ok(())
        })
        .unwrap();
        assert_eq!(core.music_import(&id, vec![source]).unwrap(), 0);
        assert_eq!(
            core.music_albums(None).unwrap()[0].tracks[0].title,
            "My title"
        );
    }
    #[test]
    fn local_artwork_is_normalized_persistent_and_rejects_unsafe_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let core = Core::open_isolated(Some(root.clone()), true).unwrap();
        let id = album(&core);
        let image = dir.path().join("cover.png");
        image::RgbImage::new(800, 600).save(&image).unwrap();
        core.music_set_cover(&id, Some(image.clone())).unwrap();
        let albums = core.music_albums(None).unwrap();
        assert_eq!(albums[0].game_keys, vec!["game-one"]);
        assert_eq!(albums[0].cover_source.as_deref(), Some("Chosen locally"));
        let url = albums[0].cover_data_url.clone().unwrap();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(url.strip_prefix("data:image/jpeg;base64,").unwrap())
            .unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (512, 384));
        let bad = dir.path().join("fake.png");
        fs::write(&bad, b"<svg>fake</svg>").unwrap();
        assert!(core.music_set_cover(&id, Some(bad)).is_err());
        let link = dir.path().join("link.png");
        if marquee_platform::plant_link(&image, &link) {
            assert!(core.music_set_cover(&id, Some(link)).is_err());
        }
        assert!(core
            .music_set_cover(&id, Some(PathBuf::from("relative.png")))
            .is_err());
        assert!(normalize_cover(&vec![0; 4 * 1024 * 1024 + 1]).is_err());
        drop(core);
        let core = Core::open_isolated(Some(root), true).unwrap();
        assert_eq!(
            core.music_albums(None).unwrap()[0].cover_data_url.as_ref(),
            Some(&url)
        );
        core.music_set_cover(&id, None).unwrap();
        assert!(core.music_albums(None).unwrap()[0].cover_data_url.is_none());
    }

    pub(crate) fn wav(path: &Path) {
        let mut content = b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec();
        content.extend_from_slice(&[0; 32]);
        fs::write(path, content).unwrap();
    }
    fn album(core: &Core) -> String {
        core.music_save_album(AlbumDraft {
            game_key: "game-one".into(),
            album_id: None,
            title: "Original soundtrack".into(),
            artist: "Composer".into(),
            source_url: "https://example.com/album".into(),
        })
        .unwrap()
    }
    #[test]
    fn copied_tracks_deduplicate_and_links_survive_restart_without_scanning_audio_as_games() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let core = Core::open_isolated(Some(root.clone()), true).unwrap();
        let id = album(&core);
        let source = dir.path().join("01 Opening.wav");
        wav(&source);
        assert_eq!(
            core.music_import(&id, vec![source.clone(), source.clone()])
                .unwrap(),
            1
        );
        core.music_link("game-two", &id, true).unwrap();
        core.music_link("game-one", &id, false).unwrap();
        assert!(core.music_albums(Some("game-one")).unwrap().is_empty());
        let track = core.music_albums(Some("game-two")).unwrap()[0].tracks[0]
            .id
            .clone();
        fs::remove_file(source).unwrap();
        drop(core);
        let core = Core::open_isolated(Some(root), true).unwrap();
        let albums = core.music_albums(Some("game-two")).unwrap();
        assert!(core.snapshot().unwrap().editions.is_empty());
        assert_eq!(albums[0].tracks.len(), 1);
        assert!(albums[0].tracks[0].available);
        assert_eq!(albums[0].tracks[0].title, "01 Opening");
        assert!(core.music_open("../../config").is_err());
        core.music_remove_track(&id, &track).unwrap();
        assert!(core.music_open(&track).is_err());
        assert_eq!(
            fs::read_dir(core.paths.data_dir.join("music/media"))
                .unwrap()
                .count(),
            1
        );
    }
    #[test]
    fn standalone_albums_remain_browsable_after_game_unlink_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let core = Core::open_isolated(Some(root.clone()), true).unwrap();
        let id = core
            .music_save_album(AlbumDraft {
                game_key: String::new(),
                album_id: None,
                title: "Independent album".into(),
                artist: String::new(),
                source_url: String::new(),
            })
            .unwrap();
        assert_eq!(core.music_albums(None).unwrap()[0].id, id);
        assert!(core.music_albums(Some("")).unwrap().is_empty());
        core.music_link("game-one", &id, true).unwrap();
        assert_eq!(core.music_albums(Some("game-one")).unwrap().len(), 1);
        core.music_link("game-one", &id, false).unwrap();
        drop(core);
        let core = Core::open_isolated(Some(root), true).unwrap();
        assert_eq!(core.music_albums(None).unwrap()[0].id, id);
        assert!(core.music_albums(Some("game-one")).unwrap().is_empty());
    }
    #[test]
    fn duration_cache_survives_restart_and_unknown_duration_does_not_block_media() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let core = Core::open_isolated(Some(root.clone()), true).unwrap();
        let id = album(&core);
        let valid = dir.path().join("valid.wav");
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(16036u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend(16000u32.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(16000u32.to_le_bytes());
        bytes.resize(16044, 0);
        fs::write(&valid, bytes).unwrap();
        let unknown = dir.path().join("unknown.wav");
        wav(&unknown);
        core.music_import(&id, vec![valid, unknown]).unwrap();
        let tracks = &core.music_albums(None).unwrap()[0].tracks;
        assert_eq!(tracks[0].duration_seconds, Some(1.0));
        assert_eq!(tracks[1].duration_seconds, None);
        assert!(tracks.iter().all(|track| track.available));
        assert!(core.music_open(&tracks[1].id).is_ok());
        let cached: i64 = core
            .with_db(|db| {
                Ok(db
                    .conn
                    .query_row("SELECT COUNT(*) FROM music_media_metadata", [], |r| {
                        r.get(0)
                    })?)
            })
            .unwrap();
        assert_eq!(cached, 2);
        drop(core);
        let core = Core::open_isolated(Some(root), true).unwrap();
        let tracks = &core.music_albums(None).unwrap()[0].tracks;
        assert_eq!(tracks[0].duration_seconds, Some(1.0));
        assert_eq!(tracks[1].duration_seconds, None);
        assert!(tracks.iter().all(|track| track.available));
    }
    #[test]
    fn invalid_batches_do_not_publish_partial_tracks_and_symlinks_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(dir.path().join("library")), true).unwrap();
        let id = album(&core);
        let good = dir.path().join("good.wav");
        wav(&good);
        let bad = dir.path().join("fake.mp3");
        fs::write(&bad, b"<html>not audio</html>").unwrap();
        assert!(core.music_import(&id, vec![good.clone(), bad]).is_err());
        assert!(core.music_albums(None).unwrap()[0].tracks.is_empty());
        let link = dir.path().join("link.wav");
        if marquee_platform::plant_link(&good, &link) {
            assert!(core.music_import(&id, vec![link]).is_err());
        }
        let oversized = dir.path().join("huge.wav");
        File::create(&oversized)
            .unwrap()
            .set_len(MAX_FILE + 1)
            .unwrap();
        assert!(core.music_import(&id, vec![oversized]).is_err());
        assert!(core
            .music_import(&id, vec![PathBuf::from("relative.wav")])
            .is_err());
    }
    #[test]
    fn source_links_reject_active_schemes_and_credentials_and_missing_media_keeps_album() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(dir.path().join("library")), true).unwrap();
        for source in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "http://example.com",
            "https://user:secret@example.com/album",
        ] {
            assert!(validate_url(source).is_err());
        }
        let url = search_url("Sonic & Knuckles #1").unwrap();
        assert!(url.starts_with("https://www.youtube.com/results?search_query="));
        assert!(url.contains("%26"));
        assert!(url.contains("%23"));
        let id = album(&core);
        let source = dir.path().join("a.wav");
        wav(&source);
        core.music_import(&id, vec![source]).unwrap();
        let file = fs::read_dir(core.paths.data_dir.join("music/media"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        fs::remove_file(file).unwrap();
        let albums = core.music_albums(None).unwrap();
        assert_eq!(albums.len(), 1);
        assert!(!albums[0].tracks[0].available);
    }
}
