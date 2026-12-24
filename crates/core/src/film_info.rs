//! Posters, descriptions and episode names for films, from Cinemeta (the public
//! catalogue behind Stremio; no account or key). Looked up after the library is
//! on screen and kept on disk, so films never wait for the network.
use crate::{
    error::{AppError, Result},
    http, Core,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

const SOURCE: &str = "https://v3-cinemeta.strem.io";
/// Titles per call, so that the page can show each batch as it arrives.
const BATCH: usize = 12;
const POPULAR: usize = 20;
const DAY: i64 = 86_400;
/// Series looked up before this day do not have their episodes' plots yet.
const PLOTS_SINCE: i64 = 1_798_156_800;
static LOOKUP: Mutex<()> = Mutex::new(());

pub fn ensure_tables(db: &rusqlite::Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS film_info(key TEXT PRIMARY KEY,info TEXT,looked INTEGER NOT NULL);",
    )?;
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub imdb: String,
    pub series: bool,
    pub title: String,
    pub year: Option<u32>,
    pub description: String,
    pub genres: Vec<String>,
    pub cast: Vec<String>,
    pub rating: String,
    /// YouTube video ID.
    pub trailer: Option<String>,
    pub poster: Option<String>,
    /// `1x02` to the episode's name.
    #[serde(default)]
    pub episodes: BTreeMap<String, String>,
    /// What happens in an episode, by the same names.
    #[serde(default)]
    pub plots: BTreeMap<String, String>,
}

/// One entry per film, and one per series however many episodes it has.
pub fn key(title: &str, year: Option<u32>, series: bool) -> String {
    let title = title.to_lowercase();
    match (series, year) {
        (true, _) => format!("series:{title}"),
        (false, Some(year)) => format!("movie:{title}:{year}"),
        (false, None) => format!("movie:{title}"),
    }
}

/// What to ask for, read back from a [`key`].
fn wanted(key: &str) -> Option<(bool, &str, Option<u32>)> {
    if let Some(title) = key.strip_prefix("series:") {
        return Some((true, title, None));
    }
    let title = key.strip_prefix("movie:")?;
    Some(match title.rsplit_once(':') {
        Some((name, year)) if year.len() == 4 && year.parse::<u32>().is_ok() => {
            (false, name, year.parse().ok())
        }
        _ => (false, title, None),
    })
}

fn plain(text: &str) -> String {
    text.to_lowercase()
        .replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && *w != "the")
        .collect::<Vec<_>>()
        .join(" ")
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// IDs become part of addresses and file names.
fn imdb(value: &Value) -> Option<String> {
    let id = value["imdb_id"].as_str().or_else(|| value["id"].as_str())?;
    let digits = id.strip_prefix("tt")?;
    ((5..=12).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| id.to_string())
}

fn year(value: &Value) -> Option<u32> {
    // A series gives a range: "2002–2003".
    value["releaseInfo"]
        .as_str()?
        .chars()
        .take(4)
        .collect::<String>()
        .parse()
        .ok()
}

/// The entry that is this film: same words in the title, and the year if known
/// (sources disagree by a year around New Year). Never a mere resemblance.
fn pick<'a>(found: &'a [Value], title: &str, wanted: Option<u32>) -> Option<&'a Value> {
    let title = plain(title);
    let same: Vec<&Value> = found
        .iter()
        .filter(|v| imdb(v).is_some() && v["name"].as_str().is_some_and(|n| plain(n) == title))
        .collect();
    let Some(wanted) = wanted else {
        return same.first().copied();
    };
    let near = |v: &Value| year(v).map(|y| y.abs_diff(wanted));
    same.into_iter()
        .filter(|v| near(v).is_some_and(|d| d <= 1))
        .min_by_key(|v| near(v))
}

/// One text of every episode that has it, by `1x02`.
fn of_episodes(episodes: &[Value], text: &str) -> BTreeMap<String, String> {
    let one = |v: &Value| {
        let words = v[text].as_str().filter(|t| !t.is_empty())?;
        let number = format!("{}x{:02}", v["season"].as_u64()?, v["episode"].as_u64()?);
        Some((number, words.to_string()))
    };
    episodes.iter().filter_map(one).collect()
}

fn parse(value: &Value, series: bool) -> Option<Info> {
    let list = |name: &str| -> Vec<String> {
        let items = value[name].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let items = items.iter().filter_map(Value::as_str).take(6);
        items.map(str::to_string).collect()
    };
    let youtube = |id: &&str| {
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let episodes = value["videos"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    Some(Info {
        imdb: imdb(value)?,
        series,
        title: value["name"].as_str()?.to_string(),
        year: year(value),
        description: value["description"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        genres: list("genres"),
        cast: list("cast"),
        rating: value["imdbRating"].as_str().unwrap_or_default().to_string(),
        trailer: value["trailers"][0]["source"]
            .as_str()
            .filter(youtube)
            .map(str::to_string),
        poster: None,
        episodes: of_episodes(episodes, "name"),
        plots: of_episodes(episodes, "overview"),
    })
}

/// The service answers with JPEG or WebP for the same address.
fn picture(bytes: &[u8]) -> Result<&'static str> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let extension = match reader.format() {
        Some(image::ImageFormat::Jpeg) => "jpg",
        Some(image::ImageFormat::WebP) => "webp",
        Some(image::ImageFormat::Png) => "png",
        _ => return Err(AppError::new("NETWORK", "The poster is not a picture")),
    };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|e| AppError::new("NETWORK", format!("Invalid poster: {e}")))?;
    Ok(extension)
}

/// A title's poster, kept with the other art.
fn poster(cache: &Path, id: &str) -> Result<String> {
    let url = format!("https://images.metahub.space/poster/medium/{id}/img");
    Ok(keep(cache, &format!("film-{id}"), &url)?
        .to_string_lossy()
        .into_owned())
}

/// A picture from the catalogue, downloaded once.
fn keep(cache: &Path, name: &str, url: &str) -> Result<PathBuf> {
    let folder = cache.join("art");
    let file = |extension| folder.join(format!("{name}.{extension}"));
    if let Some(known) = ["jpg", "webp", "png"]
        .map(file)
        .into_iter()
        .find(|f| f.is_file())
    {
        return Ok(known);
    }
    let mut bytes = http::get_anonymous(url)?;
    let file = file(picture(&bytes)?);
    if name.starts_with("logo-") {
        bytes = trimmed(&bytes).unwrap_or(bytes);
    }
    fs::create_dir_all(&folder)?;
    let mut staging = tempfile::NamedTempFile::new_in(&folder)?;
    staging.write_all(&bytes)?;
    staging
        .persist(&file)
        .map_err(|e| AppError::new("IO", e.to_string()))?;
    Ok(file)
}

/// A logo without the empty space around it, so that it lines up with the text below.
fn trimmed(png: &[u8]) -> Option<Vec<u8>> {
    let logo = image::load_from_memory(png).ok()?.to_rgba8();
    let drawn = || logo.enumerate_pixels().filter(|(_, _, p)| p.0[3] > 8);
    let (left, right) = (drawn().map(|p| p.0).min()?, drawn().map(|p| p.0).max()?);
    let (top, bottom) = (drawn().map(|p| p.1).min()?, drawn().map(|p| p.1).max()?);
    let mut out = std::io::Cursor::new(Vec::new());
    image::imageops::crop_imm(&logo, left, top, right - left + 1, bottom - top + 1)
        .to_image()
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

/// Pictures a screen asks for only when it shows them: `back-tt0133093` fills the screen,
/// `logo-tt0133093` is the title as drawn for the film, and `still-tt0903747-3-11` is
/// from episode 11 of season 3.
fn scene(name: &str) -> Option<String> {
    let (kind, rest) = name.split_once('-')?;
    let mut parts = rest.split('-');
    let id = imdb(&serde_json::json!({ "id": parts.next()? }))?;
    let mut number = || parts.next()?.parse::<u16>().ok();
    let url = match kind {
        "back" => format!("https://images.metahub.space/background/medium/{id}/img"),
        "logo" => format!("https://images.metahub.space/logo/medium/{id}/img"),
        "still" => format!(
            "https://episodes.metahub.space/{id}/{}/{}/w780.jpg",
            number()?,
            number()?
        ),
        _ => return None,
    };
    parts.next().is_none().then_some(url)
}

/// The file of such a picture. One that does not exist is not asked for again until
/// Marquee starts the next time.
pub(crate) fn scene_file(cache: &Path, name: &str) -> Option<PathBuf> {
    static MISSING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let missing = || MISSING.lock().unwrap_or_else(|e| e.into_inner());
    let url = scene(name).filter(|_| !missing().contains(name))?;
    match keep(cache, name, &url) {
        Ok(file) => Some(file),
        Err(e) => {
            // Without a connection it may well exist.
            if e.code == "NOT_FOUND" {
                missing().insert(name.into());
            }
            None
        }
    }
}

fn get(path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&http::get_anonymous(&format!(
        "{SOURCE}/{path}"
    ))?)?)
}

/// `None` when the catalogue does not have it; an error only for the network.
fn look_up(cache: &Path, key: &str) -> Result<Option<Info>> {
    let Some((series, title, year)) = wanted(key) else {
        return Ok(None);
    };
    let kind = if series { "series" } else { "movie" };
    let found = get(&format!("catalog/{kind}/top/search={}.json", encode(title)))?;
    let found = found["metas"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let Some(id) = pick(found, title, year).and_then(imdb) else {
        return Ok(None);
    };
    let full = get(&format!("meta/{kind}/{id}.json"))?;
    let Some(mut info) = parse(&full["meta"], series) else {
        return Ok(None);
    };
    info.poster = poster(cache, &info.imdb).ok();
    Ok(Some(info))
}

/// Four at a time: quick for a library, polite to the service.
fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(item) = items.get(at) else { break };
                let result = work(item);
                results
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((at, result));
            });
        }
    });
    let mut results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    results.sort_by_key(|(at, _)| *at);
    results.into_iter().map(|(_, result)| result).collect()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Core {
    /// Everything already looked up, by [`key`].
    pub fn film_infos(&self) -> Result<HashMap<String, Info>> {
        self.with_db(|db| {
            let mut statement = db.conn.prepare(
                "SELECT key,info FROM film_info WHERE info IS NOT NULL AND key NOT LIKE 'popular:%'",
            )?;
            let rows = statement
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows
                .into_iter()
                .filter_map(|(key, info)| Some((key, serde_json::from_str(&info).ok()?)))
                .collect())
        })
    }

    fn save_film_info(&self, key: &str, info: Option<String>) -> Result<()> {
        self.with_db(|db| {
            db.conn.execute(
                "INSERT INTO film_info(key,info,looked) VALUES(?1,?2,?3)
                 ON CONFLICT(key) DO UPDATE SET info=COALESCE(?2,info),looked=?3",
                params![key, info, now()],
            )?;
            Ok(())
        })
    }

    /// Looks up the next few titles and says how many are left. A title nobody
    /// knows is asked for again after a month, a series weekly for new episodes.
    pub fn films_lookup(&self) -> Result<usize> {
        let _one = LOOKUP.lock().unwrap_or_else(|e| e.into_inner());
        let mut due: Vec<String> = self
            .films()?
            .films
            .into_iter()
            .map(|f| f.info_key)
            .collect();
        due.sort();
        due.dedup();
        let known: HashMap<String, (bool, i64)> = self.with_db(|db| {
            let mut statement = db
                .conn
                .prepare("SELECT key,info IS NOT NULL,
                 CASE WHEN key LIKE 'series:%' AND info NOT LIKE '%\"plots\":%' AND looked<?1 THEN 0 ELSE looked END
                 FROM film_info")?;
            let rows =
                statement.query_map([PLOTS_SINCE], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        let now = now();
        due.retain(|key| match known.get(key) {
            None => true,
            Some((false, looked)) => now - looked > 30 * DAY,
            Some((true, looked)) => key.starts_with("series:") && now - looked > 7 * DAY,
        });
        let left = due.len().saturating_sub(BATCH);
        due.truncate(BATCH);
        let cache = &self.paths.cache_dir;
        let results = each(&due, |key| look_up(cache, key));
        let mut failure = None;
        for (key, result) in due.iter().zip(results) {
            match result {
                Ok(info) => {
                    self.save_film_info(key, info.map(|i| serde_json::to_string(&i)).transpose()?)?
                }
                Err(e) => failure = Some(e),
            }
        }
        // Stop rather than ask for the same titles again and again.
        failure.map_or(Ok(left), Err)
    }

    /// What people are watching now, refreshed once a day.
    pub fn films_popular(&self) -> Result<Vec<Info>> {
        let mut popular = Vec::new();
        for (kind, series) in [("movie", false), ("series", true)] {
            let key = format!("popular:{kind}");
            let saved: Option<(String, i64)> = self.with_db(|db| {
                Ok(db
                    .conn
                    .query_row(
                        "SELECT info,looked FROM film_info WHERE key=?1",
                        [&key],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?)
            })?;
            let old = || -> Vec<Info> {
                saved
                    .as_ref()
                    .and_then(|(info, _)| serde_json::from_str(info).ok())
                    .unwrap_or_default()
            };
            if saved.as_ref().is_some_and(|(_, at)| now() - at < DAY) {
                popular.extend(old());
                continue;
            }
            match get(&format!("catalog/{kind}/top.json")) {
                Ok(found) => {
                    let found = found["metas"].as_array().map(Vec::as_slice).unwrap_or(&[]);
                    let mut list: Vec<Info> = found
                        .iter()
                        .filter_map(|v| parse(v, series))
                        .take(POPULAR)
                        .collect();
                    let cache = &self.paths.cache_dir;
                    let posters = each(&list, |i| poster(cache, &i.imdb).ok());
                    for (info, poster) in list.iter_mut().zip(posters) {
                        info.poster = poster;
                    }
                    self.save_film_info(&key, Some(serde_json::to_string(&list)?))?;
                    popular.extend(list);
                }
                // Yesterday's list is better than none.
                Err(e) if saved.is_none() => return Err(e),
                Err(_) => popular.extend(old()),
            }
        }
        Ok(popular)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_read_back_as_what_to_ask_for() {
        for (title, year, series) in [
            ("blade runner 2049", Some(2017), false),
            ("alien: covenant", None, false),
            ("firefly", None, true),
        ] {
            assert_eq!(
                wanted(&key(title, year, series)),
                Some((series, title, year))
            );
        }
        assert_eq!(key("Firefly", Some(2002), true), "series:firefly");
        assert_eq!(encode("a/b é"), "a%2Fb%20%C3%A9");
    }

    #[test]
    fn only_the_same_title_and_year_match() {
        let found = [
            json!({"imdb_id":"tt0083658","name":"Blade Runner","releaseInfo":"1982"}),
            json!({"imdb_id":"tt1856101","name":"Blade Runner 2049","releaseInfo":"2017"}),
            json!({"imdb_id":"../../x","name":"Bad","releaseInfo":"2000"}),
            json!({"imdb_id":"tt0000001","name":"The Fast & Furious","releaseInfo":"2001"}),
            json!({"imdb_id":"tt0000002","name":"Fast and Furious","releaseInfo":"2009"}),
        ];
        let id = |t: &str, y| pick(&found, t, y).and_then(imdb);
        assert_eq!(id("blade runner", None).as_deref(), Some("tt0083658"));
        assert_eq!(
            id("blade runner 2049", Some(2018)).as_deref(),
            Some("tt1856101")
        );
        assert_eq!(id("blade runner", Some(2017)), None);
        assert_eq!(id("bad", None), None);
        assert_eq!(
            id("Fast & Furious", Some(2009)).as_deref(),
            Some("tt0000002")
        );
    }

    #[test]
    fn details_are_read_and_checked() {
        let info = parse(
            &json!({"id":"tt0303461","name":"Firefly","releaseInfo":"2002–2003","description":"Crew.",
                "genres":["Sci-Fi"],"cast":null,"imdbRating":"8.9","trailers":[{"source":"\"><script>"}],
                "videos":[{"season":1,"episode":2,"name":"Bushwhacked","overview":"A drifting ship."},{"season":1,"episode":3,"name":""}]}),
            true,
        )
        .unwrap();
        assert_eq!((info.year, info.trailer), (Some(2002), None));
        assert_eq!(info.episodes.len(), 1);
        assert_eq!(info.episodes["1x02"], "Bushwhacked");
        assert_eq!(info.plots["1x02"], "A drifting ship.");
    }

    #[test]
    fn only_the_catalogues_own_pictures_are_fetched() {
        for (name, end) in [
            ("back-tt0133093", Some("/background/medium/tt0133093/img")),
            ("logo-tt0133093", Some("/logo/medium/tt0133093/img")),
            ("still-tt0903747-3-11", Some("/tt0903747/3/11/w780.jpg")),
            ("still-tt0903747-3", None),
            ("back-tt0133093-1", None),
            ("back-../x", None),
            ("film-tt0133093.webp", None),
        ] {
            let url = scene(name);
            assert_eq!(url.is_some(), end.is_some(), "{name}");
            assert!(end.is_none_or(|end| url.unwrap().ends_with(end)));
        }
        let cache = tempfile::tempdir().unwrap();
        fs::create_dir(cache.path().join("art")).unwrap();
        let known = cache.path().join("art/back-tt0133093.jpg");
        fs::write(&known, "x").unwrap();
        assert_eq!(scene_file(cache.path(), "back-tt0133093"), Some(known));
    }

    #[test]
    fn a_logo_loses_its_empty_border() {
        let mut logo = image::RgbaImage::new(20, 10);
        logo.put_pixel(4, 3, image::Rgba([255; 4]));
        logo.put_pixel(9, 5, image::Rgba([255; 4]));
        let png = |logo: image::RgbaImage| {
            let mut out = std::io::Cursor::new(Vec::new());
            logo.write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let small = image::load_from_memory(&trimmed(&png(logo)).unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (6, 3));
        assert!(trimmed(&png(image::RgbaImage::new(4, 4))).is_none());
    }

    #[test]
    fn posters_are_pictures() {
        let bytes = |format| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(4, 6)
                .write_to(&mut out, format)
                .unwrap();
            out.into_inner()
        };
        assert_eq!(picture(&bytes(image::ImageFormat::Jpeg)).unwrap(), "jpg");
        assert_eq!(picture(&bytes(image::ImageFormat::WebP)).unwrap(), "webp");
        assert_eq!(picture(&bytes(image::ImageFormat::Png)).unwrap(), "png");
        assert!(picture(b"<html>").is_err());
    }

    #[test]
    fn a_miss_keeps_what_was_known() {
        let data = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(data.path().to_path_buf()), false).unwrap();
        let info = Info {
            imdb: "tt0303461".into(),
            ..Info::default()
        };
        let text = serde_json::to_string(&info).unwrap();
        core.save_film_info("series:firefly", Some(text)).unwrap();
        core.save_film_info("series:firefly", None).unwrap();
        core.save_film_info("movie:unknown", None).unwrap();
        let infos = core.film_infos().unwrap();
        assert_eq!((infos.len(), &infos["series:firefly"]), (1, &info));
    }

    #[test]
    fn work_keeps_its_order() {
        let items: Vec<usize> = (0..50).collect();
        assert_eq!(
            each(&items, |i| i * 2),
            items.iter().map(|i| i * 2).collect::<Vec<_>>()
        );
    }
}
