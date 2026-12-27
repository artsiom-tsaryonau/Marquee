//! The films and albums of other computers, by name only.
use super::Computer;
use crate::drives::Drive;
use crate::error::Result;
use crate::Core;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MAX_ENTRIES: usize = 100_000;

/// A film or an episode as one computer describes it to another.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct FilmListing {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub seconds: u32,
    pub height: u32,
    /// Zero when it is not one file.
    pub bytes: u64,
    pub drive: Option<Drive>,
    /// Its disk is not connected.
    pub away: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct AlbumListing {
    pub title: String,
    pub artist: String,
    pub songs: u32,
    pub seconds: u32,
    pub drive: Option<Drive>,
    pub away: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub(super) struct Media {
    pub films: Vec<FilmListing>,
    pub albums: Vec<AlbumListing>,
}

fn named(title: &str, drive: &Option<Drive>) -> bool {
    !title.trim().is_empty() && title.len() <= 1000 && drive.as_ref().is_none_or(Drive::valid)
}

impl Media {
    /// Another computer's words have limits.
    pub fn checked(mut self) -> Self {
        self.films.retain(|f| named(&f.title, &f.drive));
        self.films.truncate(MAX_ENTRIES);
        self.albums
            .retain(|a| named(&a.title, &a.drive) && a.artist.len() <= 1000);
        self.albums.truncate(MAX_ENTRIES);
        self
    }
}

/// An entry of another computer.
#[derive(Serialize, Debug)]
pub struct Elsewhere<T> {
    pub computer: String,
    /// This library has it too.
    pub here: bool,
    /// Its disk, as text.
    pub place: Option<String>,
    #[serde(flatten)]
    pub about: T,
}

#[derive(Serialize, Debug)]
pub struct SharedMedia {
    pub computers: Vec<Computer>,
    pub films: Vec<Elsewhere<FilmListing>>,
    pub albums: Vec<Elsewhere<AlbumListing>>,
}

type FilmKey = (String, Option<u32>, Option<u32>);

/// The year is often missing from one of two names, so it only counts for films.
fn film_key(film: &FilmListing) -> FilmKey {
    let title = film.title.to_lowercase();
    match film.episode {
        Some(_) => (title, film.season, film.episode),
        None => (title, None, film.year),
    }
}

fn album_key(album: &AlbumListing) -> (String, String) {
    (album.title.to_lowercase(), album.artist.to_lowercase())
}

impl Core {
    /// Copied songs and films without files are not told: a wish is not a place.
    pub(super) fn own_media(&self) -> Result<Media> {
        let mut drives = self.drives()?;
        let films = self
            .film_places()?
            .into_iter()
            .map(|(film, bytes, folder)| {
                let drive = drives.of(&folder);
                (
                    drive.as_ref().is_some_and(|(_, here)| !here),
                    film.available,
                    FilmListing {
                        title: film.title,
                        year: film.year,
                        season: film.season,
                        episode: film.episode,
                        seconds: film.duration as u32,
                        height: film.height,
                        bytes,
                        drive: drive.map(|(drive, _)| drive),
                        away: false,
                    },
                )
            })
            .filter(|(away, available, _)| *away || *available)
            .map(|(away, _, film)| FilmListing { away, ..film })
            .collect();
        let folders = self.music_places()?;
        let albums = self
            .music_albums(None)?
            .into_iter()
            .filter(|album| !album.tracks.is_empty())
            .map(|album| {
                let drive = folders.get(&album.id).and_then(|folder| drives.of(folder));
                AlbumListing {
                    songs: album.tracks.len() as u32,
                    seconds: album
                        .tracks
                        .iter()
                        .filter_map(|t| t.duration_seconds)
                        .sum::<f64>() as u32,
                    away: drive.as_ref().is_some_and(|(_, here)| !here),
                    drive: drive.map(|(drive, _)| drive),
                    title: album.title,
                    artist: album.artist,
                }
            })
            .collect();
        Ok(Media { films, albums })
    }

    /// Films and albums of the other computers, also of those that are off.
    pub fn computers_media(&self) -> Result<SharedMedia> {
        let computers = self.computer_views(&HashMap::new())?;
        let lists: Vec<(String, Media)> = self.computer_media_lists()?;
        let own = match lists.is_empty() {
            true => Media::default(),
            false => self.own_media()?,
        };
        let own_films: HashSet<_> = own.films.iter().map(film_key).collect();
        let own_albums: HashSet<_> = own.albums.iter().map(album_key).collect();
        let (mut films, mut albums) = (Vec::new(), Vec::new());
        let text = |drive: &Option<Drive>| drive.as_ref().map(ToString::to_string);
        for (computer, media) in lists {
            films.extend(media.films.into_iter().map(|about| Elsewhere {
                computer: computer.clone(),
                here: own_films.contains(&film_key(&about)),
                place: text(&about.drive),
                about,
            }));
            albums.extend(media.albums.into_iter().map(|about| Elsewhere {
                computer: computer.clone(),
                here: own_albums.contains(&album_key(&about)),
                place: text(&about.drive),
                about,
            }));
        }
        Ok(SharedMedia {
            computers,
            films,
            albums,
        })
    }
}
