use std::ffi::OsStr;
use std::io::{Read, Result};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A program that is ended when it takes too long. Linux has a command for that.
/// macOS does not, and the one Windows has does something else, so there Marquee
/// watches the program itself.
pub struct Limited {
    command: Command,
    limit: Duration,
}

impl Limited {
    pub fn new(program: &Path, seconds: u64) -> Self {
        Self::build(program, seconds, false)
    }

    /// The same, giving way to other programs that want the processor.
    pub fn gentle(program: &Path, seconds: u64) -> Self {
        Self::build(program, seconds, true)
    }

    fn build(program: &Path, seconds: u64, gentle: bool) -> Self {
        let mut words: Vec<&OsStr> = Vec::new();
        let limit = seconds.to_string();
        if cfg!(target_os = "linux") {
            words.extend(["timeout", &limit].map(OsStr::new));
        }
        if gentle && cfg!(unix) {
            words.extend(["nice", "-n", "10"].map(OsStr::new));
        }
        words.push(program.as_os_str());
        let mut command = Command::new(words[0]);
        command.args(&words[1..]);
        #[cfg(windows)]
        crate::quiet(&mut command, gentle);
        Self {
            command,
            limit: Duration::from_secs(seconds),
        }
    }

    pub fn command(&mut self) -> &mut Command {
        &mut self.command
    }

    /// Run it with no input and return what it writes to its standard output.
    pub fn output(mut self) -> Result<Output> {
        self.command.stdin(Stdio::null()).stderr(Stdio::null());
        if cfg!(target_os = "linux") {
            return self.command.output();
        }
        let mut child = self.command.stdout(Stdio::piped()).spawn()?;
        let mut pipe = child.stdout.take().expect("a piped output");
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).map(|_| bytes)
        });
        let deadline = Instant::now() + self.limit;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                break child.wait()?;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let stdout = reader
            .join()
            .map_err(|_| std::io::Error::other("The program's output could not be read"))??;
        Ok(Output {
            status,
            stdout,
            stderr: Vec::new(),
        })
    }
}
