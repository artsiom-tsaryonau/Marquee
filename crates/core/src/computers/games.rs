//! One entry per game out of the lists of several computers.
use super::Place;
use crate::drives::Drive;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A game as one computer describes it to another. No paths, and nothing about how or
/// when it was played.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Listing {
    pub id: String,
    pub system: String,
    pub title: String,
    pub serial: Option<String>,
    pub region: Option<String>,
    /// SHA-256 of a file without a serial.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    pub bytes: u64,
    pub discs: u32,
    /// Changes when the cover does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub year: Option<i64>,
    pub genre: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub players: Option<i64>,
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive: Option<Drive>,
    /// Its disk is not connected.
    pub away: bool,
    /// Only its installer is there.
    pub installer: bool,
}

impl Listing {
    /// Another computer's words are shown and asked for again, so they have limits.
    pub fn valid(&self) -> bool {
        let short = |text: &Option<String>| text.as_ref().is_none_or(|t| t.len() <= 1000);
        !self.id.is_empty()
            && self.id.len() <= 100
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            && !self.system.is_empty()
            && self.system.len() <= 40
            && !self.title.is_empty()
            && self.title.len() <= 1000
            && [
                &self.serial,
                &self.region,
                &self.hash,
                &self.cover,
                &self.genre,
                &self.developer,
                &self.publisher,
            ]
            .into_iter()
            .all(short)
            && self.description.as_ref().is_none_or(|t| t.len() <= 20_000)
            && self.drive.as_ref().is_none_or(Drive::valid)
    }
}

/// Where another computer has the game.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Copy {
    pub computer: String,
    pub game: String,
    pub title: String,
    pub bytes: u64,
    /// The owner linked this copy.
    pub linked: bool,
    /// The disk it is on there.
    pub drive: Option<String>,
    pub away: bool,
    pub installer: bool,
    #[serde(skip)]
    pub cover: Option<String>,
}

#[derive(Debug)]
pub(super) struct Group {
    pub id: String,
    pub local: Vec<String>,
    pub copies: Vec<Copy>,
    pub about: Listing,
}

/// `SCUS-97124` and `SCUS_971.24` are one disc. Homemade games carry placeholders such
/// as `0000`, which say nothing.
pub(super) fn serial_key(serial: Option<&str>) -> Option<String> {
    let key: String = serial?
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let first = key.chars().next()?;
    (key.len() >= 4 && key.chars().any(|c| c != first)).then_some(key)
}

struct Union(Vec<usize>);

impl Union {
    fn root(&mut self, mut at: usize) -> usize {
        while self.0[at] != at {
            self.0[at] = self.0[self.0[at]];
            at = self.0[at];
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        // The earlier entry leads, so this library's own does.
        self.0[a.max(b)] = a.min(b);
    }
}

/// Copies are the same game when system and serial agree, or the file itself, or when
/// the owner linked them. A matching title alone is not enough.
/// Returns only games that some other computer has.
pub(super) fn merge(
    own: &[Listing],
    lists: &[(String, Vec<Listing>)],
    links: &[(Place, Place)],
) -> Vec<Group> {
    let all: Vec<(&str, &Listing)> = own
        .iter()
        .map(|game| ("", game))
        .chain(
            lists
                .iter()
                .flat_map(|(id, games)| games.iter().map(move |game| (id.as_str(), game))),
        )
        .collect();
    let mut union = Union((0..all.len()).collect());
    let mut serials = HashMap::new();
    let mut hashes = HashMap::new();
    let mut places = HashMap::new();
    for (at, (computer, game)) in all.iter().enumerate() {
        places.insert((*computer, game.id.as_str()), at);
        if let Some(serial) = serial_key(game.serial.as_deref()) {
            let first = *serials.entry((game.system.as_str(), serial)).or_insert(at);
            union.join(first, at);
        }
        if let Some(hash) = &game.hash {
            let first = *hashes
                .entry((game.system.as_str(), hash.as_str()))
                .or_insert(at);
            union.join(first, at);
        }
    }
    let mut linked = HashSet::new();
    for (a, b) in links {
        let at = |place: &Place| {
            let key = (place.computer.as_str(), place.game.as_str());
            places.get(&key).copied()
        };
        if let (Some(a), Some(b)) = (at(a), at(b)) {
            union.join(a, b);
            linked.extend([a, b]);
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for at in 0..all.len() {
        groups.entry(union.root(at)).or_default().push(at);
    }
    groups
        .into_values()
        .filter_map(|members| {
            let copies: Vec<_> = members
                .iter()
                .filter(|at| !all[**at].0.is_empty())
                .map(|at| {
                    let (computer, game) = all[*at];
                    Copy {
                        computer: computer.to_string(),
                        game: game.id.clone(),
                        title: game.title.clone(),
                        bytes: game.bytes,
                        linked: linked.contains(at),
                        drive: game.drive.as_ref().map(ToString::to_string),
                        away: game.away,
                        installer: game.installer,
                        cover: game.cover.clone(),
                    }
                })
                .collect();
            let first = copies.first()?;
            let about = all[members[0]].1;
            Some(Group {
                id: format!("computer:{}:{}", first.computer, first.game),
                local: members
                    .iter()
                    .filter(|at| all[**at].0.is_empty())
                    .map(|at| all[*at].1.id.clone())
                    .collect(),
                about: fill(about, members[1..].iter().map(|at| all[*at].1)),
                copies,
            })
        })
        .collect()
}

/// What the first copy does not know, another one may.
fn fill<'a>(first: &Listing, others: impl Iterator<Item = &'a Listing>) -> Listing {
    let mut about = first.clone();
    for other in others {
        about.serial = about.serial.or_else(|| other.serial.clone());
        about.region = about.region.or_else(|| other.region.clone());
        about.year = about.year.or(other.year);
        about.genre = about.genre.or_else(|| other.genre.clone());
        about.developer = about.developer.or_else(|| other.developer.clone());
        about.publisher = about.publisher.or_else(|| other.publisher.clone());
        about.players = about.players.or(other.players);
        about.description = about.description.or_else(|| other.description.clone());
    }
    about
}
