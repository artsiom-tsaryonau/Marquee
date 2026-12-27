//! Films on a DVD that was copied as a folder (`VIDEO_TS`).
//!
//! The disc's `.IFO` files say which parts of the `.VOB` files make up a title. ffmpeg
//! gets those parts as one list, so a title plays, seeks and converts like a file.
//! A title is stored as the path of its `.IFO` file, `#` and its number in there.
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const SECTOR: u64 = 2048;
/// Shorter titles are menus, trailers and warnings.
const SHORTEST: f64 = 600.0;
const MAX_IFO: u64 = 4 * 1024 * 1024;

pub(crate) fn is_disc(folder: &Path) -> bool {
    folder
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("VIDEO_TS"))
}

/// The `.IFO` file and title number of a stored path; `None` for an ordinary film.
fn split(path: &Path) -> Option<(PathBuf, usize)> {
    let (file, number) = path.to_str()?.rsplit_once('#')?;
    file.to_ascii_uppercase()
        .ends_with("_0.IFO")
        .then_some((PathBuf::from(file), number.parse().ok()?))
}

/// The file whose presence and date stand for this film.
pub(crate) fn file(path: &Path) -> PathBuf {
    split(path).map_or_else(|| path.to_path_buf(), |(ifo, _)| ifo)
}

pub(crate) fn is_title(path: &Path) -> bool {
    split(path).is_some()
}

/// Bytes of an `.IFO` file; reading past its end gives nothing instead of a crash.
struct Ifo(Vec<u8>);

impl Ifo {
    fn open(path: &Path) -> Option<Self> {
        if fs::metadata(path).ok()?.len() > MAX_IFO {
            return None;
        }
        let bytes = fs::read(path).ok()?;
        bytes.starts_with(b"DVDVIDEO-VTS").then_some(Self(bytes))
    }
    fn byte(&self, at: usize) -> Option<u8> {
        self.0.get(at).copied()
    }
    fn short(&self, at: usize) -> Option<usize> {
        Some(usize::from(self.byte(at)?) << 8 | usize::from(self.byte(at + 1)?))
    }
    fn long(&self, at: usize) -> Option<usize> {
        Some(self.short(at)? << 16 | self.short(at + 2)?)
    }
    /// Hours, minutes, seconds and frames, each as two decimal digits.
    fn seconds(&self, at: usize) -> Option<f64> {
        let digits = |b: u8| f64::from((b >> 4) * 10 + (b & 15));
        let frames = self.byte(at + 3)?;
        let rate = if frames >> 6 == 1 { 25.0 } else { 30.0 };
        Some(
            digits(self.byte(at)?) * 3600.0
                + digits(self.byte(at + 1)?) * 60.0
                + digits(self.byte(at + 2)?)
                + digits(frames & 0x3f) / rate,
        )
    }
    fn language(&self, at: usize) -> Option<String> {
        let letters = [self.byte(at)?, self.byte(at + 1)?];
        letters
            .iter()
            .all(u8::is_ascii_alphabetic)
            .then(|| String::from_utf8_lossy(&letters).to_lowercase())
    }
    fn chains(&self) -> Option<usize> {
        Some(self.long(0xCC)? * SECTOR as usize)
    }
}

/// Neighbouring sectors that play without a jump in time.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    first: u64,
    last: u64,
    seconds: f64,
    vob: usize,
}

#[derive(Debug, PartialEq)]
struct Title {
    /// ffmpeg's number and the language of each sound, and of each subtitle.
    sounds: Vec<(usize, Option<String>)>,
    subtitles: Vec<(usize, Option<String>)>,
    /// The colours that the disc gives its subtitles.
    palette: String,
    parts: Vec<Part>,
}

impl Title {
    fn read(ifo: &Ifo, number: usize) -> Option<Self> {
        let chains = ifo.chains()?;
        if number == 0 || number > ifo.short(chains)? {
            return None;
        }
        let entry = chains + 8 + (number - 1) * 8;
        // Only entries: the rest is reached from inside another title.
        if ifo.byte(entry)? & 0x80 == 0 {
            return None;
        }
        let at = chains + ifo.long(entry + 4)?;
        let count = usize::from(ifo.byte(at + 3)?);
        let (cells, places) = (at + ifo.short(at + 0xE8)?, at + ifo.short(at + 0xEA)?);
        let mut parts: Vec<Part> = Vec::new();
        for i in 0..count {
            let cell = cells + i * 24;
            let kind = ifo.byte(cell)?;
            // The same scene from another camera.
            if kind >> 4 & 3 == 1 && kind >> 6 > 1 {
                continue;
            }
            let part = Part {
                seconds: ifo.seconds(cell + 4)?,
                first: ifo.long(cell + 8)? as u64,
                last: ifo.long(cell + 20)? as u64,
                vob: ifo.short(places + i * 4)?,
            };
            if part.last < part.first {
                return None;
            }
            match parts.last_mut() {
                Some(before) if before.vob == part.vob && before.last + 1 == part.first => {
                    before.last = part.last;
                    before.seconds += part.seconds;
                }
                _ => parts.push(part),
            }
        }
        // Moments of black between chapters have no sound, which upsets the rest.
        parts.retain(|p| p.seconds >= 1.0);
        let mut sounds = Vec::new();
        for i in 0..ifo.short(0x202)?.min(8) {
            let control = ifo.byte(at + 0x0C + i * 2)?;
            let base = match ifo.byte(0x204 + i * 8)? >> 5 {
                0 => 0x80,
                2 | 3 => 0x1C0,
                4 => 0xA0,
                6 => 0x88,
                _ => continue,
            };
            if control & 0x80 != 0 {
                let language = ifo.language(0x206 + i * 8);
                sounds.push((base + usize::from(control & 7), language));
            }
        }
        let mut subtitles = Vec::new();
        for i in 0..ifo.short(0x254)?.min(32) {
            let control = ifo.byte(at + 0x1C + i * 4)?;
            if control & 0x80 != 0 {
                let language = ifo.language(0x258 + i * 6);
                subtitles.push((0x20 + usize::from(control & 31), language));
            }
        }
        let colours: Option<Vec<String>> = (0..16)
            .map(|i| {
                let colour = at + 0xA4 + i * 4;
                let [y, r, b] = [1, 2, 3].map(|n| ifo.byte(colour + n).map(f64::from));
                let (y, r, b) = (1.164 * (y? - 16.0), r? - 128.0, b? - 128.0);
                let part = |v: f64| v.clamp(0.0, 255.0) as u8;
                Some(format!(
                    "{:02x}{:02x}{:02x}",
                    part(y + 1.596 * r),
                    part(y - 0.813 * r - 0.391 * b),
                    part(y + 2.018 * b)
                ))
            })
            .collect();
        (!parts.is_empty()).then_some(Self {
            sounds,
            subtitles,
            palette: colours?.join(", "),
            parts,
        })
    }

    fn seconds(&self) -> f64 {
        self.parts.iter().map(|p| p.seconds).sum()
    }

    fn holds(&self, other: &Self) -> bool {
        other.parts.iter().all(|o| {
            self.parts
                .iter()
                .any(|p| p.first <= o.first && o.last <= p.last)
        })
    }

    /// The list for ffmpeg. `files` are the `.VOB` files and their sizes: together they
    /// are one row of sectors.
    fn list(&self, files: &[(PathBuf, u64)]) -> Option<String> {
        let mut list = String::from("ffconcat version 1.0\nstream\nexact_stream_id 0x1e0\n");
        for (streams, codec) in [(&self.sounds, ""), (&self.subtitles, "dvd_subtitle")] {
            for (id, language) in streams {
                list += &format!("stream\nexact_stream_id {id:#x}\n");
                if !codec.is_empty() {
                    let extra = format!("palette: {}\n", self.palette);
                    let extra: String = extra.bytes().map(|b| format!("{b:02x}")).collect();
                    list += &format!("stream_codec {codec}\nstream_extradata {extra}\n");
                }
                if let Some(language) = language {
                    list += &format!("stream_meta language {language}\n");
                }
            }
        }
        for part in &self.parts {
            let (from, to) = (part.first * SECTOR, (part.last + 1) * SECTOR);
            let (mut start, mut pieces) = (0, Vec::new());
            for (file, size) in files {
                let end = start + size;
                if start < to && from < end {
                    // `|` parts the pieces, and nothing can quote it.
                    let name = file.to_str().filter(|n| !n.contains(['|', '\r', '\n']))?;
                    let name = if cfg!(windows) {
                        name.replace('\\', "/")
                    } else {
                        name.to_owned()
                    };
                    pieces.push(format!(
                        "subfile,,start,{},end,{},,:{name}",
                        from.max(start) - start,
                        to.min(end) - start
                    ));
                }
                start = end;
            }
            if pieces.is_empty() {
                return None;
            }
            let pieces = pieces.join("|").replace('\'', "'\\''");
            list += &format!("file 'concat:{pieces}'\nduration {:.3}\n", part.seconds);
        }
        Some(list)
    }
}

/// The disc's `.IFO` files with films, by number.
fn sets(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            let name = name.to_ascii_uppercase();
            name.starts_with("VTS_") && name.ends_with("_0.IFO") && name.len() == 12
        })
        .collect();
    files.sort();
    files
}

/// The films on a disc, as paths to store.
pub(crate) fn titles(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(PathBuf, Title)> = Vec::new();
    for file in sets(folder) {
        let Some(ifo) = Ifo::open(&file) else {
            continue;
        };
        let count = ifo.chains().and_then(|at| ifo.short(at)).unwrap_or(0);
        let mut here: Vec<(usize, Title)> = Vec::new();
        for number in 1..=count.min(99) {
            let Some(title) = Title::read(&ifo, number) else {
                continue;
            };
            if !here.iter().any(|(_, known)| known.parts == title.parts) {
                here.push((number, title));
            }
        }
        // "Play all" is only the others in a row.
        let all = here.iter().position(|(n, title)| {
            let inside = here
                .iter()
                .filter(|(m, t)| m != n && t.seconds() >= SHORTEST && title.holds(t));
            inside.clone().count() > 1
                && inside.map(|(_, t)| t.seconds()).sum::<f64>() > title.seconds() * 0.9
        });
        if let Some(all) = all {
            here.remove(all);
        }
        for (number, title) in here {
            let mut path = file.clone().into_os_string();
            path.push(format!("#{number}"));
            found.push((path.into(), title));
        }
    }
    if found.iter().any(|(_, t)| t.seconds() >= SHORTEST) {
        found.retain(|(_, t)| t.seconds() >= SHORTEST);
    } else {
        found.sort_by(|a, b| b.1.seconds().total_cmp(&a.1.seconds()));
        found.truncate(1);
        found.retain(|(_, t)| t.seconds() >= 60.0);
    }
    found.into_iter().map(|(path, _)| path).collect()
}

/// What the folders say: the name, the disc's number, and which of its films this is.
pub(crate) struct Place {
    pub name: String,
    pub disc: Option<u32>,
    pub number: u32,
    pub of: usize,
}

/// `INSANITY_DISC2` is `INSANITY` and 2.
fn numbered(name: &str) -> Option<(&str, u32)> {
    let digits = name.trim_end_matches([')', ']', ' ']);
    let word = digits.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = digits[word.len()..].parse().ok()?;
    let word = word.trim_end_matches([' ', '_', '-', '.', '#']);
    let lower = word.to_ascii_lowercase();
    let mark = ["disc", "disk", "dvd", "cd"]
        .iter()
        .find(|mark| lower.ends_with(*mark))?;
    let name = &word[..word.len() - mark.len()];
    Some((
        name.trim_end_matches([' ', '_', '-', '.', '(', '[']),
        number,
    ))
}

pub(crate) fn place(library: &Path, path: &Path) -> Option<Place> {
    let (ifo, _) = split(path)?;
    let folder = ifo.parent()?;
    let all = titles(folder);
    let number = all.iter().position(|p| p == path)? as u32 + 1;
    let above = |folder: &Path| {
        let parent = folder.parent()?;
        let name = parent.file_name()?.to_string_lossy().into_owned();
        (parent != library).then(|| (parent.to_path_buf(), name))
    };
    let (disc_folder, name) =
        above(folder).or_else(|| Some((library.into(), folder_name(library)?)))?;
    let (name, disc) = match numbered(&name) {
        Some((own, disc)) => match above(&disc_folder) {
            Some((_, parent)) => (parent, Some(disc)),
            None => (own.to_string(), Some(disc)),
        },
        None => (name, None),
    };
    Some(Place {
        name,
        disc,
        number,
        of: all.len(),
    })
}

/// How wide the picture is once its pixels are square.
pub(crate) fn width(path: &Path, height: u32) -> u32 {
    let wide = split(path)
        .and_then(|(file, _)| Ifo::open(&file)?.byte(0x200))
        .is_none_or(|attributes| attributes >> 2 & 3 == 3);
    let (part, whole) = if wide { (16, 9) } else { (4, 3) };
    crate::films::even(height, part, whole)
}

fn folder_name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

/// What ffmpeg and ffprobe take as their input for this title.
pub(crate) fn input(path: &Path) -> Option<Vec<OsString>> {
    use base64::Engine;
    let (file, number) = split(path)?;
    let title = Title::read(&Ifo::open(&file)?, number)?;
    let stem = file.file_name()?.to_str()?;
    let stem = stem[..stem.len() - 5].to_ascii_uppercase();
    let mut files: Vec<(PathBuf, u64)> = fs::read_dir(file.parent()?)
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_uppercase();
            name.starts_with(&stem) && name.ends_with(".VOB") && !name.ends_with("_0.VOB")
        })
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.len())))
        .collect();
    files.sort();
    let list = base64::engine::general_purpose::STANDARD.encode(title.list(&files)?);
    let mut args: Vec<OsString> = ["-protocol_whitelist", "file,pipe,data,concat,subfile"]
        .iter()
        .chain(&["-f", "concat", "-safe", "0", "-i"])
        .map(Into::into)
        .collect();
    args.push(format!("data:text/plain;base64,{list}").into());
    Some(args)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An `.IFO` file whose titles are lists of (first, last, minutes, vob).
    pub(crate) fn ifo(titles: &[&[(u32, u32, u8, u16)]]) -> Vec<u8> {
        let mut b = vec![0u8; 2048];
        b[..12].copy_from_slice(b"DVDVIDEO-VTS");
        b[0xCF] = 1;
        b[0x203] = 1;
        b[0x206..0x208].copy_from_slice(b"en");
        let mut chains = vec![0u8; 8 + titles.len() * 8];
        chains[1] = titles.len() as u8;
        for (i, cells) in titles.iter().enumerate() {
            let at = chains.len() as u32;
            chains[8 + i * 8] = 0x81 + i as u8;
            chains[12 + i * 8..16 + i * 8].copy_from_slice(&at.to_be_bytes());
            let mut chain = vec![0u8; 0xEC];
            chain[3] = cells.len() as u8;
            chain[0x0C] = 0x80;
            chain[0xE9] = 0xEC;
            chain[0xEA..0xEC].copy_from_slice(&(0xEC + cells.len() as u16 * 24).to_be_bytes());
            for (first, last, minutes, _) in *cells {
                let mut cell = [0u8; 24];
                cell[5] = minutes / 10 * 16 + minutes % 10;
                cell[8..12].copy_from_slice(&first.to_be_bytes());
                cell[20..24].copy_from_slice(&last.to_be_bytes());
                chain.extend(cell);
            }
            for (.., vob) in *cells {
                chain.extend(vob.to_be_bytes());
                chain.extend([0, 1]);
            }
            chains.extend(chain);
        }
        b.extend(chains);
        b
    }

    #[test]
    fn a_title_is_the_right_parts_of_the_right_files() {
        let title = Title::read(
            &Ifo(ifo(&[&[
                (0, 4, 1, 1),
                (5, 9, 2, 1),
                (12, 13, 3, 1),
                (0, 0, 0, 2),
            ]])),
            1,
        )
        .unwrap();
        // Neighbours are one part; a gap starts another; a moment of black is left out.
        let parts: Vec<_> = title
            .parts
            .iter()
            .map(|p| (p.first, p.last, p.seconds))
            .collect();
        assert_eq!(parts, [(0, 9, 180.0), (12, 13, 180.0)]);
        let list = title
            .list(&[
                ("a.VOB".into(), 8 * SECTOR),
                ("it's b.VOB".into(), 6 * SECTOR),
            ])
            .unwrap();
        assert!(list.contains("exact_stream_id 0x80\nstream_meta language en\n"));
        assert!(list.contains(
            "file 'concat:subfile,,start,0,end,16384,,:a.VOB|subfile,,start,0,end,4096,,:it'\\''s b.VOB'\nduration 180.000"
        ), "{list}");
        // A damaged file gives nothing instead of a crash.
        let whole = ifo(&[&[(0, 4, 12, 1)]]);
        for length in 0..whole.len() {
            let _ = Title::read(&Ifo(whole[..length].to_vec()), 1);
        }
    }

    #[test]
    fn discs_are_named_by_their_folders() {
        let temp = tempfile::tempdir().unwrap();
        let disc = |path: &str, bytes: Vec<u8>| {
            let folder = temp.path().join(path).join("VIDEO_TS");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("VTS_01_0.IFO"), bytes).unwrap();
            titles(&folder)
        };
        let named = |path: &Path| {
            let p = place(temp.path(), path).unwrap();
            (p.name, p.disc, p.number, p.of)
        };
        // Two lessons, both in a row, a trailer, and a lesson again.
        let (a, b): ((_, _, _, _), (_, _, _, _)) = ((0, 9, 30, 1), (20, 29, 20, 2));
        let found = disc(
            "Lessons/LESSONS_DISC2",
            ifo(&[&[a, b], &[a], &[b], &[(40, 41, 3, 3)], &[a]]),
        );
        assert_eq!(found.len(), 2);
        assert_eq!(named(&found[1]), ("Lessons".into(), Some(2), 2, 2));
        assert!(is_title(&found[1]) && file(&found[1]).is_file());
        let film = disc("Moon Film (2001)", ifo(&[&[a]]));
        assert_eq!(named(&film[0]), ("Moon Film (2001)".into(), None, 1, 1));
        let alone = disc("MOON_DVD1", ifo(&[&[a]]));
        assert_eq!(named(&alone[0]), ("MOON".into(), Some(1), 1, 1));
        assert_eq!(numbered("Season 2"), None);
        assert!(!is_title(Path::new("Film #2.mkv")));
    }
}
