//! Subtitles written from a film's speech, on this computer.
//!
//! whisper.cpp with OpenAI's large-v3-turbo model writes about four times faster than
//! the film plays, on part of the processor: the graphics card stays free for the film
//! or a game. The player shows lines as they are written, so watching can start at once.
use crate::{
    error::{AppError, Result},
    films::{err, input, tool},
    Core,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        mpsc::{self, RecvTimeoutError},
        Arc,
    },
    time::Duration,
};

const WHISPER: &str = "b5907";
/// What is downloaded on first use: file, address, SHA-256 and size.
const PARTS: [(&str, &str, &str, u64); 3] = [
    (
        "whisper.tar.gz",
        "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-ubuntu-x64.tar.gz",
        "a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd",
        16 << 20,
    ),
    (
        "speech.bin",
        "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v6.2.0.bin",
        "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
        4 << 20,
    ),
    (
        "model.bin",
        "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
        "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        700 << 20,
    ),
];
/// Three-letter codes of film tracks, as whisper names them. Others are detected.
const LANGUAGES: &str = "eng en jpn ja ger de deu de fre fr fra fr spa es ita it por pt rus ru ukr uk pol pl cze cs ces cs slo sk slk sk hun hu rum ro ron ro bul bg srp sr hrv hr gre el ell el tur tr ara ar heb he hin hi chi zh zho zh kor ko vie vi tha th ind id dut nl nld nl swe sv nor no dan da fin fi est et lav lv lit lt cat ca";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cue {
    start: f64,
    end: f64,
    text: String,
}

/// Written subtitles, as kept in `<data>/film-subtitles/<film>.json`.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Written {
    /// Of the film file; another file under the same name needs new subtitles.
    size: u64,
    sound: Option<usize>,
    cues: Vec<Cue>,
}

#[derive(Default)]
pub(crate) struct SpeechJob {
    film: String,
    running: bool,
    cancel: bool,
    message: String,
    error: String,
    /// The film's second that has been written up to.
    reached: f64,
    written: Written,
}

#[derive(Serialize, Default)]
pub struct Speech {
    /// Lines exist, or are on their way.
    pub available: bool,
    pub running: bool,
    /// Another film is being written now.
    pub busy: bool,
    pub message: String,
    pub error: String,
    pub reached: f64,
    /// Changes when the lines start over, so a reader knows to forget the old ones.
    pub sound: Option<usize>,
    pub total: usize,
    /// The lines from the asked one on.
    pub cues: Vec<Cue>,
}

/// Ends the process however the job ends.
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Low priority, and never left behind when Marquee closes.
fn quietly(command: &mut Command) -> &mut Command {
    // Only async-signal-safe calls between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setpriority(libc::PRIO_PROCESS, 0, 15);
            #[cfg(target_os = "linux")]
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        })
    }
}

/// Letters in one line of a subtitle; a subtitle has at most two.
const LINE: usize = 42;

/// `[00:01:02.110 --> 00:01:08.860]  Text` from whisper's output.
fn parse_line(line: &str) -> Option<Cue> {
    let (times, text) = line.trim().strip_prefix('[')?.split_once(']')?;
    let (start, end) = times.split_once("-->")?;
    let seconds = |time: &str| -> Option<f64> {
        time.trim().split(':').try_fold(0.0, |total, part| {
            Some(total * 60.0 + part.parse::<f64>().ok().filter(|n| *n >= 0.0)?)
        })
    };
    let (start, end, text) = (seconds(start)?, seconds(end)?, text.trim());
    (!text.is_empty() && end > start).then(|| Cue {
        start,
        end,
        text: two_lines(text),
    })
}

/// A long line broken at the space nearest its middle, as film subtitles are.
fn two_lines(text: &str) -> String {
    let length = text.chars().count();
    let middle = text
        .char_indices()
        .enumerate()
        .filter(|(_, (_, letter))| *letter == ' ')
        .min_by_key(|(position, _)| position.abs_diff(length / 2));
    match middle {
        Some((_, (at, _))) if length > LINE => format!("{}\n{}", &text[..at], &text[at + 1..]),
        _ => text.to_string(),
    }
}

fn language(tag: &str) -> &'static str {
    let tag = tag.trim();
    let mut words = LANGUAGES.split(' ');
    while let (Some(three), Some(two)) = (words.next(), words.next()) {
        if tag.eq_ignore_ascii_case(three) || tag.eq_ignore_ascii_case(two) {
            return two;
        }
    }
    "auto"
}

impl Core {
    fn speech_job(&self) -> std::sync::MutexGuard<'_, SpeechJob> {
        self.film_speech.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn speech_file(&self, id: &str) -> PathBuf {
        self.paths
            .data_dir
            .join("film-subtitles")
            .join(format!("{id}.json"))
    }

    /// What has been written for a film, with the lines from number `after` on.
    pub fn film_speech(&self, id: &str, after: usize) -> Result<Speech> {
        let path = self.film_path(id)?;
        let view = |written: &Written| Speech {
            available: true,
            sound: written.sound,
            total: written.cues.len(),
            cues: written.cues.get(after..).unwrap_or_default().to_vec(),
            ..Default::default()
        };
        let job = self.speech_job();
        if job.film == id && (job.running || !job.error.is_empty()) {
            return Ok(Speech {
                available: job.running,
                running: job.running,
                message: job.message.clone(),
                error: job.error.clone(),
                reached: job.reached,
                ..view(&job.written)
            });
        }
        let busy = job.running;
        drop(job);
        let size = fs::metadata(&path)?.len();
        let saved = fs::read(self.speech_file(id))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Written>(&bytes).ok())
            .filter(|written| written.size == size);
        Ok(Speech {
            busy,
            ..saved.as_ref().map(view).unwrap_or_default()
        })
    }

    pub fn film_speech_stop(&self) -> Result<()> {
        self.speech_job().cancel = true;
        Ok(())
    }

    /// Writes subtitles in the background, from the chosen sound or the first one.
    pub fn film_speech_start(self: &Arc<Self>, id: &str, sound: Option<usize>) -> Result<()> {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return Err(err("Subtitles from speech need a 64-bit Linux computer"));
        }
        let path = self.film_path(id)?;
        let tracks = self.film_tracks(id)?.audio;
        let track = match sound {
            Some(sound) => tracks.iter().find(|t| t.id == sound),
            None => tracks.first(),
        }
        .ok_or_else(|| err("This film has no such sound"))?;
        let (stream, spoken) = (track.id, language(&track.language));
        let written = Written {
            size: fs::metadata(&path)?.len(),
            sound: Some(stream),
            cues: Vec::new(),
        };
        {
            let mut job = self.speech_job();
            if job.running {
                return Err(err("Subtitles for another film are being written"));
            }
            *job = SpeechJob {
                film: id.into(),
                running: true,
                message: "Preparing…".into(),
                written,
                ..Default::default()
            };
        }
        let (core, id) = (self.clone(), id.to_string());
        std::thread::spawn(move || {
            let work =
                std::panic::AssertUnwindSafe(|| core.write_speech(&id, &path, stream, spoken));
            let result = std::panic::catch_unwind(work)
                .unwrap_or_else(|_| Err(err("Writing subtitles stopped unexpectedly")));
            let mut job = core.speech_job();
            job.running = false;
            job.message.clear();
            // Stopping is a choice, not a failure.
            if let (Err(failure), false) = (result, job.cancel) {
                job.error = failure.message;
            }
        });
        Ok(())
    }

    fn write_speech(&self, id: &str, film: &Path, stream: usize, spoken: &str) -> Result<()> {
        let tools = self.speech_tools()?;
        let folder = self.paths.data_dir.join("film-subtitles");
        fs::create_dir_all(&folder)?;
        let work = tempfile::tempdir_in(&folder)?;
        let sound = work.path().join("sound.wav");
        self.speech_job().message = "Reading the film's sound…".into();
        let mut extract = Process(
            quietly(
                Command::new(tool(&self.paths.data_dir, "ffmpeg")?)
                    .args(["-v", "error", "-nostdin", "-protocol_whitelist", "file"])
                    .arg("-i")
                    .arg(input(film))
                    .args(["-map", &format!("0:{stream}")])
                    // Its first sample is the film's first moment, even when sound starts late.
                    .args(["-af", "aresample=async=1:first_pts=0"])
                    .args(["-ac", "1", "-ar", "16000"])
                    .arg(&sound),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
        );
        let status = loop {
            if let Some(status) = extract.0.try_wait()? {
                break status;
            }
            self.speech_cancelled()?;
            std::thread::sleep(Duration::from_millis(200));
        };
        if !status.success() {
            return Err(err("The film's sound could not be read"));
        }
        self.speech_job().message = "Listening…".into();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get() / 4);
        let mut whisper = Process(
            quietly(
                Command::new(tools.join("bin/whisper-cli"))
                    .env("LD_LIBRARY_PATH", tools.join("bin"))
                    .arg("-m")
                    .arg(tools.join("model.bin"))
                    .arg("-vm")
                    .arg(tools.join("speech.bin"))
                    .arg("-f")
                    .arg(&sound)
                    // Without memory of earlier lines one mistake cannot repeat for minutes.
                    .args(["--vad", "-np", "-sns", "-mc", "0", "-l", spoken])
                    .args(["-sow", "-ml", &(2 * LINE).to_string()])
                    .args(["-t", &threads.clamp(2, 12).to_string()]),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?,
        );
        let output = whisper
            .0
            .stdout
            .take()
            .ok_or_else(|| err("The speech program gave no output"))?;
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(|l| l.ok()) {
                if send.send(line).is_err() {
                    return;
                }
            }
        });
        loop {
            self.speech_cancelled()?;
            match receive.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => {
                    if let Some(cue) = parse_line(&line) {
                        let mut job = self.speech_job();
                        job.message.clear();
                        job.reached = cue.end;
                        job.written.cues.push(cue);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if !whisper.0.wait()?.success() {
            return Err(err("The speech program stopped early"));
        }
        let bytes = serde_json::to_vec(&self.speech_job().written)?;
        let mut file = tempfile::NamedTempFile::new_in(&folder)?;
        std::io::Write::write_all(&mut file, &bytes)?;
        file.persist(self.speech_file(id))
            .map_err(|e| AppError::from(e.error))?;
        Ok(())
    }

    fn speech_cancelled(&self) -> Result<()> {
        if self.speech_job().cancel {
            return Err(err("Stopped"));
        }
        Ok(())
    }

    /// The program and its model (560 MB), downloaded on first use.
    fn speech_tools(&self) -> Result<PathBuf> {
        let parent = self.paths.data_dir.join("film-tools");
        let dir = parent.join(format!("whisper-{WHISPER}"));
        if dir.is_dir() {
            return Ok(dir);
        }
        fs::create_dir_all(&parent)?;
        let work = tempfile::tempdir_in(&parent)?;
        let out = work.path().join("out");
        fs::create_dir(&out)?;
        for (name, url, sha256, max) in PARTS {
            crate::http::download_verified(
                url,
                sha256,
                &crate::http::UrlRule::Exact(url),
                &out.join(name),
                max,
                Duration::from_secs(3600),
                |bytes| {
                    self.speech_job().message =
                        format!("Downloading the speech model, once: {} MB", bytes >> 20);
                    self.speech_cancelled()
                },
            )?;
            if name == PARTS[0].0 {
                // Its libraries are links to each other, which is fine from a file whose
                // checksum is fixed above; tar keeps everything inside the folder.
                let archive = fs::File::open(out.join(name))?;
                tar::Archive::new(flate2::read::GzDecoder::new(archive)).unpack(&out)?;
                fs::rename(out.join("whisper-bin-ubuntu-x64"), out.join("bin"))?;
                fs::remove_file(out.join(name))?;
            }
        }
        // Published whole or not at all, so an existing folder is a complete one.
        fs::rename(&out, &dir)?;
        Ok(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_give_times_and_text() {
        let cue = parse_line("[00:01:02.110 --> 01:00:08.860]   This is [not] a test.").unwrap();
        assert_eq!((cue.start, cue.end), (62.11, 3608.86));
        assert_eq!(cue.text, "This is [not] a test.");
        for bad in [
            "",
            "whisper_init: loading",
            "[00:00:02.000 --> 00:00:01.000] back",
            "[00:00:01.000 --> 00:00:02.000]  ",
            "[a --> b] text",
        ] {
            assert_eq!(parse_line(bad), None, "{bad}");
        }
    }

    #[test]
    fn long_lines_break_near_the_middle() {
        assert_eq!(
            two_lines("Saved queries are files in Git."),
            "Saved queries are files in Git."
        );
        assert_eq!(
            two_lines(
                "The cluster refuses any of my own images without that signature, so nothing runs"
            ),
            "The cluster refuses any of my own images\nwithout that signature, so nothing runs"
        );
        let unbroken = "知".repeat(60);
        assert_eq!(two_lines(&unbroken), unbroken);
    }

    #[test]
    fn track_languages_become_whispers() {
        assert_eq!(language("ger"), "de");
        assert_eq!(language("JPN"), "ja");
        assert_eq!(language("en"), "en");
        assert_eq!(language("und"), "auto");
        assert_eq!(language(""), "auto");
    }
}
