//! Small pictures of a film, shown while its owner looks for a place in it.
//!
//! A sheet holds [`ACROSS`] by [`DOWN`] of them, one for every [`EVERY`] seconds. It is
//! made when a player first asks for it: only key frames are read, so ten minutes of
//! film take about a second.
use crate::{
    error::Result,
    films::{err, input, tool},
    Core,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::UNIX_EPOCH,
};

const EVERY: u32 = 10;
const ACROSS: u32 = 10;
const DOWN: u32 = 6;
const SECONDS: u32 = EVERY * ACROSS * DOWN;
/// All sheets together, about two thousand hours of film.
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// One at a time: they must not slow down the film itself.
static MAKING: Mutex<()> = Mutex::new(());

/// A name that changes with the file, for what is derived from it.
pub(crate) fn mark(path: &Path, id: &str) -> Result<String> {
    let changed = fs::metadata(crate::dvd::file(path))?.modified()?;
    let seconds = changed
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Ok(format!("{id}-{seconds}"))
}

/// Deletes the oldest files until the folder is small enough again.
pub(crate) fn prune(folder: &Path, most: u64) -> Result<()> {
    let mut files: Vec<_> = fs::read_dir(folder)?
        .flatten()
        .filter_map(|e| {
            e.metadata()
                .ok()
                .map(|m| (m.modified().ok(), m.len(), e.path()))
        })
        .collect();
    let mut bytes: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, size, path) in files {
        if bytes <= most {
            break;
        }
        fs::remove_file(path)?;
        bytes -= size;
    }
    Ok(())
}

impl Core {
    /// The JPEG with the pictures from `sheet * 600` seconds on.
    pub fn film_previews(&self, id: &str, sheet: u32) -> Result<Vec<u8>> {
        let source = self.film_source(id)?;
        let start = sheet
            .checked_mul(SECONDS)
            .ok_or_else(|| err("Invalid position"))?;
        if f64::from(start) >= source.duration {
            return Err(err("The film ends before this"));
        }
        let length = SECONDS.to_string();
        self.film_picture(
            id,
            &source,
            &sheet.to_string(),
            &[
                "-skip_frame",
                "nokey",
                "-ss",
                &start.to_string(),
                "-t",
                &length,
            ],
            &format!("fps=1/{EVERY}:start_time=0,scale=240:-2"),
            &format!(",tile={ACROSS}x{DOWN}"),
        )
    }

    /// One picture from the first third, for a list. The very beginning is often black.
    pub fn film_still(&self, id: &str) -> Result<Vec<u8>> {
        let source = self.film_source(id)?;
        let at = format!("{:.2}", (source.duration * 0.3).min(60.0));
        let scale = "scale=480:-2";
        self.film_picture(id, &source, "still", &["-ss", &at], scale, "")
    }

    /// A picture kept in the cache as `name`: what `place` reads, through the filters in
    /// `first`, made SDR, then through `last`.
    fn film_picture(
        &self,
        id: &str,
        source: &crate::films::Source,
        name: &str,
        place: &[&str],
        first: &str,
        last: &str,
    ) -> Result<Vec<u8>> {
        let path = PathBuf::from(&source.path);
        let folder = self.paths.cache_dir.join("film-previews");
        let file = folder.join(format!("{}-{name}.jpg", mark(&path, id)?));
        let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(known) = fs::read(&file) {
            return Ok(known);
        }
        let hdr = if source.hdr {
            ",tonemapx=t=bt709:m=bt709:p=bt709:format=yuv420p"
        } else {
            ""
        };
        let ffmpeg = tool(&self.paths.data_dir, "ffmpeg")?;
        let mut make = marquee_platform::Limited::gentle(&ffmpeg, 60);
        make.command()
            .args([
                "-v",
                "error",
                "-nostdin",
                "-protocol_whitelist",
                "file,pipe",
            ])
            .args(place)
            .args(input(&path))
            .args(["-map", "0:v:0", "-vf"])
            .arg(format!("{first}{hdr},format=yuvj420p{last}"))
            .args(["-frames:v", "1", "-q:v", "6", "-f", "mjpeg", "pipe:1"]);
        let made = make.output()?.stdout;
        if made.is_empty() {
            return Err(err("No pictures could be made from this film"));
        }
        fs::create_dir_all(&folder)?;
        fs::write(&file, &made)?;
        prune(&folder, MAX_BYTES)?;
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_pictures_go_first() {
        let folder = tempfile::tempdir().unwrap();
        for (age, name) in ["new", "middle", "old"].iter().enumerate() {
            let path = folder.path().join(name);
            fs::write(&path, [0; 10]).unwrap();
            let time = UNIX_EPOCH + std::time::Duration::from_secs(1000 - age as u64);
            fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(time)
                .unwrap();
        }
        prune(folder.path(), 20).unwrap();
        assert!(!folder.path().join("old").exists());
        assert!(folder.path().join("middle").exists() && folder.path().join("new").exists());
    }
}
