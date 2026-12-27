//! Albums kept as one long file with a `.cue` sheet that says where each song begins.
use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_SHEET: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    pub number: u32,
    pub title: Option<String>,
    pub start: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Sheet {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub songs: Vec<Piece>,
    file: String,
}

fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    let encoding = detector.guess(None, Utf8Detection::Deny);
    encoding.decode(bytes).0.into_owned()
}

fn value(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_control()).take(300).collect();
    let text = text.trim().trim_matches('"').trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Minutes, seconds and frames, of which 75 are a second.
fn seconds(text: &str) -> Option<f64> {
    let mut parts = text.trim().split(':').map(|p| p.parse::<u32>().ok());
    let (m, s, f) = (parts.next()??, parts.next()??, parts.next()??);
    Some(f64::from(m) * 60.0 + f64::from(s) + f64::from(f) / 75.0)
}

/// `None` unless the sheet cuts one file into several songs.
fn parse(text: &str) -> Option<Sheet> {
    let mut sheet = Sheet::default();
    let mut files = 0;
    let mut tracks: Vec<(u32, Option<String>, Option<f64>)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match word.to_ascii_uppercase().as_str() {
            "FILE" => {
                files += 1;
                // The type of the file follows its name.
                let name = rest.trim().rsplit_once(char::is_whitespace)?.0;
                sheet.file = value(name)?;
            }
            "TRACK" => tracks.push((rest.split_whitespace().next()?.parse().ok()?, None, None)),
            "TITLE" => match tracks.last_mut() {
                Some(track) => track.1 = value(rest),
                None => sheet.title = value(rest),
            },
            "PERFORMER" if tracks.is_empty() => sheet.artist = value(rest),
            "INDEX" => {
                if let Some(time) = rest.trim().strip_prefix("01") {
                    tracks.last_mut()?.2 = Some(seconds(time)?);
                }
            }
            _ => {}
        }
    }
    sheet.songs = tracks
        .into_iter()
        .map(|(number, title, start)| {
            Some(Piece {
                number,
                title,
                start: start?,
            })
        })
        .collect::<Option<_>>()?;
    let in_order = sheet.songs.windows(2).all(|w| w[0].start < w[1].start);
    (files == 1 && (2..=99).contains(&sheet.songs.len()) && in_order).then_some(sheet)
}

/// The sheet that belongs to a song file. Its name may still say `.wav`.
pub(crate) fn of(song: &Path, sheets: &[PathBuf]) -> Option<Sheet> {
    let own = song.file_stem()?.to_string_lossy().to_lowercase();
    sheets.iter().find_map(|path| {
        if fs::metadata(path).ok()?.len() > MAX_SHEET {
            return None;
        }
        let sheet = parse(&decode(&fs::read(path).ok()?))?;
        let named = Path::new(&sheet.file)
            .file_stem()?
            .to_string_lossy()
            .to_lowercase();
        (named == own).then_some(sheet)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_says_where_songs_begin() {
        let text = "REM DATE 1990\r\nPERFORMER \"Band\"\r\nTITLE \"Moon\"\r\nFILE \"Band - Moon.wav\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"One\"\r\n    PERFORMER \"Guest\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    INDEX 00 04:29:00\r\n    INDEX 01 04:30:37\r\n";
        let sheet = parse(text).unwrap();
        assert_eq!(sheet.artist.as_deref(), Some("Band"));
        assert_eq!(sheet.title.as_deref(), Some("Moon"));
        assert_eq!(sheet.songs[0].title.as_deref(), Some("One"));
        assert_eq!(sheet.songs[1].title, None);
        assert!((sheet.songs[1].start - 270.493).abs() < 0.001);
        // Songs that are files already, a damaged sheet, and songs out of order.
        assert_eq!(
            parse(&text.replace("  TRACK 02", "FILE \"b.wav\" WAVE\n  TRACK 02")),
            None
        );
        assert_eq!(parse(&text.replace("04:30:37", "x")), None);
        assert_eq!(parse(&text.replace("04:30:37", "00:00:00")), None);
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("a.cue");
        // Windows-1251, as older programs wrote it.
        let russian = [
            b"TITLE \"".as_slice(),
            &[
                0xc1, 0xe5, 0xeb, 0xe0, 0xff, 0x20, 0xe0, 0xea, 0xe0, 0xf6, 0xe8, 0xff,
            ],
            b"\"\r\n",
        ]
        .concat();
        fs::write(
            &path,
            [russian.as_slice(), text.as_bytes()].concat().as_slice(),
        )
        .unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(decode(&bytes).starts_with("TITLE \"Белая акация\""));
        assert!(of(Path::new("x/band - moon.FLAC"), std::slice::from_ref(&path)).is_some());
        assert!(of(Path::new("x/other.flac"), &[path]).is_none());
    }
}
