//! Films and series played from the owner's own folders. Files stay where they
//! are: nothing is copied, renamed or deleted, and they never become games.
//!
//! A file the player understands is served as it is. Anything else is converted
//! by ffmpeg while it plays, and `Enhance` adds a neural upscaler (ArtCNN) to
//! that conversion.
use crate::{
    dvd,
    error::{AppError, Result},
    film_tracks::Burn,
    Core,
};
use marquee_manager::torrent::{Request, TransferStatus};
use marquee_platform::OpenOptionsExt;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::{Duration, UNIX_EPOCH},
};
use uuid::Uuid;

const EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "m2ts", "wmv", "mpg", "mpeg",
];
const MAX_DEPTH: usize = 8;
const MAX_FILES: usize = 20_000;
/// Files read at once by a scan. More does not help: the disk is the limit.
const MAX_PROBES: usize = 12;
/// Watched once this share has played: the rest is credits.
const WATCHED_AT: f64 = 0.92;
/// Jellyfin's ffmpeg build. Distributions leave out decoders such as HEVC.
const FFMPEG: &str = "8.1.3-2";
/// The build for this computer, as `(file name ending, SHA-256)`, if there is one.
const FFMPEG_BUILD: Option<(&str, &str)> = if cfg!(target_arch = "x86_64") {
    if cfg!(target_os = "linux") {
        Some((
            "linux64-gpl.tar.xz",
            "1df84d04c4322902dba81c290508cdf3d89524d210b9fe03154bea6c4e3bfbb6",
        ))
    } else if cfg!(windows) {
        Some((
            "win64-clang-gpl.zip",
            "b65dd5011a80b5abec08bd559489cf188217238c8e38b5bf553504c974f5694d",
        ))
    } else {
        None
    }
} else {
    None
};
const MAX_FFMPEG: u64 = 128 * 1024 * 1024;
static INSTALL: Mutex<()> = Mutex::new(());
/// ArtCNN by Joao Chrisostomo and Kacper Michajlow, MIT (licence in the file).
const UPSCALER: &str = include_str!("../../../catalog/shaders/ArtCNN_C4F16.glsl");

pub(crate) fn err(message: &str) -> AppError {
    AppError::new("FILMS", message)
}

/// The folder with the managed ffmpeg and ffprobe, downloaded on first use.
fn tools(data: &Path) -> Result<PathBuf> {
    let (ending, sha256) =
        FFMPEG_BUILD.ok_or_else(|| err("No managed ffmpeg for this computer"))?;
    let parent = data.join("film-tools");
    let dir = parent.join(FFMPEG);
    let _guard = INSTALL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if dir.is_dir() {
        return Ok(dir);
    }
    fs::create_dir_all(&parent)?;
    let work = tempfile::tempdir_in(&parent)?;
    let archive = work.path().join("ffmpeg.archive");
    crate::http::download_verified(
        &format!("https://github.com/jellyfin/jellyfin-ffmpeg/releases/download/v{FFMPEG}/jellyfin-ffmpeg_{FFMPEG}_portable_{ending}"),
        sha256,
        &crate::http::UrlRule::GithubRelease("jellyfin/jellyfin-ffmpeg"),
        &archive,
        MAX_FFMPEG,
        Duration::from_secs(600),
        |_| Ok(()),
    )?;
    let out = work.path().join("out");
    fs::create_dir(&out)?;
    if ending.ends_with(".zip") {
        crate::ports::extract_zip(&archive, &out)?;
    } else {
        crate::ports::extract_tar_xz(&archive, &out)?;
    }
    // Published whole or not at all, so an existing folder is a complete one.
    fs::rename(&out, &dir)?;
    Ok(dir)
}

/// `ffmpeg` or `ffprobe`: the managed build, or this computer's own without it.
pub(crate) fn tool(data: &Path, name: &str) -> Result<PathBuf> {
    match tools(data) {
        Ok(dir) => Ok(dir.join(marquee_platform::program_name(name))),
        Err(failure) => crate::runners::which(name).ok_or_else(|| {
            err(&format!(
                "Could not download ffmpeg, which plays and reads films: {}",
                failure.message
            ))
        }),
    }
}

pub fn ensure_tables(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS film_folders(path TEXT PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS film_items(id TEXT PRIMARY KEY,path TEXT NOT NULL UNIQUE,folder TEXT NOT NULL,
            title TEXT NOT NULL,year INTEGER,season INTEGER,episode INTEGER,
            size INTEGER NOT NULL,modified INTEGER NOT NULL,duration REAL NOT NULL,width INTEGER NOT NULL,height INTEGER NOT NULL,
            video TEXT NOT NULL,audio TEXT NOT NULL,hdr INTEGER NOT NULL,
            position REAL NOT NULL DEFAULT 0,watched INTEGER NOT NULL DEFAULT 0,added INTEGER NOT NULL DEFAULT 0);",
    )?;
    if db.prepare("SELECT added FROM film_items").is_err() {
        // Nobody noted the day for these; the file's own date is the closest to it.
        db.execute_batch(
            "ALTER TABLE film_items ADD COLUMN added INTEGER NOT NULL DEFAULT 0;
             UPDATE film_items SET added=modified;",
        )?;
    }
    if db.prepare("SELECT videos FROM film_folders").is_err() {
        db.execute_batch("ALTER TABLE film_folders ADD COLUMN videos INTEGER NOT NULL DEFAULT 0;")?;
    }
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Name {
    title: String,
    year: Option<u32>,
    season: Option<u32>,
    episode: Option<u32>,
}

/// `S01E02` or `1x02`, from one word.
fn episode(word: &str) -> Option<(u32, u32)> {
    let word = word.to_ascii_lowercase();
    let number = |s: &str| {
        (!s.is_empty() && s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    };
    if let Some((season, rest)) = word.strip_prefix('s').and_then(|w| w.split_once('e')) {
        // Double episodes (`S01E01E02`, `S01E01-E02`) are filed under the first.
        let first = rest.split(['e', '-']).next()?;
        return Some((number(season)?, number(first)?));
    }
    let (season, first) = word.split_once('x')?;
    // `1920x1080` has too many digits; `10x05` is an episode.
    (season.len() <= 2 && first.len() <= 2).then_some(())?;
    Some((number(season)?, number(first)?))
}

fn release_word(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    matches!(
        word.as_str(),
        "480p"
            | "576p"
            | "720p"
            | "1080p"
            | "1080i"
            | "2160p"
            | "4k"
            | "uhd"
            | "bluray"
            | "blu-ray"
            | "bdrip"
            | "brrip"
            | "bdremux"
            | "remux"
            | "web-dl"
            | "webdl"
            | "webrip"
            | "hdtv"
            | "dvdrip"
            | "x264"
            | "x265"
            | "h264"
            | "h265"
            | "hevc"
            | "hdr"
            | "hdr10"
            | "10bit"
    )
}

fn clean(words: &[&str]) -> String {
    words
        .join(" ")
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '(' | '['))
        .to_string()
}

fn season_folder(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let rest = name
        .strip_prefix("season")
        .or_else(|| name.strip_prefix("specials"))
        .or_else(|| name.strip_prefix('s'));
    rest.is_some_and(|r| r.trim().bytes().all(|b| b.is_ascii_digit()))
}

fn stem(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// Title, year and episode from a path relative to the library folder.
fn name(relative: &Path) -> Name {
    let stem = stem(relative);
    let mut found = words(&stem);
    // `Show/Season 1/S01E02.mkv`: the show is a folder.
    if found.season.is_some() && found.title.is_empty() {
        let show = relative
            .ancestors()
            .skip(1)
            .filter_map(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .find(|n| !season_folder(n) && !is_hash(n));
        if let Some(show) = show {
            let show = words(&show);
            found.title = show.title;
            found.year = found.year.or(show.year);
        }
    }
    if found.title.is_empty() {
        found.title = stem;
    }
    found
}

/// A disc of a set is a season of its own: its films have no other order.
fn on_disc(place: dvd::Place) -> Name {
    let mut name = words(&place.name);
    if name.title.is_empty() {
        name.title = place.name;
    }
    if place.disc.is_some() || place.of > 1 {
        name.season = Some(place.disc.or(name.season).unwrap_or(1));
        name.episode = Some(place.number);
    }
    name
}

fn words(text: &str) -> Name {
    // A name with spaces keeps its dots: "Mr. Robot"; without, dots are the spaces.
    let text = if text.contains(' ') {
        text.replace('_', " ")
    } else {
        text.replace(['.', '_'], " ")
    };
    let words: Vec<&str> = text.split_whitespace().collect();
    let plain = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let mut result = Name::default();
    let mut end = words.len();
    for (i, word) in words.iter().enumerate() {
        let word = plain(word);
        if let Some((season, first)) = episode(&word) {
            result.season = Some(season);
            result.episode = Some(first);
            end = i;
            break;
        }
        if release_word(&word) && i > 0 {
            end = i;
            break;
        }
    }
    // The last year wins and never the first word: "2012 (2009)", "1917 (2019)".
    let year = words[..end]
        .iter()
        .enumerate()
        .skip(1)
        .rev()
        .find_map(|(i, w)| {
            let w = plain(w);
            let year = (w.len() == 4).then(|| w.parse::<u32>().ok()).flatten()?;
            (1900..2100).contains(&year).then_some((i, year))
        });
    if let Some((i, year)) = year {
        result.year = Some(year);
        end = i;
    }
    result.title = clean(&words[..end]);
    result
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Probe {
    duration: f64,
    width: u32,
    height: u32,
    video: String,
    audio: String,
    hdr: bool,
}

fn parse_probe(json: &[u8]) -> Option<Probe> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    let mut probe = Probe {
        duration: value["format"]["duration"]
            .as_str()
            .and_then(|d| d.parse().ok())
            .filter(|d: &f64| d.is_finite() && *d > 0.0)
            .unwrap_or(0.0),
        ..Probe::default()
    };
    for stream in value["streams"].as_array()? {
        let codec = stream["codec_name"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        match stream["codec_type"].as_str() {
            // Embedded covers are video streams too.
            Some("video")
                if probe.video.is_empty() && stream["disposition"]["attached_pic"] != 1 =>
            {
                probe.video = codec;
                probe.width = stream["width"].as_u64().unwrap_or(0) as u32;
                probe.height = stream["height"].as_u64().unwrap_or(0) as u32;
                probe.hdr = matches!(
                    stream["color_transfer"].as_str(),
                    Some("smpte2084" | "arib-std-b67")
                );
            }
            Some("audio") if probe.audio.is_empty() => probe.audio = codec,
            _ => {}
        }
    }
    (!probe.video.is_empty()).then_some(probe)
}

/// `-i` and the film. ffmpeg reads names such as `concat:x` as protocols; `file:` rules
/// that out.
pub(crate) fn input(path: &Path) -> Vec<std::ffi::OsString> {
    dvd::input(path).unwrap_or_else(|| {
        let mut value = std::ffi::OsString::from("file:");
        value.push(path);
        vec!["-i".into(), value]
    })
}

fn probe(ffprobe: &Path, path: &Path) -> Option<Probe> {
    let mut read = marquee_platform::Limited::new(ffprobe, 20);
    read.command()
        .args(["-v", "error", "-protocol_whitelist", "file"])
        .args(["-show_entries", "format=duration:stream=codec_type,codec_name,width,height,color_transfer:stream_disposition=attached_pic"])
        .args(["-of", "json"])
        .args(input(path));
    let mut found = parse_probe(&read.output().ok()?.stdout)?;
    if dvd::is_title(path) {
        // DVD pixels are not square. Conversions make them so.
        found.width = dvd::width(path, found.height);
    }
    Some(found)
}

/// The folder of a transfer that `file` belongs to: `<folder>/<hash>/…`, which the
/// transfer marks next to it.
fn transfer_folder(folder: &Path, file: &Path) -> Option<PathBuf> {
    let first = file.strip_prefix(folder).ok()?.components().next()?;
    let first = first.as_os_str().to_str().filter(|n| is_hash(n))?;
    folder
        .join(format!(".marquee-transfer-{first}"))
        .is_file()
        .then(|| folder.join(first))
}

fn is_hash(name: &str) -> bool {
    name.len() == 40 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn walk(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if found.len() >= MAX_FILES || entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        // `file_type` does not follow links, so a link cannot lead out of the folder.
        match entry.file_type() {
            Ok(kind) if kind.is_dir() && dvd::is_disc(&path) => found.extend(dvd::titles(&path)),
            Ok(kind) if kind.is_dir() && depth < MAX_DEPTH => walk(&path, depth + 1, found),
            Ok(kind) if kind.is_file() => {
                let known = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
                let sample = path
                    .file_stem()
                    .is_some_and(|s| s.eq_ignore_ascii_case("sample"));
                if known && !sample {
                    found.push(path);
                }
            }
            _ => {}
        }
    }
}

/// Whether a browser and the desktop window can play the file as it is.
fn direct(path: &str, video: &str, audio: &str) -> Option<&'static str> {
    let extension = path.rsplit('.').next()?.to_ascii_lowercase();
    match (extension.as_str(), video, audio) {
        ("mp4" | "m4v", "h264", "aac" | "mp3" | "") => Some("video/mp4"),
        ("webm", "vp8" | "vp9" | "av1", "opus" | "vorbis" | "") => Some("video/webm"),
        _ => None,
    }
}

#[derive(Serialize)]
pub struct Film {
    pub id: String,
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub hdr: bool,
    pub position: f64,
    pub watched: bool,
    /// When it came into the library, in seconds since 1970.
    pub added: i64,
    pub available: bool,
    /// Plays without conversion, so the player can seek in the file itself.
    pub direct: bool,
    pub can_enhance: bool,
    /// Its entry in [`Films::info`], once looked up.
    pub info_key: String,
    /// The disk with its folder.
    pub drive: Option<String>,
}

#[derive(Serialize)]
pub struct Films {
    pub folders: Vec<String>,
    pub films: Vec<Film>,
    pub info: HashMap<String, crate::film_info::Info>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Scan {
    pub added: usize,
    pub updated: usize,
    pub unreadable: usize,
}

/// A film or video and where it is.
pub(crate) struct Placed {
    pub film: Film,
    pub bytes: u64,
    pub folder: PathBuf,
    pub path: PathBuf,
}

pub(crate) struct Source {
    pub path: String,
    video: String,
    audio: String,
    width: u32,
    height: u32,
    pub hdr: bool,
    pub duration: f64,
    /// The chosen audio stream; the file's first one without a choice.
    sound: Option<usize>,
    /// Picture subtitles to draw into the film.
    burn: Option<Burn>,
}

/// What can differ between two conversions of one film.
#[derive(Default, Clone, Copy)]
pub struct Playback {
    pub start: f64,
    pub enhance: bool,
    /// An audio track's `id` from [`Core::film_tracks`].
    pub sound: Option<usize>,
    /// A picture subtitle track's `id`.
    pub burn: Option<usize>,
}

/// A running conversion. Dropping it, as when the player seeks or closes,
/// stops ffmpeg.
pub struct Conversion {
    child: Child,
    output: std::io::Chain<std::io::Cursor<Vec<u8>>, ChildStdout>,
}
impl Conversion {
    /// `None` when ffmpeg ends without writing anything.
    pub(crate) fn start(command: &mut Command) -> Result<Option<Self>> {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| err("ffmpeg did not start"))?;
        let mut output = child
            .stdout
            .take()
            .ok_or_else(|| err("ffmpeg gave no output"))?;
        // Wait for the first bytes: a format ffmpeg cannot read ends here, not as an
        // empty film.
        let mut first = vec![0; 4096];
        let read = output.read(&mut first).unwrap_or(0);
        first.truncate(read);
        let conversion = Self {
            child,
            output: std::io::Cursor::new(first).chain(output),
        };
        Ok((read > 0).then_some(conversion))
    }
}
impl Read for Conversion {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.output.read(buf)
    }
}
impl Drop for Conversion {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What converts a film: a graphics card's own video encoder, or the processor.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoder {
    Nvidia,
    Amd,
    Processor,
}

/// The encoders to try, in order. All write H.264, so a film plays everywhere,
/// whichever computer converts it.
fn encoders() -> Vec<Encoder> {
    if cfg!(windows) {
        // Each driver puts its video encoder there. One may stay behind when a card is
        // replaced, or belong to a card too old for a film, so the next one follows.
        let system = std::env::var_os("SystemRoot").map(|r| Path::new(&r).join("System32"));
        let has = |file: &str| system.as_ref().is_some_and(|s| s.join(file).exists());
        return [
            (Encoder::Nvidia, has("nvEncodeAPI64.dll")),
            (Encoder::Amd, has("amfrt64.dll")),
            (Encoder::Processor, true),
        ]
        .into_iter()
        .filter_map(|(encoder, present)| present.then_some(encoder))
        .collect();
    }
    if Path::new("/proc/driver/nvidia/version").exists() {
        vec![Encoder::Nvidia]
    } else {
        vec![Encoder::Processor]
    }
}

fn enhanceable(height: u32) -> bool {
    (1..=1080).contains(&height)
}

/// ffmpeg arguments for a conversion that starts `start` seconds in.
/// `size` scaled by `part / whole`, as video encoders need it: even.
pub(crate) fn even(size: u32, part: u32, whole: u32) -> u32 {
    let scaled = u64::from(size) * u64::from(part) / u64::from(whole.max(1));
    (scaled as u32).next_multiple_of(2)
}

fn arguments(
    source: &Source,
    start: f64,
    shader: Option<&Path>,
    encoder: Encoder,
) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> = ["-v", "error", "-nostdin"].map(Into::into).into();
    let gpu = shader.is_some() || source.hdr;
    if gpu {
        // Name the card: the first Vulkan device can be the processor's own graphics.
        let device = if encoder == Encoder::Nvidia {
            "vulkan=vk:NVIDIA"
        } else {
            "vulkan=vk"
        };
        args.extend(["-init_hw_device", device, "-filter_hw_device", "vk"].map(Into::into));
    }
    // Copied streams can only start at a key frame, seconds before the asked time, and
    // the timeline would drift: copy from the beginning only.
    let beginning = start == 0.0;
    let copy = source.video == "h264" && !gpu && beginning && source.burn.is_none();
    // ffmpeg decodes on the processor by itself when the card cannot.
    match encoder {
        _ if copy => {}
        Encoder::Nvidia => args.extend(["-hwaccel", "cuda"].map(Into::into)),
        Encoder::Amd => args.extend(["-hwaccel", "d3d11va"].map(Into::into)),
        Encoder::Processor => {}
    }
    args.extend(["-protocol_whitelist", "file,pipe", "-ss"].map(Into::into));
    args.push(format!("{start:.3}").into());
    args.extend(input(Path::new(&source.path)));
    let beside = source.burn.as_ref().and_then(|b| b.file.as_deref());
    if let Some(file) = beside {
        args.extend(["-ss".into(), format!("{start:.3}").into()]);
        args.extend(input(file));
    }
    let mut size = (source.width, source.height);
    let mut filter = Vec::new();
    let disc = dvd::is_title(Path::new(&source.path));
    if disc {
        // Made for old televisions: every picture is two halves.
        filter.push("bwdif=mode=send_frame:deint=interlaced".to_string());
        filter.push(format!("scale={}:{},setsar=1", source.width, source.height));
    }
    if gpu {
        let mut step = String::from(
            "libplacebo=format=yuv420p:colorspace=bt709:color_primaries=bt709:color_trc=bt709",
        );
        // AMD's Windows driver has no memory for separate copies to and from the card;
        // there libplacebo does both by itself.
        if !cfg!(windows) {
            step.insert_str(0, "hwupload,");
        }
        if let Some(shader) = shader {
            let height = (source.height * 2).min(2160);
            size = (even(source.width, height, source.height), height);
            // The path is Marquee's own data folder; quote it for ffmpeg's filter syntax.
            let shader = shader
                .to_string_lossy()
                .replace('\\', "\\\\")
                .replace('\'', "\\'")
                .replace(':', "\\:");
            step += &format!(
                ":w={}:h={height}:upscaler=ewa_lanczos:custom_shader_path='{shader}'",
                size.0
            );
        }
        filter.push(step);
        if !cfg!(windows) {
            filter.push("hwdownload,format=yuv420p".into());
        }
    }
    if let Some(burn) = &source.burn {
        let (width, height) = burn.frame(size);
        if (width, height) != size {
            filter.push(format!("pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"));
        }
        if filter.is_empty() {
            filter.push("null".into());
        }
        let subtitles = match beside {
            Some(_) => "1:s:0".to_string(),
            None => format!("0:{}", burn.stream),
        };
        let graph = format!(
            "[0:v:0]{}[v];[{subtitles}]scale={width}:{height}[s];\
             [v][s]overlay=eof_action=pass:repeatlast=0,format=yuv420p[o]",
            filter.join(",")
        );
        args.extend(["-filter_complex".into(), graph.into()]);
        args.extend(["-map", "[o]", "-map"].map(Into::into));
    } else {
        args.extend(["-map", "0:v:0", "-map"].map(Into::into));
    }
    args.push(
        source
            .sound
            .map_or("0:a:0?".into(), |s| format!("0:{s}").into()),
    );
    args.extend(["-sn", "-dn"].map(Into::into));
    if source.burn.is_none() && !filter.is_empty() {
        args.extend(["-vf".into(), filter.join(",").into()]);
    }
    if copy {
        args.extend(["-c:v", "copy"].map(Into::into));
    } else {
        if !gpu {
            args.extend(["-pix_fmt", "yuv420p"].map(Into::into));
        }
        let encoder: &[&str] = match encoder {
            Encoder::Nvidia => &["-c:v", "h264_nvenc", "-preset", "p4", "-cq", "19"],
            // 24 here gives the size and picture of the processor's 19.
            Encoder::Amd => &[
                "-c:v", "h264_amf", "-quality", "quality", "-rc", "cqp", "-qp_i", "24", "-qp_p",
                "24", "-qp_b", "24",
            ],
            Encoder::Processor => &["-c:v", "libx264", "-preset", "veryfast", "-crf", "19"],
        };
        args.extend(encoder.iter().map(Into::into));
        args.extend(["-g", "48"].map(Into::into));
    }
    let audio: &[&str] = if source.audio == "aac" && beginning {
        &["-c:a", "copy"]
    } else {
        &["-c:a", "aac", "-ac", "2", "-b:a", "256k"]
    };
    args.extend(audio.iter().map(Into::into));
    args.extend(
        [
            "-movflags",
            // `delay_moov` records where the first frame belongs; `empty_moov` starts
            // the timeline a few frames late.
            "frag_keyframe+delay_moov+default_base_moof",
            "-f",
            "mp4",
            "pipe:1",
        ]
        .map(Into::into),
    );
    args
}

impl Core {
    pub fn films(&self) -> Result<Films> {
        let folders = self.folders_of(false)?;
        let mut drives = self.drives()?;
        let films = self.film_places()?.into_iter().map(|(film, _, folder)| {
            let drive = drives.of(&folder).map(|(drive, _)| drive.to_string());
            Film { drive, ..film }
        });
        Ok(Films {
            folders,
            films: films.collect(),
            info: self.film_infos()?,
        })
    }

    /// The folders with films, or those with the owner's own videos ([`crate::videos`]).
    pub(crate) fn folders_of(&self, videos: bool) -> Result<Vec<String>> {
        self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT path FROM film_folders WHERE videos=?1 ORDER BY path")?;
            let folders = statement.query_map([videos], |r| r.get(0))?;
            Ok(folders.collect::<rusqlite::Result<Vec<String>>>()?)
        })
    }

    /// Every film, its size (zero for a DVD, which is many files) and its folder.
    pub(crate) fn film_places(&self) -> Result<Vec<(Film, u64, PathBuf)>> {
        let films = self.places_of(false)?.into_iter();
        Ok(films.map(|p| (p.film, p.bytes, p.folder)).collect())
    }

    pub(crate) fn places_of(&self, videos: bool) -> Result<Vec<Placed>> {
        self.with_db(|db| {
            let mut statement = db.conn.prepare("SELECT id,title,year,season,episode,duration,width,height,hdr,position,watched,path,video,audio,added,size,folder FROM film_items
                WHERE (folder IN (SELECT path FROM film_folders WHERE videos=1))=?1 ORDER BY title COLLATE NOCASE,year,season,episode")?;
            let films = statement
                .query_map([videos], |r| {
                    let (path, video, audio): (String, String, String) =
                        (r.get(11)?, r.get(12)?, r.get(13)?);
                    let height = r.get(7)?;
                    let title: String = r.get(1)?;
                    let (year, episode): (_, Option<u32>) = (r.get(2)?, r.get(4)?);
                    let folder: String = r.get(16)?;
                    let bytes = match dvd::is_title(Path::new(&path)) {
                        true => 0,
                        false => r.get::<_, i64>(15)? as u64,
                    };
                    let film = Film {
                        id: r.get(0)?,
                        info_key: crate::film_info::key(&title, year, episode.is_some()),
                        title,
                        year,
                        season: r.get(3)?,
                        episode,
                        duration: r.get(5)?,
                        width: r.get(6)?,
                        height,
                        hdr: r.get(8)?,
                        position: r.get(9)?,
                        watched: r.get(10)?,
                        added: r.get(14)?,
                        available: dvd::file(Path::new(&path)).is_file(),
                        direct: direct(&path, &video, &audio).is_some(),
                        can_enhance: enhanceable(height),
                        drive: None,
                    };
                    Ok(Placed {
                        film,
                        bytes,
                        folder: folder.into(),
                        path: path.into(),
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(films)
        })
    }

    pub fn films_add_folder(&self, path: &Path) -> Result<Scan> {
        self.add_folder_of(false, path)
    }

    /// Checks a folder before it joins the films or the videos: a file is one or the other.
    pub(crate) fn folder_for(&self, videos: bool, path: &Path) -> Result<PathBuf> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(err("Choose a folder on the Marquee computer"));
        }
        let path = marquee_platform::canonicalize(path)?;
        if path.parent().is_none() {
            return Err(err(
                "Choose the folder that holds your films, not the whole disk",
            ));
        }
        let others = self.folders_of(!videos)?;
        let overlaps =
            |other: &String| path.starts_with(other) || Path::new(other).starts_with(&path);
        if let Some(other) = others.iter().find(|other| overlaps(other)) {
            let place = if videos { "Films" } else { "Videos" };
            return Err(err(&format!(
                "{other} is already in {place}. Remove it there first, or choose another folder"
            )));
        }
        Ok(path)
    }

    pub(crate) fn add_folder_of(&self, videos: bool, path: &Path) -> Result<Scan> {
        let path = self.folder_for(videos, path)?;
        let text = path
            .to_str()
            .ok_or_else(|| err("This folder's name is not readable text"))?;
        self.with_db(|db| {
            db.conn.execute(
                "INSERT OR IGNORE INTO film_folders(path,videos) VALUES(?1,?2)",
                params![text, videos],
            )?;
            Ok(())
        })?;
        self.scan_of(videos)
    }

    /// Forgets the folder and its watch history. The files are not touched.
    pub fn films_remove_folder(&self, path: &str) -> Result<()> {
        self.with_db(|db| {
            let transaction = db.conn.unchecked_transaction()?;
            db.conn.execute(
                "DELETE FROM video_album_items WHERE video_id IN (SELECT id FROM film_items WHERE folder=?1)",
                [path],
            )?;
            db.conn
                .execute("DELETE FROM film_items WHERE folder=?1", [path])?;
            db.conn
                .execute("DELETE FROM film_folders WHERE path=?1", [path])?;
            transaction.commit()?;
            Ok(())
        })
    }

    /// Folders of transfers still on their way. `None` when that cannot be known.
    fn unfinished_transfers(&self) -> Option<HashSet<PathBuf>> {
        let status: TransferStatus = self.preparation.torrent(Request::Status).ok()?;
        Some(
            status
                .items
                .into_iter()
                .filter(|t| t.kind == "get" && (t.total == 0 || t.downloaded < t.total))
                .map(|t| t.directory)
                .collect(),
        )
    }

    /// Where a film from another device goes: the first folder of the library.
    pub fn film_destination(&self) -> Result<PathBuf> {
        self.with_db(|db| {
            Ok(db
                .conn
                .query_row(
                    "SELECT path FROM film_folders WHERE videos=0 ORDER BY rowid LIMIT 1",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .optional()?)
        })?
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| err("Add a films folder first; received films are kept there"))
    }

    /// The one file of a film. A DVD is many.
    pub fn film_path(&self, id: &str) -> Result<PathBuf> {
        self.film_ready(id)?;
        let path = PathBuf::from(self.film_source(id)?.path);
        if dvd::is_title(&path) {
            return Err(err(
                "This film is on a copied DVD, which cannot be sent yet",
            ));
        }
        Ok(path)
    }

    /// Files that are gone keep their row, and with it their watch history: a
    /// disk that is not connected looks the same as a deleted film.
    pub fn films_scan(&self) -> Result<Scan> {
        self.scan_of(false)
    }

    pub(crate) fn scan_of(&self, videos: bool) -> Result<Scan> {
        self.scan_with(videos, &probe)
    }

    fn scan_with(
        &self,
        videos: bool,
        probe: &(impl Fn(&Path, &Path) -> Option<Probe> + Sync),
    ) -> Result<Scan> {
        let folders = self.folders_of(videos)?;
        let mut known = self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT path,size,modified FROM film_items")?;
            let known = statement
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<HashSet<(String, i64, i64)>>>()?;
            Ok(known)
        })?;
        let paths: HashSet<String> = known.iter().map(|k| k.0.clone()).collect();
        let mut scan = Scan {
            added: 0,
            updated: 0,
            unreadable: 0,
        };
        if folders.is_empty() {
            return Ok(scan);
        }
        let now = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let mut unfinished = None;
        let mut fresh = Vec::new();
        for folder in folders {
            let mut files = Vec::new();
            walk(Path::new(&folder), 0, &mut files);
            files.sort();
            // A folder that is new here holds old and new films, which only their own dates tell apart.
            let first = !paths.iter().any(|p| Path::new(p).starts_with(&folder));
            for file in files {
                let (Some(path), Ok(meta)) = (file.to_str(), dvd::file(&file).metadata()) else {
                    scan.unreadable += 1;
                    continue;
                };
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64);
                let key = (path.to_string(), meta.len() as i64, modified);
                // Folders can overlap; do not read the same file twice.
                if known.contains(&key) {
                    continue;
                }
                if let Some(transfer) = transfer_folder(Path::new(&folder), &file) {
                    let unfinished = unfinished.get_or_insert_with(|| self.unfinished_transfers());
                    if unfinished.as_ref().is_none_or(|u| u.contains(&transfer)) {
                        continue;
                    }
                }
                known.insert(key.clone());
                let added = if first { modified.min(now) } else { now };
                fresh.push((folder.clone(), file, key, added));
            }
        }
        if fresh.is_empty() {
            return Ok(scan);
        }
        let ffprobe = tool(&self.paths.data_dir, "ffprobe")?;
        // Reading a file is mostly waiting for ffprobe and the disk, so several at once;
        // outside the database lock, because a slow disk must not stall the app.
        let workers = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(1, MAX_PROBES)
            .min(fresh.len());
        let next = AtomicUsize::new(0);
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let (send, next, fresh, ffprobe) = (send.clone(), &next, &fresh, &ffprobe);
                scope.spawn(move || {
                    while let Some(item) = fresh.get(next.fetch_add(1, Ordering::Relaxed)) {
                        // The receiver is gone when saving failed; stop reading.
                        if send.send((item, probe(ffprobe, &item.1))).is_err() {
                            return;
                        }
                    }
                });
            }
            drop(send);
            // Whatever is ready is saved together: one disk write instead of one per film.
            while let Ok(first) = receive.recv() {
                let batch: Vec<_> = std::iter::once(first).chain(receive.try_iter()).collect();
                self.with_db(|db| {
                    let save = db.conn.unchecked_transaction()?;
                    for ((folder, file, key, added), probe) in &batch {
                        let Some(probe) = probe else {
                            scan.unreadable += 1;
                            continue;
                        };
                        let name = match dvd::place(Path::new(folder), file) {
                            Some(place) => on_disc(place),
                            // Not a release: its name says nothing about a year or episode.
                            None if videos => Name {
                                title: stem(file),
                                ..Name::default()
                            },
                            None => name(file.strip_prefix(folder).unwrap_or(file)),
                        };
                        // The folder may have been forgotten while ffprobe ran. Guard
                        // both the insert and the conflict update in the write itself.
                        let written = save.prepare_cached(
                            "INSERT INTO film_items(id,path,folder,title,year,season,episode,size,modified,duration,width,height,video,audio,hdr,added)
                             SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16
                             WHERE EXISTS (SELECT 1 FROM film_folders WHERE path=?3)
                             ON CONFLICT(path) DO UPDATE SET size=?8,modified=?9,duration=?10,width=?11,height=?12,video=?13,audio=?14,hdr=?15",
                        )?
                        .execute(params![Uuid::new_v4().to_string(), key.0, folder, name.title, name.year, name.season, name.episode, key.1, key.2, probe.duration, probe.width, probe.height, probe.video, probe.audio, probe.hdr, added])?;
                        if written == 0 {
                            continue;
                        }
                        if paths.contains(&key.0) {
                            scan.updated += 1;
                        } else {
                            scan.added += 1;
                        }
                    }
                    save.commit()?;
                    Ok(())
                })?;
            }
            Ok::<_, AppError>(())
        })?;
        Ok(scan)
    }

    pub fn films_position(&self, id: &str, position: f64) -> Result<()> {
        if !position.is_finite() || !(0.0..=604_800.0).contains(&position) {
            return Err(err("Invalid playback position"));
        }
        self.with_db(|db| {
            // At the credits: watched, and the next play starts from the beginning.
            db.conn.execute(
                "UPDATE film_items SET
                    watched=CASE WHEN duration>0 AND ?2>=duration*?3 THEN 1 ELSE watched END,
                    position=CASE WHEN duration>0 AND ?2>=duration*?3 THEN 0 ELSE ?2 END WHERE id=?1",
                params![id, position, WATCHED_AT],
            )?;
            Ok(())
        })
    }

    pub fn films_watched(&self, id: &str, watched: bool) -> Result<()> {
        self.with_db(|db| {
            db.conn.execute(
                "UPDATE film_items SET watched=?2,position=0 WHERE id=?1",
                params![id, watched],
            )?;
            Ok(())
        })
    }

    pub(crate) fn film_source(&self, id: &str) -> Result<Source> {
        self.with_db(|db| {
            db.conn
                .query_row(
                    "SELECT path,video,audio,width,height,hdr,duration FROM film_items WHERE id=?1",
                    [id],
                    |r| {
                        Ok(Source {
                            path: r.get(0)?,
                            video: r.get(1)?,
                            audio: r.get(2)?,
                            width: r.get(3)?,
                            height: r.get(4)?,
                            hdr: r.get(5)?,
                            duration: r.get(6)?,
                            sound: None,
                            burn: None,
                        })
                    },
                )
                .map_err(|_| err("This film is no longer in the library"))
        })
    }

    /// The film's own file. A browser asks only for one it can play ([`Film::direct`]);
    /// a TV or phone tries every file, because it decodes far more by itself.
    pub fn film_open(&self, id: &str) -> Result<(File, &'static str)> {
        let source = self.film_source(id)?;
        let mime = direct(&source.path, &source.video, &source.audio)
            .unwrap_or("application/octet-stream");
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(marquee_platform::O_NOFOLLOW | marquee_platform::O_NONBLOCK)
            .open(&source.path)?;
        if !file.metadata()?.is_file() {
            return Err(err("This film is no longer a file"));
        }
        Ok((file, mime))
    }

    /// Checks that a film can be played before a player is pointed at it.
    pub fn film_ready(&self, id: &str) -> Result<()> {
        if dvd::file(Path::new(&self.film_source(id)?.path)).is_file() {
            Ok(())
        } else {
            Err(err("The file is missing. Connect its disk or scan again."))
        }
    }

    pub fn film_convert(&self, id: &str, playback: Playback) -> Result<Conversion> {
        let Playback { start, enhance, .. } = playback;
        self.film_ready(id)?;
        let mut source = self.film_source(id)?;
        if !start.is_finite() || start < 0.0 || (source.duration > 0.0 && start > source.duration) {
            return Err(err("Invalid start position"));
        }
        if playback.sound.is_some() || playback.burn.is_some() {
            let tracks = self.film_tracks(id)?;
            if let Some(sound) = playback.sound {
                let track = tracks
                    .audio
                    .into_iter()
                    .find(|t| t.id == sound)
                    .ok_or_else(|| err("This film has no such sound"))?;
                source.audio = track.codec;
                source.sound = Some(sound);
            }
            if let Some(burn) = playback.burn {
                let track = tracks
                    .subtitles
                    .into_iter()
                    .find(|t| t.id == burn && t.picture)
                    .ok_or_else(|| err("This film has no such subtitles"))?;
                source.burn = Some(Burn::new(Path::new(&source.path), &track)?);
            }
        }
        let shader = if enhance && enhanceable(source.height) {
            let path = self.paths.data_dir.join("shaders/ArtCNN_C4F16.glsl");
            if fs::read_to_string(&path).ok().as_deref() != Some(UPSCALER) {
                fs::create_dir_all(path.parent().unwrap_or(&self.paths.data_dir))?;
                fs::write(&path, UPSCALER)?;
            }
            Some(path)
        } else {
            None
        };
        let ffmpeg = tool(&self.paths.data_dir, "ffmpeg")?;
        let mut conversion = None;
        for encoder in encoders() {
            let args = arguments(&source, start, shader.as_deref(), encoder);
            conversion = Conversion::start(Command::new(&ffmpeg).args(args))?;
            if conversion.is_some() {
                break;
            }
        }
        conversion.ok_or_else(|| {
            err(&format!(
                "ffmpeg cannot convert this film ({} video, {} audio)",
                source.video, source.audio
            ))
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn named(path: &str) -> (String, Option<u32>, Option<u32>, Option<u32>) {
        let n = name(Path::new(path));
        (n.title, n.year, n.season, n.episode)
    }

    #[test]
    fn names_give_title_year_and_episode() {
        let film = |t: &str, y| (t.to_string(), y, None, None);
        assert_eq!(
            named("The.Matrix.1999.1080p.BluRay.x264.mkv"),
            film("The Matrix", Some(1999))
        );
        assert_eq!(
            named("Blade Runner 2049 (2017).mkv"),
            film("Blade Runner 2049", Some(2017))
        );
        assert_eq!(
            named("1917 (2019)/1917 (2019).mkv"),
            film("1917", Some(2019))
        );
        assert_eq!(named("2012.mkv"), film("2012", None));
        assert_eq!(named("Home video.mp4"), film("Home video", None));
        let show = |t: &str, y, s, e| (t.to_string(), y, Some(s), Some(e));
        assert_eq!(
            named("Mr. Robot S02E10 1080p.mkv"),
            show("Mr. Robot", None, 2, 10)
        );
        assert_eq!(
            named("Firefly (2002)/Season 1/S01E03.mkv"),
            show("Firefly", Some(2002), 1, 3)
        );
        assert_eq!(named("Show - 1x02 - Pilot.avi"), show("Show", None, 1, 2));
        assert_eq!(named("Show.S01E01E02.mkv"), show("Show", None, 1, 1));
        // A resolution is not an episode.
        assert_eq!(named("Clip 1920x1080.mp4").2, None);
    }

    #[test]
    fn probe_skips_cover_art_and_reads_hdr() {
        let json = br#"{"format":{"duration":"12.5"},"streams":[
            {"codec_type":"video","codec_name":"mjpeg","width":600,"height":900,"disposition":{"attached_pic":1}},
            {"codec_type":"video","codec_name":"hevc","width":3840,"height":2160,"color_transfer":"smpte2084","disposition":{"attached_pic":0}},
            {"codec_type":"audio","codec_name":"eac3"},{"codec_type":"audio","codec_name":"aac"}]}"#;
        let probe = parse_probe(json).unwrap();
        assert_eq!(
            (probe.video.as_str(), probe.audio.as_str(), probe.hdr),
            ("hevc", "eac3", true)
        );
        assert_eq!((probe.duration, probe.height), (12.5, 2160));
        assert!(parse_probe(
            br#"{"format":{},"streams":[{"codec_type":"audio","codec_name":"mp3"}]}"#
        )
        .is_none());
    }

    #[test]
    fn a_transfer_is_known_by_its_mark() {
        let folder = tempfile::tempdir().unwrap();
        let hash = "a".repeat(40);
        let file = folder.path().join(&hash).join("Film.mkv");
        assert_eq!(transfer_folder(folder.path(), &file), None);
        fs::write(folder.path().join(format!(".marquee-transfer-{hash}")), "").unwrap();
        assert_eq!(
            transfer_folder(folder.path(), &file),
            Some(folder.path().join(&hash))
        );
        let plain = folder.path().join("Film.mkv");
        assert_eq!(transfer_folder(folder.path(), &plain), None);
        // The folder is not the name of a show.
        let episode = Path::new(&hash).join("S01E02.mkv");
        assert_eq!(name(&episode).title, "S01E02");
    }

    #[test]
    fn only_what_must_change_is_converted() {
        let source = |video: &str, audio: &str, hdr| Source {
            path: "/films/a:b.mkv".into(),
            video: video.into(),
            audio: audio.into(),
            width: 1920,
            height: 1080,
            hdr,
            duration: 100.0,
            sound: None,
            burn: None,
        };
        let from = |s: &Source, start: f64, shader: Option<&Path>| {
            arguments(s, start, shader, Encoder::Nvidia)
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let line = |s: &Source, shader: Option<&Path>| from(s, 0.0, shader);
        let copy = line(&source("h264", "ac3", false), None);
        assert!(
            copy.contains("-c:v copy")
                && copy.contains("-c:a aac")
                && copy.contains("-i file:/films/a:b.mkv")
        );
        assert!(!copy.contains("vulkan") && !copy.contains("cuda"));
        // A copy cannot start between key frames, so a seek converts.
        let seek = from(&source("h264", "aac", false), 5.0, None);
        assert!(seek.contains("-hwaccel cuda") && seek.contains("h264_nvenc"));
        assert!(seek.contains("-c:a aac"));
        assert!(line(&source("hevc", "aac", false), None).contains("h264_nvenc"));
        assert!(line(&source("hevc", "aac", true), None).contains("color_trc=bt709"));
        let enhanced = line(&source("h264", "aac", false), Some(Path::new("/d/s.glsl")));
        assert!(enhanced.contains("h=2160") && enhanced.contains("custom_shader_path='/d/s.glsl'"));
        // Picture subtitles made for 16:9 keep their place under a wider film.
        let mut wide = source("h264", "aac", false);
        wide.height = 800;
        wide.burn = Some(Burn {
            file: None,
            stream: 3,
            canvas: Some((1920, 1080)),
        });
        let burnt = line(&wide, None);
        assert!(burnt.contains(
            "[0:v:0]pad=1920:1080:(ow-iw)/2:(oh-ih)/2[v];[0:3]scale=1920:1080[s];[v][s]overlay"
        ));
        assert!(burnt.contains("-map [o] -map 0:a:0?") && burnt.contains("h264_nvenc"));
        // The other encoders change how a film is converted, never the format that comes out.
        let by = |encoder| {
            arguments(&source("hevc", "aac", false), 0.0, None, encoder)
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let amd = by(Encoder::Amd);
        assert!(amd.contains("-hwaccel d3d11va") && amd.contains("-c:v h264_amf"));
        let processor = by(Encoder::Processor);
        assert!(!processor.contains("-hwaccel") && processor.contains("-c:v libx264"));
        for line in [amd, processor] {
            assert!(line.contains("-pix_fmt yuv420p") && line.contains("-g 48"));
        }
        assert!(!encoders().is_empty());
        assert_eq!(direct("/a.mp4", "h264", "aac"), Some("video/mp4"));
        assert_eq!(direct("/a.mkv", "h264", "aac"), None);
        assert_eq!(direct("/a.mp4", "hevc", "aac"), None);
    }

    /// This computer's own ffmpeg stands in for the download.
    pub(crate) fn own_ffmpeg(data: &Path) {
        let managed = data.join("film-tools").join(FFMPEG);
        fs::create_dir_all(&managed).unwrap();
        for name in ["ffmpeg", "ffprobe"] {
            let own = crate::runners::which(name).unwrap();
            let managed = managed.join(marquee_platform::program_name(name));
            // Windows needs a special right for links to files, but not for a second name.
            #[cfg(windows)]
            fs::hard_link(&own, &managed)
                .or_else(|_| fs::copy(own, managed).map(|_| ()))
                .unwrap();
            #[cfg(unix)]
            marquee_platform::symlink(own, managed).unwrap();
        }
    }

    fn at(start: f64) -> Playback {
        Playback {
            start,
            ..Default::default()
        }
    }

    #[test]
    fn films_from_before_get_their_own_date() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE film_items(id TEXT,modified INTEGER); INSERT INTO film_items VALUES('a',7);").unwrap();
        for _ in 0..2 {
            ensure_tables(&db).unwrap();
            let added: i64 = db
                .query_row("SELECT added FROM film_items", [], |r| r.get(0))
                .unwrap();
            assert_eq!(added, 7);
        }
    }

    #[test]
    fn forgetting_a_folder_during_a_probe_discards_the_result() {
        let data = tempfile::tempdir().unwrap();
        fs::create_dir_all(data.path().join("film-tools").join(FFMPEG)).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(data.path().to_path_buf()), false).unwrap();
        let path = marquee_platform::canonicalize(folder.path()).unwrap();
        core.films_add_folder(&path).unwrap();
        fs::write(path.join("Late.mp4"), b"film").unwrap();
        let scan = core
            .scan_with(false, &|_, _| {
                core.films_remove_folder(path.to_str().unwrap()).unwrap();
                Some(Probe::default())
            })
            .unwrap();
        assert_eq!((scan.added, scan.updated, scan.unreadable), (0, 0, 0));
        let library = core.films().unwrap();
        assert!(library.folders.is_empty() && library.films.is_empty());
    }

    #[test]
    fn a_copied_dvd_is_listed_read_and_converted() {
        if crate::runners::which("ffmpeg").is_none() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let data = tempfile::tempdir().unwrap();
        own_ffmpeg(data.path());
        let films = tempfile::tempdir().unwrap();
        // The quote and the bar mean something to ffmpeg's lists.
        let folder = films.path().join("Moon's Lessons/DISC 2/VIDEO_TS");
        fs::create_dir_all(&folder).unwrap();
        let whole = data.path().join("whole.vob");
        let made = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=720x480:d=62:r=30",
            ])
            .args(["-f", "lavfi", "-i", "sine=d=62:r=48000"])
            .args([
                "-c:v",
                "mpeg2video",
                "-aspect",
                "16:9",
                "-g",
                "15",
                "-c:a",
                "ac3",
            ])
            .args(["-f", "vob"])
            .arg(&whole)
            .status()
            .unwrap();
        assert!(made.success());
        // One title that goes on from one file to the next.
        let bytes = fs::read(&whole).unwrap();
        let sectors = bytes.len() / 2048;
        let (one, two) = bytes.split_at(sectors / 2 * 2048);
        fs::write(folder.join("VTS_01_1.VOB"), one).unwrap();
        fs::write(folder.join("VTS_01_2.VOB"), two).unwrap();
        fs::write(folder.join("VTS_01_0.VOB"), b"menu").unwrap();
        let mut ifo = crate::dvd::tests::ifo(&[&[(0, sectors as u32 - 1, 1, 1)]]);
        ifo[0x200] = 0x4c;
        fs::write(folder.join("VTS_01_0.IFO"), ifo).unwrap();
        let core = Core::open_isolated(Some(data.path().join("library")), true).unwrap();
        core.films_add_folder(films.path()).unwrap();
        let library = core.films().unwrap();
        assert_eq!(library.films.len(), 1);
        let film = &library.films[0];
        assert_eq!(film.title, "Moon's Lessons");
        assert_eq!((film.season, film.episode), (Some(2), Some(1)));
        assert!((film.duration - 60.0).abs() < 3.0, "{}", film.duration);
        let source = core.film_source(&film.id).unwrap();
        assert_eq!((source.width, source.height), (854, 480));
        assert_eq!(core.film_tracks(&film.id).unwrap().audio.len(), 1);
        assert!(core
            .film_previews(&film.id, 0)
            .unwrap()
            .starts_with(b"\xff\xd8"));
        // It has no one file to hand out.
        assert!(core.film_path(&film.id).is_err() && core.film_open(&film.id).is_err());
        // A second scan finds nothing new, and a disc that is away keeps its place.
        assert_eq!(core.films_scan().unwrap().added, 0);
        fs::rename(
            films.path().join("Moon's Lessons"),
            data.path().join("away"),
        )
        .unwrap();
        assert!(core.film_ready(&film.id).is_err());
    }

    #[test]
    fn folders_scan_in_place_and_remember_progress() {
        if crate::runners::which("ffmpeg").is_none() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let data = tempfile::tempdir().unwrap();
        own_ffmpeg(data.path());
        let films = tempfile::tempdir().unwrap();
        let file = films.path().join("Small Film (2001).mkv");
        let made = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=320x180:d=4:r=24",
                "-f",
                "lavfi",
                "-i",
                "sine=d=4",
                "-c:v",
                "mpeg4",
                "-c:a",
                "ac3",
            ])
            .arg(&file)
            .status()
            .unwrap();
        assert!(made.success());
        marquee_platform::plant_link(&file, films.path().join("Link (2002).mkv"));
        let old = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let core = Core::open_isolated(Some(data.path().to_path_buf()), false).unwrap();
        let scan = core.films_add_folder(films.path()).unwrap();
        assert_eq!(
            scan,
            Scan {
                added: 1,
                updated: 0,
                unreadable: 0
            }
        );
        assert_eq!(
            core.films_scan().unwrap(),
            Scan {
                added: 0,
                updated: 0,
                unreadable: 0
            }
        );
        let film = &core.films().unwrap().films[0];
        assert_eq!(
            (film.title.as_str(), film.year, film.direct, film.available),
            ("Small Film", Some(2001), false, true)
        );
        assert!((film.duration - 4.0).abs() < 0.2);
        // A new folder's films keep their own dates; one that comes later is new today.
        assert_eq!(film.added, 1_000_000_000);
        let later = films.path().join("Later Film (1990).mkv");
        fs::copy(&file, &later).unwrap();
        File::options()
            .write(true)
            .open(&later)
            .unwrap()
            .set_modified(old)
            .unwrap();
        core.films_scan().unwrap();
        let both = core.films().unwrap().films;
        assert!(both
            .iter()
            .any(|f| f.title == "Later Film" && f.added > 1_700_000_000));
        fs::remove_file(&later).unwrap();
        core.with_db(|db| {
            Ok(db
                .conn
                .execute("DELETE FROM film_items WHERE title='Later Film'", [])?)
        })
        .unwrap();

        core.films_position(&film.id, 2.0).unwrap();
        let state = || {
            let f = core.films().unwrap().films.remove(0);
            (f.position, f.watched)
        };
        assert_eq!(state(), (2.0, false));
        core.films_position(&film.id, 3.9).unwrap();
        assert_eq!(state(), (0.0, true));

        // A device may get the file although a browser cannot play it.
        assert_eq!(
            core.film_open(&film.id).unwrap().1,
            "application/octet-stream"
        );
        assert!(core.film_convert(&film.id, at(99.0)).is_err());
        let mut head = [0u8; 12];
        core.film_convert(&film.id, at(1.0))
            .unwrap()
            .read_exact(&mut head)
            .unwrap();
        assert_eq!(&head[4..8], b"ftyp");

        // Subtitles beside the film; another film's are not picked up.
        let srt = "1\n00:00:00,000 --> 00:00:00,400\nHello there\n\n\
                   2\n00:00:01,000 --> 00:00:03,000\nAnd again\n";
        fs::write(films.path().join("Small Film (2001).en.srt"), srt).unwrap();
        fs::write(films.path().join("Small Film (2001) II.srt"), srt).unwrap();
        let tracks = core.film_tracks(&film.id).unwrap();
        assert_eq!((tracks.audio.len(), tracks.subtitles.len()), (1, 1));
        assert_eq!(tracks.subtitles[0].language, "en");
        let mut text = String::new();
        core.film_subtitles(&film.id, crate::film_tracks::BESIDE, 0.0)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(text.starts_with("WEBVTT") && text.contains("Hello there"));
        // From later on: earlier lines are gone and the rest keep their distance.
        text.clear();
        core.film_subtitles(&film.id, crate::film_tracks::BESIDE, 0.75)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(!text.contains("Hello there"), "{text}");
        assert!(
            text.contains("00:00.250 --> 00:02.250\nAnd again"),
            "{text}"
        );
        assert!(core.film_subtitles(&film.id, 7, 0.0).is_err());
        assert!(core
            .film_convert(
                &film.id,
                Playback {
                    sound: Some(9),
                    ..Default::default()
                }
            )
            .is_err());

        fs::remove_file(&file).unwrap();
        core.films_scan().unwrap();
        assert!(!core.films().unwrap().films[0].available);
        assert!(core.film_ready(&film.id).is_err());
        core.films_remove_folder(&core.films().unwrap().folders[0])
            .unwrap();
        assert!(core.films().unwrap().films.is_empty());
    }
}
