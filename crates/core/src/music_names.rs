//! Album names without what file sharing adds to them: `2002 - Title (320 kbps)`.

/// Characters that stand between an album's name and what is added to it.
const BETWEEN: &[char] = &[' ', '-', '–', '—', ':', '_', '(', '['];

/// `1999`, `1999.05.12`, `1999.05.xx`, `1999-2003` at the start, and what follows.
fn dated(text: &str) -> Option<(&str, &str)> {
    let inside = text.strip_prefix('[');
    let text = inside.unwrap_or(text);
    let end = text
        .find(|c: char| !c.is_ascii_digit() && !['.', '-', 'x'].contains(&c))
        .unwrap_or(text.len());
    let (date, rest) = text.split_at(end);
    let year = date.get(..4)?;
    let plain = year.bytes().all(|b| b.is_ascii_digit()) && matches!(&year[..2], "19" | "20");
    if !plain
        || (date.len() > 4 && date.len() < 7)
        || date.as_bytes().get(4).is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    let rest = match inside {
        Some(_) => rest.strip_prefix(']')?,
        None => rest
            .strip_prefix(" - ")
            .or_else(|| rest.strip_prefix(" – "))?,
    };
    let rest = rest.trim();
    (!rest.is_empty()).then_some((year, rest))
}

/// `320 kbps`, `96-320`, `Mp3`: how the files were made, not what is in them.
fn technical(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let rate = |t: &str| (2..=4).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    ["mp3", "ogg", "flac", "vbr", "lossless"].contains(&text.as_str())
        || text.strip_suffix("kbps").is_some()
        || text.split_once('-').is_some_and(|(a, b)| {
            rate(a) && rate(b) && !(a.len() == 4 && b.len() == 4) && a.len() < 4 && b.len() < 4
        })
}

/// Where ` CD 1` or ` (Disc 2` begins.
fn disc(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    ["cd", "disc", "disk"]
        .iter()
        .flat_map(|word| lower.match_indices(word).map(|(at, w)| (at, at + w.len())))
        .filter(|(at, end)| {
            let number = lower[*end..].trim_start();
            let digits = number.bytes().take_while(u8::is_ascii_digit).count();
            (1..=2).contains(&digits) && *at > 0 && lower[..*at].ends_with(BETWEEN)
        })
        .map(|(at, _)| at)
        .min()
}

/// The album's name, and the year that stood before it. `discs` says that several
/// discs are one album here, so that the number of one of them says nothing.
pub(crate) fn tidy(name: &str, discs: bool) -> (String, Option<String>) {
    let mut text = name.trim();
    let mut year = None;
    if let Some((number, rest)) = text.strip_prefix('#').and_then(|t| t.split_once(". ")) {
        if number.bytes().all(|b| b.is_ascii_digit()) {
            text = rest.trim();
        }
    }
    if let Some((date, rest)) = dated(text) {
        year = Some(date.to_owned());
        text = rest;
    }
    if let Some(at) = disc(text).filter(|_| discs) {
        text = &text[..at];
    }
    let mut tidy = text.trim_end_matches(BETWEEN).to_owned();
    while let Some((start, end)) = tidy.match_indices('(').find_map(|(start, _)| {
        let end = start + tidy[start..].find(')')?;
        technical(&tidy[start + 1..end]).then_some((start, end))
    }) {
        let (before, after) = (&tidy[..start], &tidy[end + 1..]);
        tidy = format!("{} {}", before.trim_end(), after.trim_start());
        tidy = tidy.trim_end_matches(BETWEEN).to_owned();
    }
    if tidy.is_empty() {
        return (name.trim().to_owned(), None);
    }
    (tidy, year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_what_was_added_and_nothing_else() {
        for (name, discs, expected) in [
            (
                "2002 - Moon Child (Special Edition) - (320 kbps)",
                false,
                "Moon Child (Special Edition)",
            ),
            ("2001.09.04 - Toxic Moon", false, "Toxic Moon"),
            ("2005.08.xx - Question! (UK)", false, "Question! (UK)"),
            (
                "[2006.02.20] Street Stage [Unofficial]",
                false,
                "Street Stage [Unofficial]",
            ),
            (
                "2001 - Serious Moon (96-320) (Mp3) - Extended",
                false,
                "Serious Moon - Extended",
            ),
            (
                "2001 - 1997-2001 (4 CD Box Set) - (320 kbps)",
                true,
                "1997-2001 (4 CD Box Set)",
            ),
            ("#07. Moon (1995)", false, "Moon (1995)"),
            (
                "End Of A Moon (Digipak) CD 1",
                true,
                "End Of A Moon (Digipak)",
            ),
            ("Moon Live (CD1)", true, "Moon Live"),
            (
                "Metal Moon (Limited) CD2 - Bonus Disc",
                true,
                "Metal Moon (Limited)",
            ),
            (
                "Moon Beast [Limited] : CD 1 Moon Beast",
                true,
                "Moon Beast [Limited]",
            ),
            // One disc of its own keeps its number.
            ("Moon Live (CD1)", false, "Moon Live (CD1)"),
            ("Best Songs 1998-2004", false, "Best Songs 1998-2004"),
            ("1984", false, "1984"),
            ("2112 - Overture", false, "2112 - Overture"),
            ("Tour (2005-06)", false, "Tour (2005-06)"),
            ("CD 1", true, "CD 1"),
            ("Луна – диск", true, "Луна – диск"),
        ] {
            assert_eq!(tidy(name, discs).0, expected, "{name}");
        }
        assert_eq!(tidy("2006 - Live!", false).1.as_deref(), Some("2006"));
    }
}
