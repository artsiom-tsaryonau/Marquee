//! The sound and subtitles of a film: tracks in its file and files beside it.
//!
//! Text becomes WebVTT, which the player draws over the picture. Subtitles that are
//! pictures (Blu-ray, DVD, television) are drawn into the film while it converts.
use crate::{
    error::Result,
    films::{err, even, input, tool, Conversion},
    Core,
};
use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// A choice of sound or subtitles. `id` is the stream's number in the file, or
/// [`BESIDE`] onwards for a subtitle file next to it.
#[derive(Serialize, Debug, PartialEq)]
pub struct Track {
    pub id: usize,
    pub language: String,
    pub title: String,
    /// Subtitles that are pictures; the film has to be converted to show them.
    pub picture: bool,
    #[serde(skip)]
    pub(crate) codec: String,
    /// The picture size that picture subtitles were made for.
    #[serde(skip)]
    canvas: Option<(u32, u32)>,
}

#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Tracks {
    pub audio: Vec<Track>,
    pub subtitles: Vec<Track>,
}

pub(crate) const BESIDE: usize = 1000;
const TEXT_CODECS: &[&str] = &["subrip", "ass", "ssa", "webvtt", "mov_text", "text"];
const PICTURE_CODECS: &[&str] = &["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"];
const TEXT_FILES: &[&str] = &["srt", "ass", "ssa", "vtt", "smi", "sub", "jss", "stl", "rt"];
/// `.idx` names the pictures in the `.sub` file next to it.
const PICTURE_FILES: &[&str] = &["sup", "idx"];
/// Enough of a file to tell its encoding.
const SAMPLE: u64 = 1024 * 1024;

fn parse_tracks(json: &[u8]) -> Tracks {
    let value: serde_json::Value = serde_json::from_slice(json).unwrap_or_default();
    let mut tracks = Tracks::default();
    for stream in value["streams"].as_array().map_or(&[][..], Vec::as_slice) {
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        let size = |v: &serde_json::Value| v.as_u64().filter(|n| (1..=16_384).contains(n));
        let Some(id) = stream["index"].as_u64() else {
            continue;
        };
        let codec = text(&stream["codec_name"]);
        let track = Track {
            id: id as usize,
            language: text(&stream["tags"]["language"]),
            title: text(&stream["tags"]["title"]),
            picture: PICTURE_CODECS.contains(&codec.as_str()),
            canvas: size(&stream["width"])
                .zip(size(&stream["height"]))
                .map(|(w, h)| (w as u32, h as u32)),
            codec,
        };
        match stream["codec_type"].as_str() {
            Some("audio") => tracks.audio.push(track),
            Some("subtitle") if track.picture || TEXT_CODECS.contains(&track.codec.as_str()) => {
                tracks.subtitles.push(track)
            }
            _ => {}
        }
    }
    tracks
}

/// `Film.srt` and `Film.en.srt` for `Film.mkv`, with the part between as language.
fn beside(film: &Path) -> Vec<(PathBuf, String)> {
    let stem = film.file_stem().unwrap_or_default().to_string_lossy();
    let mut found: Vec<(PathBuf, String)> = film
        .parent()
        .and_then(|folder| fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let (language, extension) = name.strip_prefix(stem.as_ref())?.rsplit_once('.')?;
            let extension = extension.to_ascii_lowercase();
            let known = TEXT_FILES.contains(&extension.as_str())
                || PICTURE_FILES.contains(&extension.as_str());
            let pictures = extension == "sub" && entry.path().with_extension("idx").is_file();
            (known && !pictures && (language.is_empty() || language.starts_with('.')))
                .then(|| (entry.path(), language.trim_matches('.').to_string()))
        })
        .collect();
    found.sort();
    found
}

fn is_picture(file: &Path) -> bool {
    file.extension()
        .is_some_and(|e| PICTURE_FILES.iter().any(|p| e.eq_ignore_ascii_case(p)))
}

/// What ffmpeg must be told to read a text file: older ones do not say in which
/// encoding they are, and without it every line with a letter beyond ASCII is lost.
fn encoding(bytes: &[u8]) -> Option<&'static str> {
    let marked = bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff");
    // A sample cut inside a letter is still good UTF-8.
    let utf8 = std::str::from_utf8(bytes).map_or_else(|e| e.error_len().is_none(), |_| true);
    if marked || utf8 {
        return None;
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    Some(detector.guess(None, Utf8Detection::Deny).name())
}

/// Picture subtitles for [`crate::films`] to draw into a film.
pub(crate) struct Burn {
    /// Their own file, or `None` for a stream of the film.
    pub file: Option<PathBuf>,
    pub stream: usize,
    pub canvas: Option<(u32, u32)>,
}

impl Burn {
    pub fn new(film: &Path, track: &Track) -> Result<Self> {
        let file = match track.id.checked_sub(BESIDE) {
            Some(i) => Some(file_beside(film, i)?),
            None => None,
        };
        Ok(Self {
            file,
            stream: track.id,
            canvas: track.canvas,
        })
    }

    /// The frame that holds both the picture and what the subtitles were made for. A
    /// cinema-wide film gets its black bars back, because lines are placed in them.
    pub fn frame(&self, (width, height): (u32, u32)) -> (u32, u32) {
        let Some((w, h)) = self.canvas else {
            return (width, height);
        };
        let (film, canvas) = (
            f64::from(width) / f64::from(height.max(1)),
            f64::from(w) / f64::from(h),
        );
        if film > canvas * 1.02 {
            (width, even(width, h, w))
        } else if film < canvas * 0.98 {
            (even(height, w, h), height)
        } else {
            (width, height)
        }
    }
}

fn file_beside(film: &Path, index: usize) -> Result<PathBuf> {
    beside(film)
        .into_iter()
        .nth(index)
        .map(|(path, _)| path)
        .ok_or_else(|| err("The subtitle file is missing"))
}

impl Core {
    /// `entries` of a file's streams as ffprobe's JSON.
    pub(crate) fn film_streams(&self, file: &Path, entries: &str) -> Result<Vec<u8>> {
        Ok(Command::new("timeout")
            .arg("20")
            .arg(tool(&self.paths.data_dir, "ffprobe")?)
            .args(["-v", "error", "-protocol_whitelist", "file"])
            .args(["-show_entries", entries, "-of", "json", "-i"])
            .arg(input(file))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()?
            .stdout)
    }

    /// The sound and subtitles to choose from, read from the file when it opens.
    pub fn film_tracks(&self, id: &str) -> Result<Tracks> {
        const ENTRIES: &str =
            "stream=index,codec_type,codec_name,width,height:stream_tags=language,title";
        self.film_ready(id)?;
        let path = PathBuf::from(self.film_source(id)?.path);
        let mut tracks = parse_tracks(&self.film_streams(&path, ENTRIES)?);
        for (i, (file, language)) in beside(&path).into_iter().enumerate() {
            let picture = is_picture(&file);
            let canvas = if picture {
                parse_tracks(&self.film_streams(&file, ENTRIES)?)
                    .subtitles
                    .first()
                    .and_then(|t| t.canvas)
            } else {
                None
            };
            tracks.subtitles.push(Track {
                id: BESIDE + i,
                language,
                title: String::new(),
                picture,
                codec: String::new(),
                canvas,
            });
        }
        Ok(tracks)
    }

    /// One text subtitle track as WebVTT, timed from `start` like a conversion is.
    pub fn film_subtitles(&self, id: &str, track: usize, start: f64) -> Result<Conversion> {
        if !start.is_finite() || start < 0.0 {
            return Err(err("Invalid start position"));
        }
        let known = self.film_tracks(id)?;
        if !known.subtitles.iter().any(|t| t.id == track && !t.picture) {
            return Err(err("This film has no such subtitles"));
        }
        let film = PathBuf::from(self.film_source(id)?.path);
        let mut read = Vec::new();
        let (path, stream) = match track.checked_sub(BESIDE) {
            Some(i) => {
                let path = file_beside(&film, i)?;
                let mut sample = Vec::new();
                File::open(&path)?.take(SAMPLE).read_to_end(&mut sample)?;
                if let Some(name) = encoding(&sample) {
                    read.extend(["-sub_charenc".into(), name.to_string()]);
                }
                // MicroDVD counts frames, not seconds.
                if sample.starts_with(b"{") {
                    if let Some(rate) = self.film_rate(&film)? {
                        read.extend(["-subfps".into(), rate]);
                    }
                }
                (path, 0)
            }
            None => (film, track),
        };
        let start = format!("{start:.3}");
        // The first seek is quick but lands early; the second drops what came before
        // `start`, which needs the file's own times until they are moved at the end.
        Conversion::start(
            Command::new(tool(&self.paths.data_dir, "ffmpeg")?)
                .args(["-v", "error", "-nostdin"])
                .args(["-protocol_whitelist", "file,pipe"])
                .args(["-copyts", "-ss", &start])
                .args(read)
                .arg("-i")
                .arg(input(&path))
                .args(["-map", &format!("0:{stream}"), "-ss", &start])
                .args(["-output_ts_offset", &format!("-{start}")])
                .args(["-f", "webvtt", "-flush_packets", "1", "pipe:1"]),
        )?
        .ok_or_else(|| err("These subtitles could not be read"))
    }

    /// Pictures per second, as the fraction the file gives.
    fn film_rate(&self, film: &Path) -> Result<Option<String>> {
        let json = self.film_streams(film, "stream=codec_type,avg_frame_rate")?;
        let value: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
        Ok(value["streams"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["codec_type"] == "video")
            .and_then(|s| s["avg_frame_rate"].as_str())
            .filter(|rate| !rate.starts_with('0') && !rate.ends_with("/0"))
            .map(str::to_string))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_keep_stream_numbers_and_know_pictures() {
        let tracks = parse_tracks(
            br#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264"},
            {"index":1,"codec_type":"audio","codec_name":"ac3","tags":{"language":"eng"}},
            {"index":2,"codec_type":"audio","codec_name":"aac","tags":{"language":"jpn","title":"Commentary"}},
            {"index":3,"codec_type":"subtitle","codec_name":"hdmv_pgs_subtitle","width":1920,"height":1080},
            {"index":4,"codec_type":"subtitle","codec_name":"subrip"},
            {"index":5,"codec_type":"subtitle","codec_name":"dvb_teletext"}]}"#,
        );
        let ids = |t: &[Track]| t.iter().map(|t| (t.id, t.picture)).collect::<Vec<_>>();
        assert_eq!(ids(&tracks.audio), [(1, false), (2, false)]);
        assert_eq!(tracks.audio[1].title, "Commentary");
        assert_eq!(ids(&tracks.subtitles), [(3, true), (4, false)]);
        assert_eq!(tracks.subtitles[0].canvas, Some((1920, 1080)));
    }

    #[test]
    fn files_beside_a_film_belong_to_it() {
        let folder = tempfile::tempdir().unwrap();
        for name in [
            "Film.mkv",
            "Film.en.srt",
            "Film.SMI",
            "Film.idx",
            "Film.sub",
            "Film II.srt",
            "Film.nfo",
        ] {
            fs::write(folder.path().join(name), "").unwrap();
        }
        let found: Vec<_> = beside(&folder.path().join("Film.mkv"))
            .into_iter()
            .map(|(p, l)| (p.file_name().unwrap().to_owned(), l, is_picture(&p)))
            .collect();
        assert_eq!(
            found,
            [
                ("Film.SMI".into(), String::new(), false),
                ("Film.en.srt".into(), "en".into(), false),
                ("Film.idx".into(), String::new(), true),
            ]
        );
    }

    #[test]
    fn old_encodings_are_recognised() {
        // "Привет, как дела?" in Windows-1251, and the same as UTF-8.
        let old = b"\xcf\xf0\xe8\xe2\xe5\xf2, \xea\xe0\xea \xe4\xe5\xeb\xe0?";
        assert_eq!(encoding(old), Some("windows-1251"));
        let new = "Привет, как дела?".as_bytes();
        assert_eq!(encoding(new), None);
        assert_eq!(encoding(&new[..new.len() - 2]), None);
        assert_eq!(encoding(b"\xff\xfeH\0i\0"), None);
    }

    #[test]
    fn the_frame_holds_picture_and_subtitles() {
        let made_for = |canvas| Burn {
            file: None,
            stream: 0,
            canvas,
        };
        let hd = made_for(Some((1920, 1080)));
        assert_eq!(hd.frame((1920, 800)), (1920, 1080));
        assert_eq!(hd.frame((3840, 1600)), (3840, 2160));
        assert_eq!(hd.frame((1920, 1080)), (1920, 1080));
        assert_eq!(hd.frame((1440, 1080)), (1920, 1080));
        assert_eq!(made_for(None).frame((1920, 800)), (1920, 800));
    }
}
