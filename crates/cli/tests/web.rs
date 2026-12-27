use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Fixture {
    temp: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        for folder in ["tools", "runtime", "ui"] {
            fs::create_dir(temp.path().join(folder)).unwrap();
        }
        marquee_platform::set_mode(temp.path().join("runtime"), 0o700).unwrap();
        fs::write(temp.path().join("ui/index.html"), "Marquee test UI").unwrap();
        let opener = temp.path().join("tools/xdg-open");
        fs::write(
            &opener,
            "#!/bin/sh\nprintf '%s\\n' \"$1\" >> \"$MARQUEE_TEST_OPEN_LOG\"\n",
        )
        .unwrap();
        marquee_platform::set_mode(opener, 0o755).unwrap();
        Self { temp }
    }
    fn command(&self, no_open: bool) -> Command {
        let root = self.temp.path();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_marquee"));
        cmd.env(
            "PATH",
            std::env::join_paths(
                std::iter::once(root.join("tools")).chain(std::env::split_paths(
                    &std::env::var_os("PATH").unwrap_or_default(),
                )),
            )
            .unwrap(),
        )
        .env("XDG_RUNTIME_DIR", root.join("runtime"))
        .env("MARQUEE_TEST_OPEN_LOG", root.join("opened"))
        .arg("--data-dir")
        .arg(root.join("data"))
        .args(["run", "web", "--port", "0", "--web-dir"])
        .arg(root.join("ui"));
        if no_open {
            cmd.arg("--no-open");
        }
        cmd
    }
    fn start(&self, no_open: bool) -> (Running, Receiver<String>) {
        let mut child = self
            .command(no_open)
            .stdout(Stdio::piped())
            .stderr(fs::File::create(self.temp.path().join("stderr")).unwrap())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        (Running(child), rx)
    }
    #[cfg(unix)]
    fn opened(&self, count: usize) -> String {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let text = fs::read_to_string(self.temp.path().join("opened")).unwrap_or_default();
            if text.lines().count() >= count {
                return text;
            }
            assert!(
                Instant::now() < deadline,
                "test browser opener was never called (expected {count}, got {text:?}); stderr: {}",
                fs::read_to_string(self.temp.path().join("stderr")).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

// The stand-in for the browser is a shell script; Windows would open a real one.
#[cfg(unix)]
#[test]
fn web_opens_authenticated_library_and_reuses_the_existing_owner_without_printing_credentials() {
    let fixture = Fixture::new();
    let (_server, output) = fixture.start(false);
    let plain = output.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(plain.starts_with("Marquee web UI: http://127.0.0.1:"));
    assert!(!plain.contains('#'));
    let opened = fixture.opened(1);
    let url = opened.trim();
    assert!(!url.starts_with("http://127.0.0.1:0/"));
    let token = fs::read_to_string(fixture.temp.path().join("data/server.token")).unwrap();
    assert_eq!(
        url,
        format!(
            "{}#token={token}",
            plain.trim_start_matches("Marquee web UI: ")
        )
    );
    let second = fixture.command(false).output().unwrap();
    assert!(second.status.success(), "{:?}", second);
    assert!(!String::from_utf8(second.stdout).unwrap().contains(&token));
    assert_eq!(fixture.opened(2).lines().collect::<Vec<_>>(), [url, url]);
}

#[test]
fn explicit_headless_mode_prints_the_private_link_without_starting_a_browser() {
    let fixture = Fixture::new();
    let (_server, output) = fixture.start(true);
    let line = output.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(line.contains("/#token="));
    let second = fixture.command(true).output().unwrap();
    assert!(second.status.success());
    assert!(String::from_utf8(second.stdout)
        .unwrap()
        .contains("/#token="));
    assert!(!fixture.temp.path().join("opened").exists());
}
