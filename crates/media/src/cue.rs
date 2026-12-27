//! CUE sheet handling for disc images split into a `.cue` sheet plus a `.bin`
//! track.
//!
//! The emulator is always handed the `.cue` and reads the track itself. Marquee
//! only needs the sheet to find out which track holds the data, so it can read
//! the serial. Parsing here is deliberately minimal: `FILE`, `TRACK`, `INDEX`,
//! and a few no-op directives. It never executes anything and never trusts the
//! filename to be a path outside the sheet's own folder.

use crate::error::{AppError, Result};
use std::path::{Path, PathBuf};

const CUE_MAX_BYTES: u64 = 1024 * 1024;

/// Some providers emit nonstandard single-quoted FILE names. DuckStation
/// requires double quotes. Normalize delimiters in the imported copy only,
/// preserving every filename, directive, byte count and line ending.
pub fn normalized_import(path: &Path) -> Result<Option<Vec<u8>>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(CUE_MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > CUE_MAX_BYTES {
        return Err(AppError::new("INTAKE_FORMAT", "CUE sheet exceeds 1 MiB"));
    }
    let changed = normalize_file_quotes(&mut bytes)?;
    Ok(changed.then_some(bytes))
}

/// Some providers rename the track files but not the sheet: the sheet asks for
/// `Game (En,Fr) (Track 1).bin` while the folder holds `Game (Track 1) (site).bin`.
/// Point each FILE whose name is missing at the one sibling `.bin` carrying the
/// same `(Track N)` (or the only `.bin`, for a one-file sheet). Anything
/// ambiguous or unmatched leaves the sheet unchanged. Returns the new bytes.
pub fn repair_track_files(path: &Path) -> Result<Option<Vec<u8>>> {
    let text = match std::fs::read(path) {
        Ok(bytes) if bytes.len() as u64 <= CUE_MAX_BYTES => {
            String::from_utf8_lossy(&bytes).into_owned()
        }
        Ok(_) => return Err(AppError::new("INTAKE_FORMAT", "CUE sheet exceeds 1 MiB")),
        Err(error) => return Err(error.into()),
    };
    let Some(dir) = path.parent() else {
        return Ok(None);
    };
    let bins: Vec<String> = std::fs::read_dir(dir)?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.to_ascii_lowercase().ends_with(".bin"))
        .collect();
    // Each FILE line with the track number that follows it.
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut files: Vec<(usize, String, Option<u32>)> = Vec::new();
    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        let (keyword, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if keyword.eq_ignore_ascii_case("FILE") {
            files.push((index, file_field(rest), None));
        } else if keyword.eq_ignore_ascii_case("TRACK") {
            if let Some(last) = files.last_mut().filter(|file| file.2.is_none()) {
                last.2 = rest.split_whitespace().next().and_then(|n| n.parse().ok());
            }
        }
    }
    let exists = |name: &str| track_path(path, name).is_some_and(|p| p.is_file());
    if files.is_empty() || files.iter().all(|(_, name, _)| exists(name)) {
        return Ok(None);
    }
    let mut out = lines
        .iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>();
    let mut used: Vec<String> = files
        .iter()
        .filter(|(_, name, _)| exists(name))
        .map(|(_, name, _)| name.clone())
        .collect();
    for (index, name, track) in &files {
        if exists(name) {
            continue;
        }
        let candidates: Vec<&String> = match track {
            _ if files.len() == 1 && bins.len() == 1 => bins.iter().collect(),
            Some(number) => bins
                .iter()
                .filter(|bin| track_number(bin) == Some(*number))
                .collect(),
            None => Vec::new(),
        };
        let [found] = candidates.as_slice() else {
            return Ok(None);
        };
        if used.contains(found) || found.contains('"') {
            return Ok(None);
        }
        used.push((*found).clone());
        let original = lines[*index];
        let indent = &original[..original.len() - original.trim_start().len()];
        let ending = &original[original.trim_end_matches(['\r', '\n']).len()..];
        let after = original.trim().get(4..).unwrap_or("").trim_start();
        let kind = if let Some(inner) = after.strip_prefix('"') {
            inner.split_once('"').map_or("", |(_, rest)| rest.trim())
        } else {
            after
                .split_once(char::is_whitespace)
                .map_or("", |(_, rest)| rest.trim())
        };
        let kind = if kind.is_empty() { "BINARY" } else { kind };
        out[*index] = format!("{indent}FILE \"{found}\" {kind}{ending}");
    }
    Ok(Some(out.concat().into_bytes()))
}

/// `Game (Track 03) (site).bin` → 3.
fn track_number(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let start = lower.find("(track ")? + "(track ".len();
    let digits: String = lower[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if lower[start + digits.len()..].starts_with(')') {
        digits.parse().ok()
    } else {
        None
    }
}

fn normalize_file_quotes(bytes: &mut [u8]) -> Result<bool> {
    let mut changed = false;
    for line in bytes.split_mut(|b| *b == b'\n') {
        let start = line
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .unwrap_or(line.len());
        let line = &mut line[start..];
        if line.len() < 5
            || !line[..4].eq_ignore_ascii_case(b"FILE")
            || !line[4].is_ascii_whitespace()
        {
            continue;
        }
        let start = 4 + line[4..]
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .unwrap_or(line.len() - 4);
        if line.get(start) != Some(&b'\'') {
            continue;
        }
        let end = line.iter().rposition(|b| *b == b'\'').unwrap();
        let encoding = line[end + 1..].trim_ascii();
        if end <= start + 1
            || line[start + 1..end].contains(&b'"')
            || !line.get(end + 1).is_some_and(u8::is_ascii_whitespace)
            || ![b"BINARY".as_slice(), b"MOTOROLA", b"AIFF", b"WAVE", b"MP3"]
                .iter()
                .any(|v| encoding.eq_ignore_ascii_case(v))
        {
            return Err(AppError::new(
                "INTAKE_FORMAT",
                "Invalid single-quoted CUE FILE directive",
            ));
        }
        line[start] = b'"';
        line[end] = b'"';
        changed = true;
    }
    Ok(changed)
}

/// A parsed CUE sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueSheet {
    /// Tracks in sheet order.
    pub tracks: Vec<CueTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueTrack {
    pub number: u32,
    /// `MODE1/2352`, `MODE2/2352`, `AUDIO`, …
    pub mode: String,
    /// The `FILE` this track lives in, as written in the sheet.
    pub file: String,
    /// True when `INDEX 01` is present, i.e. the track has a real start.
    pub has_index01: bool,
    pub start_frame: Option<u64>,
}

impl CueTrack {
    /// Data tracks carry the ISO9660 filesystem; audio tracks do not.
    pub fn is_data(&self) -> bool {
        let mode = self.mode.to_ascii_uppercase();
        !mode.starts_with("AUDIO") && self.has_index01
    }

    /// Real CD sector size implied by the mode suffix (`MODE2/2352` → 2352).
    pub fn sector_bytes(&self) -> Option<u64> {
        self.mode
            .rsplit('/')
            .next()
            .and_then(|s| s.trim().parse::<u64>().ok())
    }
}

/// Parse the subset of CUE syntax that identifies data tracks.
pub fn parse(text: &str) -> CueSheet {
    let mut tracks: Vec<CueTrack> = Vec::new();
    let mut current_file = String::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let (keyword, rest) = match line.split_once(char::is_whitespace) {
            Some((k, r)) => (k.to_ascii_uppercase(), r.trim()),
            None => (line.to_ascii_uppercase(), ""),
        };
        match keyword.as_str() {
            "FILE" => {
                // FILE "name.bin" BINARY — only the name matters, not the encoding.
                current_file = file_field(rest);
            }
            "TRACK" => {
                let mut parts = rest.split_whitespace();
                let number = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let mode = parts.next().unwrap_or_default().to_string();
                tracks.push(CueTrack {
                    number,
                    mode,
                    file: current_file.clone(),
                    has_index01: false,
                    start_frame: None,
                });
            }
            "INDEX" => {
                // INDEX 01 mm:ss:ff — only 01 marks the track start.
                let mut parts = rest.split_whitespace();
                let idx = parts.next().unwrap_or_default();
                if idx == "01" {
                    if let Some(track) = tracks.last_mut() {
                        track.start_frame = parts.next().and_then(parse_frames);
                        track.has_index01 = track.start_frame.is_some();
                    }
                }
            }
            // REM / PERFORMER / TITLE / SONGWRITER / PREGAP / POSTGAP / CATALOG / ISRC / FLAGS
            _ => {}
        }
    }

    CueSheet { tracks }
}

/// The filename field of a `FILE` line, dropping the trailing encoding.
///
/// `FILE "game.bin" BINARY` → `game.bin`; `FILE game.bin BINARY` → `game.bin`.
/// A quoted name may contain spaces, so the closing quote is what ends it.
fn file_field(rest: &str) -> String {
    let v = rest.trim();
    if let Some(inner) = v.strip_prefix('"') {
        return inner
            .split_once('"')
            .map(|(name, _)| name.to_string())
            .unwrap_or_else(|| inner.to_string());
    }
    v.split_whitespace().next().unwrap_or_default().to_string()
}

/// The first data track, which is the one that boots.
pub fn data_track(sheet: &CueSheet) -> Option<&CueTrack> {
    sheet.tracks.iter().find(|t| t.is_data())
}

/// Resolve a contained relative reference without silently changing its meaning.
/// Parent/absolute paths and Windows drive paths are unsupported.
pub fn track_path(cue_path: &Path, file: &str) -> Option<PathBuf> {
    let name = file.replace('\\', "/");
    let relative = Path::new(&name);
    if name.is_empty()
        || name.contains(':')
        || relative.is_absolute()
        || relative.components().any(|c| {
            !matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return None;
    }
    Some(cue_path.parent()?.join(relative))
}

fn parse_frames(text: &str) -> Option<u64> {
    let mut parts = text.split(':');
    let minutes: u64 = parts.next()?.parse().ok()?;
    let seconds: u64 = parts.next()?.parse().ok()?;
    let frames: u64 = parts.next()?.parse().ok()?;
    if seconds >= 60 || frames >= 75 || parts.next().is_some() {
        return None;
    }
    minutes
        .checked_mul(60)?
        .checked_add(seconds)?
        .checked_mul(75)?
        .checked_add(frames)
}

/// Parse and validate every required track, including audio companions.
pub fn manifest(cue_path: &Path) -> Result<CueSheet> {
    use std::io::Read;
    let fail = |message: String| AppError::new("MEDIA_MISSING", message);
    let mut bytes = Vec::new();
    std::fs::File::open(cue_path)?
        .take(CUE_MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > CUE_MAX_BYTES {
        return Err(fail("CUE sheet exceeds 1 MiB".into()));
    }
    let sheet = parse(&String::from_utf8_lossy(&bytes));
    if data_track(&sheet).is_none() {
        return Err(fail("CUE has no data track with a valid INDEX 01".into()));
    }
    let parent = marquee_platform::canonicalize(cue_path.parent().unwrap_or(Path::new(".")))?;
    for track in &sheet.tracks {
        if !track.mode.eq_ignore_ascii_case("AUDIO")
            && !["MODE1/2048", "MODE1/2352", "MODE2/2352", "MODE2/2336"]
                .iter()
                .any(|mode| track.mode.eq_ignore_ascii_case(mode))
        {
            return Err(fail(format!("Unsupported CUE track mode: {}", track.mode)));
        }
        let candidate = track_path(cue_path, &track.file)
            .ok_or_else(|| fail(format!("Unsupported CUE track path: {}", track.file)))?;
        let canonical = marquee_platform::canonicalize(&candidate)
            .map_err(|_| fail(format!("Missing CUE track: {}", track.file)))?;
        if !canonical.starts_with(&parent) {
            return Err(fail(format!("CUE track leaves its folder: {}", track.file)));
        }
        let meta = std::fs::metadata(&canonical)?;
        if !meta.is_file() || std::fs::File::open(&canonical).is_err() {
            return Err(fail(format!("Unreadable CUE track: {}", track.file)));
        }
        let frames = track
            .start_frame
            .ok_or_else(|| fail(format!("Invalid INDEX 01 for CUE track {}", track.number)))?;
        let sector = track.sector_bytes().unwrap_or(2352);
        if frames
            .checked_mul(sector)
            .is_none_or(|offset| offset >= meta.len())
        {
            return Err(fail(format!(
                "CUE track {} starts beyond its file",
                track.number
            )));
        }
    }
    Ok(sheet)
}

pub fn resolve_track(cue_path: &Path) -> Option<PathBuf> {
    let sheet = manifest(cue_path).ok()?;
    track_path(cue_path, &data_track(&sheet)?.file)
}

pub fn identify_cue(cue_path: &Path) -> Result<crate::iso::DiscIdentity> {
    let sheet = manifest(cue_path)?;
    let track = data_track(&sheet).unwrap();
    let path = track_path(cue_path, &track.file).unwrap();
    let sector = track.sector_bytes().ok_or_else(|| {
        AppError::new(
            "MEDIA_MISSING",
            format!("Unsupported CUE data mode: {}", track.mode),
        )
    })?;
    let offset = track
        .start_frame
        .unwrap()
        .checked_mul(sector)
        .ok_or_else(|| AppError::new("MEDIA_MISSING", "CUE track offset overflow"))?;
    crate::iso::identify_disc_track(&path, offset, Some(sector))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renamed_tracks_are_matched_by_number_and_ambiguity_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let cue = dir.path().join("g.cue");
        std::fs::write(
            &cue,
            "FILE \"G (En) (Track 1).bin\" BINARY\nTRACK 01 MODE2/2352\nINDEX 01 00:00:00\nFILE \"G (En) (Track 10).bin\" BINARY\nTRACK 10 AUDIO\nINDEX 01 00:00:00\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("G (Track 1) (x).bin"), b"d").unwrap();
        std::fs::write(dir.path().join("G (Track 10) (x).bin"), b"a").unwrap();
        let fixed = String::from_utf8(repair_track_files(&cue).unwrap().unwrap()).unwrap();
        assert!(fixed.contains("FILE \"G (Track 1) (x).bin\" BINARY\n"));
        assert!(fixed.contains("FILE \"G (Track 10) (x).bin\" BINARY\n"));
        std::fs::write(&cue, &fixed).unwrap();
        assert_eq!(repair_track_files(&cue).unwrap(), None);
        // Two candidates for one track: leave the sheet alone.
        std::fs::write(
            &cue,
            "FILE \"G (En) (Track 1).bin\" BINARY\nTRACK 01 MODE2/2352\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("G (Track 1) (y).bin"), b"d").unwrap();
        assert_eq!(repair_track_files(&cue).unwrap(), None);
        assert_eq!(track_number("G (Track 03) (x).bin"), Some(3));
        assert_eq!(track_number("G (Track 3a).bin"), None);
    }

    const MGS_DISC_1: &str = "FILE \"Metal Gear Solid (USA) (Disc 1) (Rev 1).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";

    #[test]
    fn parses_the_real_metal_gear_sheet() {
        let sheet = parse(MGS_DISC_1);
        assert_eq!(sheet.tracks.len(), 1);
        let track = data_track(&sheet).unwrap();
        assert_eq!(track.number, 1);
        assert_eq!(track.mode, "MODE2/2352");
        assert_eq!(track.file, "Metal Gear Solid (USA) (Disc 1) (Rev 1).bin");
        assert_eq!(track.sector_bytes(), Some(2352));
        assert!(track.is_data());
    }

    #[test]
    fn picks_the_data_track_when_audio_comes_first() {
        let sheet = parse(
            "FILE \"game.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n  TRACK 02 MODE1/2352\n    INDEX 01 03:00:00\n",
        );
        let track = data_track(&sheet).unwrap();
        assert_eq!(track.number, 2);
        assert_eq!(track.mode, "MODE1/2352");
    }

    #[test]
    fn ignores_comments_gaps_and_unrelated_directives() {
        let sheet = parse(
            "; a comment\nREM COMMENT \"hi\"\nFILE \"x.bin\" BINARY\n  TRACK 01 MODE2/2352\n  PREGAP 00:02:00\n  INDEX 00 00:00:00\n  INDEX 01 00:02:00\n",
        );
        let track = data_track(&sheet).unwrap();
        assert!(track.has_index01);
    }

    #[test]
    fn index00_alone_is_not_a_start() {
        let sheet = parse("FILE \"x.bin\" BINARY\n  TRACK 01 MODE2/2352\n  INDEX 00 00:00:00\n");
        assert!(data_track(&sheet).is_none());
    }

    #[test]
    fn file_names_cannot_escape_the_sheet_directory() {
        let base = Path::new("/games/ps1/game.cue");
        assert_eq!(
            track_path(base, "disc.bin"),
            Some(PathBuf::from("/games/ps1/disc.bin"))
        );
        assert_eq!(track_path(base, "../../../../etc/passwd"), None);
        assert_eq!(track_path(base, "/etc/passwd"), None);
        assert_eq!(track_path(base, r"..\..\windows\system32\evil.bin"), None);
        assert_eq!(
            track_path(base, "tracks/disc.bin"),
            Some(PathBuf::from("/games/ps1/tracks/disc.bin"))
        );
        assert_eq!(track_path(base, ".."), None);
        assert_eq!(track_path(base, ""), None);
    }

    #[test]
    fn bare_unquoted_file_names_are_accepted() {
        let sheet = parse("FILE game.bin BINARY\nTRACK 01 MODE1/2352\nINDEX 01 00:00:00\n");
        assert_eq!(data_track(&sheet).unwrap().file, "game.bin");
    }

    #[test]
    fn import_quote_repair_preserves_names_directives_and_line_endings() {
        let original = b"REM 'keep this'\r\n  fIlE 'O'Brien (Track 1).bin' BINARY\r\nTRACK 01 MODE2/2352\r\nINDEX 01 00:00:00\r\nFILE \"audio.bin\" WAVE\r\n";
        let mut repaired = original.to_vec();
        assert!(normalize_file_quotes(&mut repaired).unwrap());
        assert_eq!(repaired.len(), original.len());
        assert_eq!(repaired, b"REM 'keep this'\r\n  fIlE \"O'Brien (Track 1).bin\" BINARY\r\nTRACK 01 MODE2/2352\r\nINDEX 01 00:00:00\r\nFILE \"audio.bin\" WAVE\r\n");
        assert!(!normalize_file_quotes(&mut repaired).unwrap());
        assert_eq!(
            data_track(&parse(std::str::from_utf8(&repaired).unwrap()))
                .unwrap()
                .file,
            "O'Brien (Track 1).bin"
        );
    }

    #[test]
    fn import_refuses_ambiguous_single_quoted_names() {
        for line in [
            "FILE 'missing.bin BINARY",
            "FILE 'O'Brien.bin BINARY",
            "FILE 'a\"b.bin' BINARY",
            "FILE 'game.bin'",
            "FILE 'game.bin'BINARY",
        ] {
            assert!(
                normalize_file_quotes(&mut line.as_bytes().to_vec()).is_err(),
                "{line}"
            );
        }
    }

    #[test]
    fn non_utf8_sheet_still_resolves_and_oversized_sheet_does_not_hang() {
        let dir = tempfile::tempdir().unwrap();
        let cue = dir.path().join("g.cue");
        std::fs::write(dir.path().join("g.bin"), b"x").unwrap();
        let mut text =
            b"REM caf\xe9\nFILE \"g.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n"
                .to_vec();
        std::fs::write(&cue, &text).unwrap();
        assert_eq!(resolve_track(&cue), Some(dir.path().join("g.bin")));
        text.extend(std::iter::repeat_n(b'\n', 3 * 1024 * 1024));
        std::fs::write(&cue, &text).unwrap();
        assert!(resolve_track(&cue).is_none());
    }
}

#[cfg(test)]
mod correction_tests {
    use super::*;
    #[test]
    fn reads_data_after_audio_at_its_declared_frame_offset() {
        let dir = tempfile::tempdir().unwrap();
        let iso = crate::iso::build_test_iso(&[("SYSTEM.CNF", b"BOOT = cdrom:\\SLUS_005.94;1\n")]);
        let mut raw = vec![0; 150 * 2352];
        for chunk in iso.chunks(2048) {
            let mut sector = vec![0; 2352];
            sector[24..24 + chunk.len()].copy_from_slice(chunk);
            raw.extend(sector);
        }
        std::fs::write(dir.path().join("disc.bin"), raw).unwrap();
        let cue = dir.path().join("disc.cue");
        std::fs::write(&cue, "FILE \"disc.bin\" BINARY\nTRACK 01 AUDIO\nINDEX 01 00:00:00\nTRACK 02 MODE2/2352\nINDEX 01 00:02:00\n").unwrap();
        assert_eq!(
            identify_cue(&cue).unwrap().serial.as_deref(),
            Some("SLUS_005.94")
        );
    }
    #[test]
    fn rejects_invalid_indices_and_symlinks_outside_the_folder() {
        assert_eq!(parse_frames("00:60:00"), None);
        assert_eq!(parse_frames("00:00:75"), None);
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("data.bin"), b"test").unwrap();
        if !marquee_platform::plant_link(
            outside.path().join("data.bin"),
            dir.path().join("data.bin"),
        ) {
            return;
        }
        let cue = dir.path().join("disc.cue");
        std::fs::write(
            &cue,
            "FILE \"data.bin\" BINARY\nTRACK 01 MODE1/2048\nINDEX 01 00:00:00\n",
        )
        .unwrap();
        assert!(manifest(&cue)
            .unwrap_err()
            .message
            .contains("leaves its folder"));
    }
}
