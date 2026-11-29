//! One backend per library.
//!
//! Only one process may open a library. This lets a second start reach the one
//! that has it instead of failing: the owner listens on a private socket and
//! answers two requests. `web` returns the address of its web UI (starting it if
//! needed), so a browser shows the same live library. `yield` asks a window-less
//! web owner to exit, so the desktop app can take the library over on the same
//! port. Anyone who can open the socket already runs as this user.

use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Web,
    Yield,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Reply {
    /// The owner's web UI, with its sign-in token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// For `yield`: the owner is exiting and had served on this port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yielded_port: Option<u16>,
    /// Why the owner will not do it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

pub struct Answer {
    pub reply: Reply,
    /// Run once the reply has been sent (a yielding owner exits here).
    pub then: Option<Box<dyn FnOnce() + Send>>,
}

impl From<Reply> for Answer {
    fn from(reply: Reply) -> Self {
        Self { reply, then: None }
    }
}

/// The data folder `Core::open` would use for the same argument.
pub fn data_dir(data_dir: Option<PathBuf>) -> Result<PathBuf> {
    Ok(crate::paths::Paths::resolve(data_dir)?.data_dir)
}

/// The socket for a library: in the user's runtime folder, because a data folder
/// path can be longer than a socket name may be.
pub fn socket_path(data_dir: &Path) -> Result<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| AppError::new("OWNER", "XDG_RUNTIME_DIR is not set"))?;
    let data = std::fs::canonicalize(data_dir)?;
    let digest = format!("{:x}", Sha256::digest(data.as_os_str().as_encoded_bytes()));
    Ok(runtime.join(format!("marquee-{}.sock", &digest[..16])))
}

/// Answer requests for the library at `data_dir`. Call only while holding it: a
/// socket left by an earlier owner is replaced.
pub fn listen(
    data_dir: &Path,
    answer: impl Fn(Request) -> Answer + Send + Sync + 'static,
) -> Result<()> {
    let path = socket_path(data_dir)?;
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    let answer = Arc::new(answer);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let answer = Arc::clone(&answer);
            thread::spawn(move || serve(stream, answer.as_ref()));
        }
    });
    Ok(())
}

fn serve(stream: UnixStream, answer: &dyn Fn(Request) -> Answer) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    let Ok(reading) = stream.try_clone() else {
        return;
    };
    if BufReader::new(std::io::Read::take(reading, 64))
        .read_line(&mut line)
        .is_err()
    {
        return;
    }
    let request = match line.trim() {
        "web" => Request::Web,
        "yield" => Request::Yield,
        _ => return,
    };
    let Answer { reply, then } = answer(request);
    let mut stream = stream;
    let sent = serde_json::to_writer(&mut stream, &reply).is_ok() && stream.flush().is_ok();
    drop(stream);
    if let (true, Some(then)) = (sent, then) {
        then();
    }
}

/// Ask the owner of the library at `data_dir`. `None` when nobody answers, as
/// when a command-line launch holds the library.
pub fn ask(data_dir: &Path, request: Request) -> Option<Reply> {
    let mut stream = UnixStream::connect(socket_path(data_dir).ok()?).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .ok()?;
    let word = match request {
        Request::Web => "web\n",
        Request::Yield => "yield\n",
    };
    stream.write_all(word.as_bytes()).ok()?;
    serde_json::from_reader(stream).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_second_start_reaches_the_owner() {
        if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            return;
        }
        let data = tempfile::tempdir().unwrap();
        assert_eq!(ask(data.path(), Request::Web), None);
        let (done, yielded) = mpsc::channel();
        listen(data.path(), move |request| match request {
            Request::Web => Reply {
                url: Some("http://127.0.0.1:1/#token=t".into()),
                ..Reply::default()
            }
            .into(),
            Request::Yield => {
                let done = done.clone();
                Answer {
                    reply: Reply {
                        yielded_port: Some(1),
                        ..Reply::default()
                    },
                    then: Some(Box::new(move || done.send(()).unwrap())),
                }
            }
        })
        .unwrap();
        let socket = socket_path(data.path()).unwrap();
        assert_eq!(
            std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let web = ask(data.path(), Request::Web).unwrap();
        assert!(web.url.unwrap().starts_with("http://127.0.0.1:1/"));
        assert_eq!(
            ask(data.path(), Request::Yield).unwrap().yielded_port,
            Some(1)
        );
        yielded.recv_timeout(Duration::from_secs(5)).unwrap();
        std::fs::remove_file(socket).unwrap();
    }
}
