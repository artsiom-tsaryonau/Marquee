//! Small copies of large game covers, for the cards in lists. The originals stay as they
//! are; a game's own page shows those.
use crate::model::CoreEvent;
use crate::sessions::EventSink;
use crate::Core;
use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// Enough for a card on a dense screen and on Big Screen.
const WIDTH: u32 = 480;
const HEIGHT: u32 = 720;
/// Smaller covers are shown as they are; a copy would save little.
const LARGE: u32 = 800;
pub(crate) const FOLDER: &str = "small";

fn place(cover: &Path) -> Option<PathBuf> {
    let name = cover.file_name()?.to_str()?;
    Some(cover.parent()?.join(FOLDER).join(format!("{name}.jpg")))
}

fn changed(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

/// The small copy, if there is one and the cover has not changed since.
pub(crate) fn of(cover: &Path) -> Option<PathBuf> {
    let small = place(cover)?;
    (changed(&small)? >= changed(cover)?).then_some(small)
}

/// Makes the copy if it is worth it. Pictures with see-through parts stay as they are.
fn make(cover: &Path) -> Option<PathBuf> {
    let open = || {
        let file = BufReader::new(fs::File::open(cover).ok()?);
        image::ImageReader::new(file).with_guessed_format().ok()
    };
    let (width, height) = open()?.into_dimensions().ok()?;
    if width.max(height) <= LARGE {
        return None;
    }
    let mut reader = open()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    if picture.color().has_alpha() && picture.to_rgba8().pixels().any(|p| p[3] < 250) {
        return None;
    }
    let picture = picture
        .resize(WIDTH, HEIGHT, image::imageops::FilterType::CatmullRom)
        .to_rgb8();
    let small = place(cover)?;
    let folder = small.parent()?;
    fs::create_dir_all(folder).ok()?;
    let mut part = tempfile::NamedTempFile::new_in(folder).ok()?;
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut part, 86)
        .encode_image(&picture)
        .ok()?;
    part.flush().ok()?;
    part.persist(&small).ok()?;
    Some(small)
}

impl Core {
    /// One look at all covers; `seen` holds those that were looked at before.
    fn small_covers(&self, seen: &mut HashMap<PathBuf, SystemTime>) -> usize {
        let covers = self.with_db(|db| db.list_cover_paths()).unwrap_or_default();
        let mut made = 0;
        for cover in covers.into_iter().map(|(_, path)| PathBuf::from(path)) {
            let Some(time) = changed(&cover) else {
                continue;
            };
            if seen.get(&cover) == Some(&time) {
                continue;
            }
            made += usize::from(of(&cover).is_none() && make(&cover).is_some());
            seen.insert(cover, time);
        }
        made
    }

    /// Keeps the small copies up to date while the library is open.
    pub fn start_small_covers(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut seen = HashMap::new();
            // The first page comes first.
            std::thread::sleep(Duration::from_secs(3));
            while let Some(core) = weak.upgrade() {
                if core.small_covers(&mut seen) > 0 {
                    core.events.emit(CoreEvent::LibraryChanged);
                }
                drop(core);
                std::thread::sleep(Duration::from_secs(60));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_covers_get_a_small_copy_that_follows_them() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, picture: image::DynamicImage| {
            let path = dir.path().join(name);
            picture.save(&path).unwrap();
            path
        };
        let large = put("a.png", image::DynamicImage::new_rgb8(1000, 1500));
        assert!(of(&large).is_none());
        let small = make(&large).unwrap();
        assert_eq!(of(&large), Some(small.clone()));
        assert_eq!(image::image_dimensions(&small).unwrap(), (480, 720));
        // A cover that was replaced is not shown with its old picture.
        let later = SystemTime::now() + Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&large)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(of(&large).is_none());

        let usual = put("b.png", image::DynamicImage::new_rgb8(600, 800));
        assert!(make(&usual).is_none());
        let clear = put("c.png", image::DynamicImage::new_rgba8(900, 900));
        assert!(make(&clear).is_none());
        let broken = dir.path().join("d.png");
        fs::write(&broken, b"not a picture").unwrap();
        assert!(make(&broken).is_none() && of(&broken).is_none());
    }
}
