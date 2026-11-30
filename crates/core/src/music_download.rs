//! Explicit, one-video audio acquisition into the existing local music library.
use crate::{
    error::{AppError, Result},
    Core,
};
use serde::Serialize;
use std::os::unix::process::CommandExt;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Default, Serialize)]
pub(crate) struct AudioDownload {
    pub running: bool,
    pub album_id: String,
    pub title: String,
    pub message: String,
    pub added: Option<usize>,
    pub error: Option<AppError>,
    #[serde(skip)]
    cancel: bool,
    #[serde(skip)]
    importing: bool,
}
fn error(message: &str) -> AppError {
    AppError::new("MUSIC_DOWNLOAD", message)
}

// Kill the whole subprocess group, including an active ffmpeg conversion.
struct Process(std::process::Child);
impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            }
        }
        let _ = self.0.wait();
    }
}
fn arguments(url: &str, output: &Path) -> Vec<String> {
    let mut args = [
        "--ignore-config",
        "--no-cookies",
        "--no-cache-dir",
        "--no-plugin-dirs",
        "--no-remote-components",
        "--js-runtimes",
        "node",
        "--no-playlist",
        "--socket-timeout",
        "15",
        "--retries",
        "1",
        "--extractor-retries",
        "1",
        "--max-filesize",
        "512M",
        "--format",
        "bestaudio/best",
        "--extract-audio",
        "--audio-format",
        "mp3",
        "--audio-quality",
        "192K",
        "--embed-metadata",
        "--embed-thumbnail",
        "--convert-thumbnails",
        "jpg",
        "--no-progress",
        "--output",
    ]
    .map(String::from)
    .to_vec();
    args.push(output.join("track.%(ext)s").to_string_lossy().into_owned());
    args.extend(["--".into(), url.into()]);
    args
}
fn staged_files(directory: &Path) -> Result<Vec<PathBuf>> {
    let mut total = 0u64;
    let mut files = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(err.into()),
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(error("Unexpected audio download output"));
        }
        total = total.saturating_add(metadata.len());
        if total > 1024 * 1024 * 1024 {
            return Err(error("Audio download exceeded the 1 GiB working limit"));
        }
        if path.file_name().is_some_and(|name| name == "track.mp3") && metadata.len() > 0 {
            files.push(path);
        }
    }
    Ok(files)
}
impl Core {
    pub fn music_audio_status(&self) -> serde_json::Value {
        serde_json::to_value(
            self.music_download
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        )
        .unwrap_or_default()
    }
    pub fn music_audio_cancel(&self) -> Result<()> {
        let mut job = self
            .music_download
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if job.importing {
            return Err(error("The completed audio is being added to the library"));
        }
        if job.running {
            job.cancel = true;
            job.message = "Cancelling audio download…".into();
        }
        Ok(())
    }
    pub fn music_audio_start(self: &Arc<Self>, album: &str, url: &str, title: &str) -> Result<()> {
        let url = crate::music_discovery::canonical_source(url)?;
        if !url.starts_with("https://www.youtube.com/watch?v=") {
            return Err(error(
                "Choose an individual video from the soundtrack preview",
            ));
        }
        let title: String = title
            .chars()
            .filter(|c| !c.is_control())
            .take(300)
            .collect();
        if title.trim().is_empty() {
            return Err(error("Choose a track with a title"));
        }
        self.with_db(|db| {
            let exists: bool = db.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM music_albums WHERE id=?1)",
                [album],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(error("Select an existing soundtrack"));
            }
            Ok(())
        })?;
        {
            let mut job = self
                .music_download
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if job.running {
                return Err(error("Another soundtrack audio download is running"));
            }
            *job = AudioDownload {
                running: true,
                album_id: album.into(),
                title,
                message: "Preparing audio download…".into(),
                ..Default::default()
            };
        }
        let core = Arc::clone(self);
        let album = album.to_owned();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                core.run_music_audio(&album, &url)
            }))
            .unwrap_or_else(|_| Err(error("Audio download stopped unexpectedly")));
            let mut job = core
                .music_download
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            job.running = false;
            job.importing = false;
            match result {
                Ok(added) => {
                    job.added = Some(added);
                    job.message = if added > 0 {
                        "Audio added to your soundtrack"
                    } else {
                        "This audio is already in your soundtrack"
                    }
                    .into();
                }
                Err(failure) => {
                    job.message = if job.cancel {
                        "Audio download cancelled"
                    } else {
                        "Audio download failed"
                    }
                    .into();
                    job.error = Some(failure);
                }
            }
        });
        Ok(())
    }
    fn run_music_audio(&self, album: &str, url: &str) -> Result<usize> {
        // Check the conversion dependency before installing a helper or downloading media.
        if !Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Err(error(
                "Install ffmpeg on the Marquee computer to download soundtrack audio",
            ));
        }
        let helper = crate::music_discovery::helper(&self.paths.data_dir)?;
        self.acquire_music_audio(album, url, &helper)
    }
    fn acquire_music_audio(&self, album: &str, url: &str, helper: &Path) -> Result<usize> {
        if self
            .music_download
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancel
        {
            return Err(error("Audio download cancelled"));
        }
        let staging = self.paths.data_dir.join("music-downloads");
        fs::create_dir_all(&staging)?;
        let directory = tempfile::tempdir_in(&staging)?;
        let stderr = tempfile::tempfile()?;
        let mut child = Process(
            Command::new(helper)
                .args(arguments(url, directory.path()))
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(stderr.try_clone()?))
                .spawn()?,
        );
        let started = Instant::now();
        loop {
            {
                let mut job = self
                    .music_download
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if job.cancel {
                    return Err(error("Audio download cancelled"));
                }
                job.message = "Downloading and preparing MP3 audio…".into();
            }
            if started.elapsed() > Duration::from_secs(15 * 60)
                || stderr.metadata()?.len() > 256 * 1024
            {
                return Err(error("Audio download exceeded its time or output limit"));
            }
            staged_files(directory.path())?;
            if let Some(status) = child.0.try_wait()? {
                if !status.success() {
                    return Err(error("Could not download this audio. The source may be unavailable or restricted. Open it in YouTube or retry."));
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let files = staged_files(directory.path())?;
        if files.len() != 1 {
            return Err(error("The source did not produce an MP3 audio file"));
        }
        {
            let mut job = self
                .music_download
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if job.cancel {
                return Err(error("Audio download cancelled"));
            }
            job.importing = true;
            job.message = "Adding audio to your soundtrack…".into();
        }
        self.music_import(album, files)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn prepared_audio_is_imported_with_tags_and_staging_is_cleaned_after_failure() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(dir.path().join("library")), true).unwrap();
        let album = core
            .music_save_album(crate::music::AlbumDraft {
                game_key: "sonic".into(),
                album_id: None,
                title: "Soundtrack".into(),
                artist: String::new(),
                source_url: String::new(),
            })
            .unwrap();
        let helper = dir.path().join("helper");
        fs::write(
            dir.path().join("fixture.mp3"),
            crate::music_metadata::tests::tagged_mp3("Opening Theme"),
        )
        .unwrap();
        fs::write(&helper,"#!/bin/sh\nwhile [ \"$1\" != \"--output\" ]; do shift; done\ncp \"$(dirname \"$0\")/fixture.mp3\" \"$(dirname \"$2\")/track.mp3\"\n").unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            core.acquire_music_audio(
                &album,
                "https://www.youtube.com/watch?v=abcdefghijk",
                &helper
            )
            .unwrap(),
            1
        );
        assert_eq!(
            core.music_albums(Some("sonic")).unwrap()[0].tracks[0].title,
            "Opening Theme"
        );
        assert_eq!(
            core.acquire_music_audio(
                &album,
                "https://www.youtube.com/watch?v=abcdefghijk",
                &helper
            )
            .unwrap(),
            0
        );
        fs::write(&helper, "#!/bin/sh\nexit 1\n").unwrap();
        assert!(core
            .acquire_music_audio(
                &album,
                "https://www.youtube.com/watch?v=abcdefghijk",
                &helper
            )
            .is_err());
        assert_eq!(
            fs::read_dir(core.paths.data_dir.join("music-downloads"))
                .unwrap()
                .count(),
            0
        );
        assert_eq!(core.music_albums(Some("sonic")).unwrap()[0].tracks.len(), 1);
    }
    #[test]
    fn cancellation_stops_preparation_without_publishing_a_track() {
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(dir.path().join("library")), true).unwrap());
        let album = core
            .music_save_album(crate::music::AlbumDraft {
                game_key: String::new(),
                album_id: None,
                title: "Soundtrack".into(),
                artist: String::new(),
                source_url: String::new(),
            })
            .unwrap();
        let helper = dir.path().join("helper");
        fs::write(
            &helper,
            "#!/bin/sh\ntouch \"$(dirname \"$0\")/started\"\nsleep 30 &\nwait\n",
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        core.music_download.lock().unwrap().running = true;
        let worker = Arc::clone(&core);
        let started = Instant::now();
        let task = std::thread::spawn(move || {
            worker.acquire_music_audio(
                &album,
                "https://www.youtube.com/watch?v=abcdefghijk",
                &helper,
            )
        });
        while !dir.path().join("started").exists() && started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        core.music_audio_cancel().unwrap();
        assert!(task.join().unwrap().is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(core.music_albums(None).unwrap()[0].tracks.is_empty());
        assert_eq!(
            fs::read_dir(core.paths.data_dir.join("music-downloads"))
                .unwrap()
                .count(),
            0
        );
    }
    #[test]
    fn download_is_one_video_with_embedded_metadata_and_bounded_output() {
        let args = arguments(
            "https://www.youtube.com/watch?v=abcdefghijk",
            Path::new("/tmp/audio"),
        );
        for required in [
            "--ignore-config",
            "--no-cookies",
            "--no-playlist",
            "--extract-audio",
            "--embed-metadata",
            "--embed-thumbnail",
            "--max-filesize",
        ] {
            assert!(args.contains(&required.into()));
        }
        assert_eq!(
            &args[args.len() - 2..],
            ["--", "https://www.youtube.com/watch?v=abcdefghijk"]
        );
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("track.mp3"), b"audio").unwrap();
        assert_eq!(staged_files(dir.path()).unwrap().len(), 1);
        std::os::unix::fs::symlink("track.mp3", dir.path().join("unexpected")).unwrap();
        assert!(staged_files(dir.path()).is_err());
    }
    #[test]
    fn invalid_sources_and_missing_albums_do_not_start_a_job() {
        let dir = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::open_isolated(Some(dir.path().join("library")), true).unwrap());
        for url in [
            "file:///tmp/music",
            "https://www.youtube.com/playlist?list=PL1234567890",
            "https://www.youtube.com/watch?v=abcdefghijk",
        ] {
            assert!(core.music_audio_start("missing", url, "Track").is_err());
        }
        assert_eq!(core.music_audio_status()["running"], false);
    }
}
