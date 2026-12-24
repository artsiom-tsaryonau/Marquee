//! Parts of a film that can be skipped: what came before, the opening and the credits.
//!
//! The file's chapters say where they are, if they have such names. If not, an episode is
//! compared with another one of its season: music that both play is the opening or the
//! credits. ffmpeg turns sound into fingerprints that stay alike for the same music.
use crate::{
    error::Result,
    film_previews::mark,
    films::{input, tool},
    Core,
};
use rusqlite::params;
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Recap,
    Intro,
    Credits,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Skip {
    pub part: Part,
    pub start: f64,
    pub end: f64,
}

/// Seconds between two fingerprints: 4096 samples at 11025 Hz, two thirds overlapping.
const STEP: f64 = 4096.0 / 3.0 / 11025.0;
/// One fingerprint hears this much, so the music goes on after the last one that is alike.
const HEARS: f64 = 2.5;
/// The most bits in which fingerprints of the same music differ.
const ALIKE: u32 = 6;
/// Fingerprints that may differ in between, such as a door that slams over the music.
const GAP: usize = 28;
const SHORTEST: f64 = 15.0;
const LONGEST_INTRO: f64 = 120.0;

fn part_named(title: &str) -> Option<Part> {
    let title = title.to_lowercase();
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |names: &[&str]| words.iter().any(|w| names.contains(w));
    if has(&["recap", "previously"]) {
        Some(Part::Recap)
    } else if has(&["credits", "outro", "ending", "ed", "closing"]) && !has(&["opening"]) {
        Some(Part::Credits)
    } else if has(&["intro", "opening", "op"])
        || title.contains("title sequence")
        || title.contains("main title")
    {
        Some(Part::Intro)
    } else {
        None
    }
}

fn from_chapters(json: &[u8]) -> Vec<Skip> {
    let value: serde_json::Value = serde_json::from_slice(json).unwrap_or_default();
    let time = |v: &serde_json::Value| {
        v.as_str()
            .and_then(|t| t.parse::<f64>().ok())
            .filter(|t| t.is_finite())
    };
    value["chapters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|chapter| {
            let (start, end) = (time(&chapter["start_time"])?, time(&chapter["end_time"])?);
            let part = part_named(chapter["tags"]["title"].as_str()?)?;
            // "Opening" can also be the first half of a film.
            let fits = end - start >= 5.0 && (part == Part::Credits || end - start <= 240.0);
            fits.then_some(Skip { part, start, end })
        })
        .collect()
}

/// The longest stretch that sounds the same in both, as seconds of `a`.
fn shared(a: &[u32], b: &[u32], longest: f64) -> Option<(f64, f64)> {
    // Where the same fingerprint stands in both, the distance between them is a hint how
    // far the music has moved. Silence repeats everywhere and says nothing.
    let mut places: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, print) in b.iter().enumerate() {
        places.entry(print >> 8).or_default().push(i);
    }
    let mut moved: HashMap<isize, usize> = HashMap::new();
    for (i, print) in a.iter().enumerate() {
        for j in places
            .get(&(print >> 8))
            .filter(|p| p.len() <= 8)
            .into_iter()
            .flatten()
        {
            *moved.entry(*j as isize - i as isize).or_default() += 1;
        }
    }
    let mut moved: Vec<_> = moved.into_iter().collect();
    moved.sort_by_key(|(by, count)| (std::cmp::Reverse(*count), *by));
    let stretch = |by: isize| {
        let (mut best, mut run) = ((0, 0), None::<(usize, usize)>);
        for (i, print) in a.iter().enumerate() {
            let same = i
                .checked_add_signed(by)
                .and_then(|j| b.get(j))
                .is_some_and(|other| (print ^ other).count_ones() <= ALIKE);
            if !same {
                continue;
            }
            run = match run {
                Some((from, last)) if i - last <= GAP => Some((from, i)),
                _ => Some((i, i)),
            };
            if let Some((from, to)) = run.filter(|r| r.1 - r.0 > best.1 - best.0) {
                best = (from, to);
            }
        }
        best
    };
    moved
        .into_iter()
        .take(12)
        .map(|(by, _)| stretch(by))
        .map(|(from, to)| (from as f64 * STEP, to as f64 * STEP))
        .filter(|(from, to)| (SHORTEST..=longest).contains(&(to - from)))
        .max_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0)))
}

struct Episode {
    id: String,
    path: PathBuf,
    duration: f64,
}

impl Episode {
    /// Where to look for the opening, and from where for the credits.
    fn parts(&self) -> [(&'static str, f64, f64); 2] {
        let first = (self.duration * 0.4).min(600.0);
        let last = (self.duration * 0.25).min(300.0);
        [("first", 0.0, first), ("last", self.duration - last, last)]
    }
}

impl Core {
    fn film_sound(
        &self,
        episode: &Episode,
        (name, start, length): (&str, f64, f64),
    ) -> Result<Vec<u32>> {
        let folder = self.paths.cache_dir.join("film-sound");
        let file = folder.join(format!("{}-{name}", mark(&episode.path, &episode.id)?));
        let bytes = match fs::read(&file) {
            Ok(known) => known,
            Err(_) => {
                let made = Command::new("timeout")
                    .arg("120")
                    .args(["nice", "-n", "10"])
                    .arg(tool(&self.paths.data_dir, "ffmpeg")?)
                    .args([
                        "-v",
                        "error",
                        "-nostdin",
                        "-protocol_whitelist",
                        "file,pipe",
                    ])
                    .args([
                        "-ss",
                        &format!("{start:.3}"),
                        "-t",
                        &format!("{length:.3}"),
                        "-i",
                    ])
                    .arg(input(&episode.path))
                    .args([
                        "-map",
                        "0:a:0",
                        "-ac",
                        "1",
                        "-f",
                        "chromaprint",
                        "-fp_format",
                        "raw",
                        "pipe:1",
                    ])
                    .stdin(Stdio::null())
                    .stderr(Stdio::null())
                    .output()?
                    .stdout;
                fs::create_dir_all(&folder)?;
                fs::write(&file, &made)?;
                made
            }
        };
        Ok(bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect())
    }

    /// This episode, then the nearest others of its season.
    fn film_season(&self, id: &str) -> Result<Vec<Episode>> {
        self.with_db(|db| {
            let mut statement = db.conn.prepare(
                "SELECT o.id,o.path,o.duration FROM film_items f JOIN film_items o
                 ON o.title=f.title AND o.season IS f.season AND o.episode IS NOT NULL
                 WHERE f.id=?1 AND f.episode IS NOT NULL
                 ORDER BY o.id<>f.id,abs(o.episode-f.episode),o.episode LIMIT 6",
            )?;
            let rows = statement.query_map(params![id], |r| {
                Ok(Episode {
                    id: r.get(0)?,
                    path: r.get::<_, String>(1)?.into(),
                    duration: r.get(2)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// What a player can offer to skip. An empty answer means that nothing was found.
    pub fn film_marks(&self, id: &str) -> Result<Vec<Skip>> {
        self.film_ready(id)?;
        let path = PathBuf::from(self.film_source(id)?.path);
        let mut found = from_chapters(
            &self.film_streams(&path, "chapter=start_time,end_time:chapter_tags=title")?,
        );
        let season = self.film_season(id)?;
        if let Some((this, others)) = season.split_first() {
            let others: Vec<_> = others
                .iter()
                .filter(|o| Path::is_file(&o.path))
                .take(2)
                .collect();
            for (part, at, longest) in [(Part::Intro, 0, LONGEST_INTRO), (Part::Credits, 1, 300.0)]
            {
                if found.iter().any(|s| s.part == part) || others.is_empty() {
                    continue;
                }
                let place = this.parts()[at];
                let sound = self.film_sound(this, place)?;
                for other in &others {
                    if let Some((start, end)) =
                        shared(&sound, &self.film_sound(other, other.parts()[at])?, longest)
                    {
                        found.push(Skip {
                            part,
                            start: place.1 + start,
                            end: (place.1 + end + HEARS).min(this.duration),
                        });
                        break;
                    }
                }
            }
        }
        found.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapters_name_what_can_be_skipped() {
        for (title, part) in [
            ("Intro", Some(Part::Intro)),
            ("OP", Some(Part::Intro)),
            ("Opening Credits", Some(Part::Intro)),
            ("Main Titles", Some(Part::Intro)),
            ("End Credits", Some(Part::Credits)),
            ("Previously on Lost", Some(Part::Recap)),
            ("Chapter 1", None),
            ("Operation Red", None),
            ("Edward leaves", None),
        ] {
            assert_eq!(part_named(title), part, "{title}");
        }
        let found = from_chapters(
            br#"{"chapters":[{"start_time":"0.0","end_time":"60.5","tags":{"title":"Intro"}},
            {"start_time":"60.5","end_time":"2400.0","tags":{"title":"Opening"}},
            {"start_time":"2400.0","end_time":"2500.0"},
            {"start_time":"2500.0","end_time":"2900.0","tags":{"title":"Credits"}}]}"#,
        );
        assert_eq!(
            found,
            [
                Skip {
                    part: Part::Intro,
                    start: 0.0,
                    end: 60.5
                },
                Skip {
                    part: Part::Credits,
                    start: 2500.0,
                    end: 2900.0
                },
            ]
        );
    }

    #[test]
    fn the_same_music_is_found_at_different_places() {
        let mut seed = 7u32;
        let mut noise = |n: usize| -> Vec<u32> {
            (0..n)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    seed ^ (seed >> 13)
                })
                .collect()
        };
        let music = noise(400);
        // Encoded another time, the same music differs in a few bits.
        let again: Vec<u32> = music
            .iter()
            .enumerate()
            .map(|(i, p)| if i % 3 == 0 { p ^ 0b1001 } else { *p })
            .collect();
        let a = [noise(300), music, noise(500)].concat();
        let b = [vec![0; 90], noise(60), again, noise(700)].concat();
        let (start, end) = shared(&a, &b, 120.0).unwrap();
        assert!(
            (start - 300.0 * STEP).abs() < 1.0 && (end - 700.0 * STEP).abs() < 1.0,
            "{start} {end}"
        );
        assert_eq!(shared(&a, &noise(900), 120.0), None);
        assert_eq!(shared(&vec![0; 900], &vec![0; 900], 120.0), None);
    }
}
