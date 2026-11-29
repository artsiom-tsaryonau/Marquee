//! Multi-disc PlayStation games.
//!
//! Two library entries are discs of one game only when their file paths are
//! identical once the `(Disc N)` tag is removed (from the file and its folder).
//! Titles alone never join anything. Marquee launches such a game through a
//! playlist it writes itself, which is what lets DuckStation change discs.

use crate::error::Result;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

/// Remove every `(Disc N)` or `(Disc N of M)` tag. Returns the rest and the
/// number, when all tags agree on one.
pub fn split(text: &str) -> Option<(String, u32)> {
    let lower = text.to_ascii_lowercase();
    let mut rest = String::new();
    let mut number = None;
    let mut from = 0;
    while let Some(found) = lower[from..].find("(disc ") {
        let start = from + found;
        let Some(close) = lower[start..].find(')').map(|i| start + i) else {
            break;
        };
        let words: Vec<_> = lower[start + 6..close].split_whitespace().collect();
        let parsed = match words.as_slice() {
            [n] => n.parse().ok(),
            [n, "of", m] => m.parse::<u32>().ok().and(n.parse().ok()),
            _ => None,
        };
        let Some(parsed @ 1..=99) = parsed else {
            rest.push_str(&text[from..=close]);
            from = close + 1;
            continue;
        };
        if number.is_some_and(|other| other != parsed) {
            return None;
        }
        number = Some(parsed);
        rest.push_str(text[from..start].trim_end_matches(' '));
        from = close + 1;
    }
    rest.push_str(&text[from..]);
    number.map(|number| (rest, number))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disc {
    pub edition_id: String,
    pub number: u32,
    pub path: PathBuf,
}

/// Every complete set among `(edition_id, system, path)` entries, discs in order.
/// A set needs disc 1, at least one more disc, and no number twice.
pub fn sets<'a>(entries: impl Iterator<Item = (&'a str, &'a str, &'a Path)>) -> Vec<Vec<Disc>> {
    let mut groups: BTreeMap<String, Vec<Disc>> = BTreeMap::new();
    for (edition_id, system, path) in entries {
        if system != "ps1" {
            continue;
        }
        let Some((key, number)) = path.to_str().and_then(split) else {
            continue;
        };
        groups.entry(key).or_default().push(Disc {
            edition_id: edition_id.to_owned(),
            number,
            path: path.to_path_buf(),
        });
    }
    groups
        .into_values()
        .filter_map(|mut discs| {
            discs.sort_by_key(|d| d.number);
            let distinct = discs.windows(2).all(|w| w[0].number != w[1].number);
            (discs.len() > 1 && discs[0].number == 1 && distinct).then_some(discs)
        })
        .collect()
}

/// Mark later discs in the snapshot and give the first one the game's name.
pub(crate) fn mark(editions: &mut [crate::model::Edition], media: &[crate::model::MediaFile]) {
    let paths: HashMap<&str, &Path> = media
        .iter()
        .filter(|m| m.available)
        .map(|m| (m.id.as_str(), m.path.as_path()))
        .collect();
    let found = sets(editions.iter().filter_map(|e| {
        let path = paths.get(e.media_id.as_deref()?)?;
        Some((e.id.as_str(), e.system.as_str(), *path))
    }));
    for discs in found {
        for edition in editions.iter_mut() {
            let Some(disc) = discs.iter().find(|d| d.edition_id == edition.id) else {
                continue;
            };
            if disc.number == 1 {
                edition.disc_count = discs.len() as u32;
                if edition.display_title.is_none() {
                    if let Some((title, _)) = split(&edition.title) {
                        edition.title = title;
                    }
                }
            } else {
                edition.disc_of = Some(discs[0].edition_id.clone());
            }
        }
    }
}

/// Write `<data>/discsets/<system>/<game>.m3u`. The name stays the same for a
/// game, because DuckStation can name a memory card after its playlist.
pub fn write_playlist(data_dir: &Path, discs: &[Disc]) -> Result<PathBuf> {
    let name = discs[0]
        .path
        .file_stem()
        .and_then(|n| n.to_str())
        .and_then(split)
        .map(|(name, _)| name)
        .unwrap_or_else(|| discs[0].edition_id.clone());
    let folder = data_dir.join("discsets/ps1");
    fs::create_dir_all(&folder)?;
    let target = folder.join(format!("{name}.m3u"));
    let mut lines = String::new();
    for disc in discs {
        let path = disc.path.to_string_lossy();
        if path.contains(['\n', '\r']) {
            return Err(crate::AppError::new(
                "MEDIA_MISSING",
                "A disc file name contains a line break",
            ));
        }
        lines.push_str(&path);
        lines.push('\n');
    }
    fs::write(&target, lines)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disc_tags_are_read_and_removed_everywhere() {
        assert_eq!(
            split("/r/Game (USA) (Disc 2) (Rev 1)/Game (USA) (Disc 2) (Rev 1).cue"),
            Some(("/r/Game (USA) (Rev 1)/Game (USA) (Rev 1).cue".into(), 2))
        );
        assert_eq!(
            split("Game (disc 1 of 3).chd"),
            Some(("Game.chd".into(), 1))
        );
        assert_eq!(split("Game (Discovery).chd"), None);
        assert_eq!(split("Game.chd"), None);
        // Two different numbers in one path say nothing reliable.
        assert_eq!(split("/Box (Disc 1)/Game (Disc 2).cue"), None);
    }

    #[test]
    fn only_complete_matching_sets_are_joined() {
        let entries = [
            ("a2", "ps1", "/r/A (Disc 2)/A (Disc 2).cue"),
            ("a1", "ps1", "/r/A (Disc 1)/A (Disc 1).cue"),
            // Another revision, another region, a lone disc and a missing disc 1.
            ("a1r", "ps1", "/r/A (Disc 1) (Rev 2).cue"),
            ("b1", "ps1", "/r/B (Disc 1).chd"),
            ("c2", "ps1", "/r/C (Disc 2).chd"),
            ("c3", "ps1", "/r/C (Disc 3).chd"),
            ("d1", "ps2", "/r/D (Disc 1).iso"),
            ("d2", "ps2", "/r/D (Disc 2).iso"),
        ];
        let found = sets(entries.iter().map(|(i, s, p)| (*i, *s, Path::new(p))));
        assert_eq!(found.len(), 1);
        let ids: Vec<_> = found[0].iter().map(|d| d.edition_id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2"]);

        let data = tempfile::tempdir().unwrap();
        let playlist = write_playlist(data.path(), &found[0]).unwrap();
        assert_eq!(playlist.file_name().unwrap(), "A.m3u");
        assert_eq!(
            fs::read_to_string(playlist).unwrap(),
            "/r/A (Disc 1)/A (Disc 1).cue\n/r/A (Disc 2)/A (Disc 2).cue\n"
        );
    }
}
