//! The owner's own videos: recordings, renders and clips from their folders.
//!
//! They are read and played as films are ([`crate::films`]), but are never listed among
//! them: their names are not looked up online and not told to other computers. One
//! folder with videos is one album; an own album holds videos from any of them.
use crate::{
    error::Result,
    films::{err, Film, Scan},
    Core,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};
use uuid::Uuid;

/// Starts the id of an album that is a folder.
const FOLDER: &str = "folder:";
const MAX_TITLE: usize = 300;

pub(crate) fn ensure_tables(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS video_albums(id TEXT PRIMARY KEY,title TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS video_album_items(album_id TEXT NOT NULL REFERENCES video_albums(id),
            video_id TEXT NOT NULL,position INTEGER NOT NULL,PRIMARY KEY(album_id,video_id));",
    )?;
    Ok(())
}

#[derive(Serialize)]
pub struct Video {
    #[serde(flatten)]
    pub film: Film,
    /// The name of its file without the ending. The title differs once it was renamed.
    pub file: String,
    pub bytes: u64,
}

#[derive(Serialize)]
pub struct VideoAlbum {
    pub id: String,
    pub title: String,
    pub in_folder: bool,
    /// Where that folder is, from the library folder on.
    pub place: Option<String>,
    pub videos: Vec<String>,
}

#[derive(Serialize)]
pub struct Videos {
    pub folders: Vec<String>,
    pub videos: Vec<Video>,
    pub albums: Vec<VideoAlbum>,
}

fn title(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_TITLE || text.chars().any(char::is_control) {
        return Err(err("Enter a name of at most 300 characters"));
    }
    Ok(text)
}

/// The start of a path that is `folder` itself or in it.
fn below(folder: &str) -> String {
    let separator = std::path::MAIN_SEPARATOR;
    format!("{}{separator}", folder.trim_end_matches(separator))
}

impl Core {
    pub fn videos(&self) -> Result<Videos> {
        let mut drives = self.drives()?;
        let mut albums: BTreeMap<String, VideoAlbum> = BTreeMap::new();
        let mut videos = Vec::new();
        let mut placed = self.places_of(true)?;
        placed.sort_by(|a, b| a.path.cmp(&b.path));
        for place in placed {
            let directory = place.path.parent().unwrap_or(&place.folder);
            let key = directory.to_string_lossy().into_owned();
            let name = directory.file_name().unwrap_or(directory.as_os_str());
            albums
                .entry(key.clone())
                .or_insert_with(|| VideoAlbum {
                    id: format!("{FOLDER}{key}"),
                    title: name.to_string_lossy().into_owned(),
                    in_folder: true,
                    place: Some(crate::music::place(&key, &place.folder.to_string_lossy())),
                    videos: Vec::new(),
                })
                .videos
                .push(place.film.id.clone());
            let drive = drives.of(&place.folder).map(|(drive, _)| drive.to_string());
            videos.push(Video {
                file: place
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                bytes: place.bytes,
                film: Film {
                    drive,
                    ..place.film
                },
            });
        }
        let own = self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT id,title FROM video_albums ORDER BY title COLLATE NOCASE,id")?;
            let mut own = statement
                .query_map([], |r| {
                    Ok(VideoAlbum {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        in_folder: false,
                        place: None,
                        videos: Vec::new(),
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut statement = db.conn.prepare(
                "SELECT i.video_id FROM video_album_items i JOIN film_items f ON f.id=i.video_id
                 WHERE i.album_id=?1 ORDER BY i.position",
            )?;
            for album in &mut own {
                album.videos = statement
                    .query_map([&album.id], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
            }
            Ok(own)
        })?;
        Ok(Videos {
            folders: self.folders_of(true)?,
            videos,
            albums: own.into_iter().chain(albums.into_values()).collect(),
        })
    }

    pub fn videos_add_folder(&self, path: &Path) -> Result<Scan> {
        self.add_folder_of(true, path)
    }

    pub fn videos_scan(&self) -> Result<Scan> {
        self.scan_of(true)
    }

    /// The folder was moved or renamed: names, own albums and progress stay.
    pub fn videos_move_folder(&self, from: &str, to: &Path) -> Result<Scan> {
        let to = self.folder_for(true, to)?;
        let new = to
            .to_str()
            .ok_or_else(|| err("This folder's name is not readable text"))?;
        let folders = self.folders_of(true)?;
        if !folders.iter().any(|known| known == from) {
            return Err(err("This folder is no longer in the list"));
        }
        if folders
            .iter()
            .any(|known| to.starts_with(known) || Path::new(known).starts_with(&to))
        {
            return Err(err("This folder is inside another one here, or holds one"));
        }
        self.with_db(|db| {
            let files = db
                .conn
                .prepare("SELECT path FROM film_items WHERE folder=?1")?
                .query_map([from], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?;
            let there = |path: &String| {
                Path::new(path)
                    .strip_prefix(from)
                    .is_ok_and(|rest| to.join(rest).exists())
            };
            if !files.is_empty() && !files.iter().any(there) {
                return Err(err(
                    "None of this folder's videos are there. Choose the folder that was moved",
                ));
            }
            let moved = db.conn.unchecked_transaction()?;
            moved.execute(
                "UPDATE film_items SET path=?2||substr(path,length(?1)+1),folder=?3 WHERE folder=?4",
                params![below(from), below(new), new, from],
            )?;
            moved.execute(
                "UPDATE film_folders SET path=?2 WHERE path=?1",
                [from, new],
            )?;
            moved.commit()?;
            Ok(())
        })?;
        self.videos_scan()
    }

    /// Another name in Marquee; the file keeps its own. Empty brings that one back.
    pub fn videos_rename(&self, id: &str, name: &str) -> Result<()> {
        let file = Path::new(&self.film_source(id)?.path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let name = match name.trim() {
            "" => &file,
            name => title(name)?,
        };
        self.with_db(|db| {
            db.conn.execute(
                "UPDATE film_items SET title=?2 WHERE id=?1",
                params![id, name],
            )?;
            Ok(())
        })
    }

    /// Makes an album, or renames the one named by `album`.
    pub fn videos_save_album(&self, album: Option<&str>, name: &str) -> Result<String> {
        let name = title(name)?;
        let id = album.map_or_else(|| Uuid::new_v4().to_string(), str::to_owned);
        self.with_db(|db| {
            if album.is_some() {
                own_album(&db.conn, &id)?;
            }
            db.conn.execute(
                "INSERT INTO video_albums(id,title) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET title=?2",
                [&id, name],
            )?;
            Ok(())
        })?;
        Ok(id)
    }

    /// Deletes an own album. Its videos stay in their folders.
    pub fn videos_delete_album(&self, album: &str) -> Result<()> {
        self.with_db(|db| {
            let deleted = db.conn.unchecked_transaction()?;
            own_album(&deleted, album)?;
            deleted.execute("DELETE FROM video_album_items WHERE album_id=?1", [album])?;
            deleted.execute("DELETE FROM video_albums WHERE id=?1", [album])?;
            deleted.commit()?;
            Ok(())
        })
    }

    /// What an own album holds, in this order.
    pub fn videos_set_album(&self, album: &str, videos: &[String]) -> Result<()> {
        self.with_db(|db| {
            let saved = db.conn.unchecked_transaction()?;
            own_album(&saved, album)?;
            saved.execute("DELETE FROM video_album_items WHERE album_id=?1", [album])?;
            for (position, id) in videos.iter().enumerate() {
                let known = saved.execute(
                    "INSERT OR IGNORE INTO video_album_items(album_id,video_id,position)
                     SELECT ?1,id,?3 FROM film_items WHERE id=?2",
                    params![album, id, position as i64],
                )?;
                if known == 0 && !videos[..position].contains(id) {
                    return Err(err("One of these videos is no longer in the library"));
                }
            }
            saved.commit()?;
            Ok(())
        })
    }
}

fn own_album(db: &Connection, album: &str) -> Result<()> {
    if album.starts_with(FOLDER) {
        return Err(err(
            "This album is a folder: it shows what is in the folder",
        ));
    }
    let known: Option<i64> = db
        .query_row("SELECT 1 FROM video_albums WHERE id=?1", [album], |r| {
            r.get(0)
        })
        .optional()?;
    known
        .map(drop)
        .ok_or_else(|| err("This album no longer exists"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn own_videos_are_albums_and_never_films() {
        let Some(ffmpeg) = crate::runners::which("ffmpeg") else {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        };
        let data = tempfile::tempdir().unwrap();
        crate::films::tests::own_ffmpeg(data.path());
        let core = Core::open_isolated(Some(data.path().to_path_buf()), false).unwrap();
        let home = tempfile::tempdir().unwrap();
        let home = marquee_platform::canonicalize(home.path()).unwrap();
        let folder = home.join("Clips");
        fs::create_dir_all(folder.join("Island")).unwrap();
        for name in ["walk-2019-1080p.mp4", "Island/Show S01E02.mp4"] {
            let made = Command::new(&ffmpeg)
                .args(["-v", "error", "-f", "lavfi", "-i"])
                .arg("testsrc=size=320x180:rate=10:duration=1")
                .arg(folder.join(name))
                .status()
                .unwrap();
            assert!(made.success());
        }
        let scan = core.videos_add_folder(&folder).unwrap();
        assert_eq!((scan.added, scan.unreadable), (2, 0));
        assert!(core.films().unwrap().films.is_empty());
        assert!(core.films().unwrap().folders.is_empty());
        assert!(core.film_places().unwrap().is_empty());
        assert!(core.film_destination().is_err());
        assert_eq!(core.films_scan().unwrap().added, 0);
        // A file is a film or a video, not both.
        assert!(core.films_add_folder(&folder.join("Island")).is_err());
        assert!(core.films_add_folder(&home).is_err());

        let library = core.videos().unwrap();
        let titles: Vec<_> = library.videos.iter().map(|v| &v.film.title).collect();
        assert_eq!(titles, ["Show S01E02", "walk-2019-1080p"]);
        assert!(library.videos.iter().all(|v| v.film.year.is_none()));
        let names: Vec<_> = library.albums.iter().map(|a| &a.title).collect();
        assert_eq!(names, ["Clips", "Island"]);
        assert_eq!(library.albums[1].place.as_deref(), Some("Clips/Island"));
        let ids: Vec<_> = library.videos.iter().map(|v| v.film.id.clone()).collect();
        assert!(core.film_still(&ids[0]).unwrap().starts_with(&[0xff, 0xd8]));

        let album = core.videos_save_album(None, " Best ").unwrap();
        core.videos_set_album(&album, &[ids[1].clone(), ids[0].clone()])
            .unwrap();
        core.videos_rename(&ids[1], "A walk").unwrap();
        assert!(core.videos_set_album(&album, &["gone".into()]).is_err());
        assert!(core.videos_set_album(&library.albums[0].id, &ids).is_err());

        // The folder gets another name: everything stays.
        let renamed = home.join("My clips");
        fs::rename(&folder, &renamed).unwrap();
        assert!(core
            .videos_move_folder(folder.to_str().unwrap(), data.path())
            .is_err());
        let scan = core
            .videos_move_folder(folder.to_str().unwrap(), &renamed)
            .unwrap();
        assert_eq!((scan.added, scan.updated), (0, 0));
        let library = core.videos().unwrap();
        assert_eq!(library.folders, [renamed.to_str().unwrap()]);
        assert_eq!(library.albums[0].title, "Best");
        assert_eq!(library.albums[0].videos, [ids[1].clone(), ids[0].clone()]);
        assert!(library.videos.iter().all(|v| v.film.available));
        let walk = library.videos.iter().find(|v| v.film.id == ids[1]).unwrap();
        assert_eq!(
            (walk.film.title.as_str(), walk.file.as_str()),
            ("A walk", "walk-2019-1080p")
        );
        core.videos_rename(&ids[1], "").unwrap();
        core.videos_delete_album(&album).unwrap();
        let library = core.videos().unwrap();
        assert_eq!(library.albums.len(), 2);
        assert_eq!(library.videos[1].film.title, "walk-2019-1080p");
    }
}
