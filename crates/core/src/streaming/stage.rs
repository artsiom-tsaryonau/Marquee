//! Puts a game on the private screen.
//!
//! Wolf's container owns the screen, the sound and the stream. The game itself is started
//! here, by the same command as a local launch, so every installed emulator can be
//! streamed and both ways of playing share settings and saves. What it can reach is
//! narrowed to that screen: its sound cannot come out of this computer, its window cannot
//! open on the desktop, and the only controllers it finds are the streamed ones.
use super::headless::err;
use crate::error::Result;
use serde::Deserialize;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const HELPER: &str = include_str!("../../../../catalog/streaming/library/stage.py");

/// The screen as the container describes it (`library-game.py`).
#[derive(Debug, Deserialize)]
pub(super) struct Screen {
    display: String,
    sink: String,
    width: u32,
    height: u32,
    refresh: u32,
}

/// The folder Wolf's container and this computer share.
fn runtime(data: &Path) -> PathBuf {
    data.join("streaming/wolf/state/runtime")
}

/// Held by the game for as long as it runs, whether or not Marquee does.
pub(super) fn lease(data: &Path) -> PathBuf {
    runtime(data).join("game.lock")
}

/// Taking the description away tells the container that no game is coming.
pub(super) fn close(data: &Path) {
    let _ = fs::remove_file(runtime(data).join("screen.json"));
}

/// Some emulators run in a container of their own, which goes on without its screen when
/// the game's processes are killed. It is known by the controllers it was given.
pub(super) fn end_containers(data: &Path) {
    let pads = format!("volume={}:/dev/input", runtime(data).join("pads").display());
    let Ok(found) = Command::new("podman")
        .args(["ps", "--quiet", "--filter", &pads])
        .output()
    else {
        return;
    };
    let found = String::from_utf8_lossy(&found.stdout);
    let ids: Vec<&str> = found.split_whitespace().collect();
    if !ids.is_empty() {
        let _ = Command::new("podman")
            .args(["stop", "--time", "3"])
            .args(ids)
            .output();
    }
}

/// The screen, once a viewer or a device has connected.
pub(super) fn screen(data: &Path) -> Result<Option<Screen>> {
    let text = match fs::read_to_string(runtime(data).join("screen.json")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        text => text?,
    };
    let screen: Screen = serde_json::from_str(&text)?;
    let plain = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    };
    if !plain(&screen.display) || !plain(&screen.sink) {
        return Err(err("The private screen described itself wrongly"));
    }
    Ok(Some(screen))
}

/// Sockets of the desktop a program finds without being told: hidden from the game.
fn desktop_sockets(session: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(session)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            (name.starts_with("wayland-") || name.starts_with("pipewire-"))
                && !name.ends_with(".lock")
        })
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// Emulators Marquee builds from source live in an image next to their start script.
fn own_container(game: &[String]) -> bool {
    game.iter().any(|part| {
        let part = Path::new(part);
        part.is_absolute() && part.with_file_name("image-id").is_file()
    })
}

/// gamescope draws on the private screen; inside it `stage.py` looks after pointer and
/// controllers, and the sandbox holds the game.
fn command(
    screen: &Screen,
    runtime: &Path,
    session: &Path,
    hidden: &[PathBuf],
    game: &[String],
) -> Vec<String> {
    let path = |path: &Path| path.to_string_lossy().into_owned();
    let mut argv: Vec<String> = ["gamescope", "--backend", "wayland", "-f"]
        .map(String::from)
        .to_vec();
    for (flag, value) in [
        ("-W", screen.width),
        ("-H", screen.height),
        ("-r", screen.refresh),
        ("--hide-cursor-delay", 500),
    ] {
        argv.extend([flag.into(), value.to_string()]);
    }
    argv.extend(["--", "python3", "-I"].map(String::from));
    argv.extend([path(&runtime.join("stage.py")), path(&runtime.join("pads"))]);
    let mut variables = vec![
        ("PULSE_SINK", screen.sink.clone()),
        ("SDL_AUDIODRIVER", "pulseaudio".into()),
        ("SDL_AUDIO_DRIVER", "pulseaudio,alsa".into()),
        // There is no udev to ask about these controllers.
        ("SDL_JOYSTICK_DISABLE_UDEV", "1".into()),
        ("SDL_JOYSTICK_HIDAPI", "0".into()),
    ];
    let heard = path(&session.join("pulse/native"));
    variables.push(("PULSE_SERVER", format!("unix:{heard}")));
    if own_container(game) {
        // It cannot be put into a second one, and closes itself off (`AppRun`).
        variables.push(("MARQUEE_STAGE", path(runtime)));
        argv.push("env".into());
        argv.extend(
            variables
                .iter()
                .map(|(name, value)| format!("{name}={value}")),
        );
        argv.extend(game.iter().cloned());
        return argv;
    }
    variables.push(("ALSA_CONFIG_PATH", path(&runtime.join("alsa.conf"))));
    // `/dev/input` becomes the folder of streamed controllers, which are links into the
    // real one below it.
    argv.extend(["bwrap", "--dev-bind", "/", "/", "--bind"].map(String::from));
    argv.extend([path(&runtime.join("pads")), "/dev/input".into()]);
    argv.extend(["--dev-bind", "/dev/input", "/dev/input/all"].map(String::from));
    argv.extend(["--tmpfs", "/dev/snd"].map(String::from));
    for socket in hidden {
        argv.extend(["--ro-bind".into(), "/dev/null".into(), path(socket)]);
    }
    argv.extend(["--bind".into(), path(&runtime.join("pulse/native")), heard]);
    for (name, value) in variables {
        argv.extend(["--setenv".into(), name.into(), value]);
    }
    argv.push("--".into());
    argv.extend(game.iter().cloned());
    argv
}

/// ALSA's way to the private sound output: this computer's own would be PipeWire, which is
/// hidden from the game. The plug-in comes from Wolf's container.
fn alsa(runtime: &Path) -> String {
    format!(
        "pcm_type.pulse.lib \"{}\"\npcm.default {{\n    type pulse\n    hint.description \"Marquee\"\n}}\n",
        runtime.join("alsa-pulse.so").display()
    )
}

/// Let the game keep the lease open after this program has closed it.
#[cfg(unix)]
fn hand_over(command: &mut Command, lease: &File) {
    use std::os::{fd::AsRawFd, unix::process::CommandExt};
    let held = lease.as_raw_fd();
    // SAFETY: only an async-signal-safe call, on a descriptor that outlives the spawn.
    unsafe {
        command.pre_exec(move || match libc::fcntl(held, libc::F_SETFD, 0) {
            -1 => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
}

/// Windows never gets here: it has no gamescope, and no XDG_RUNTIME_DIR to start in.
#[cfg(windows)]
fn hand_over(_command: &mut Command, _lease: &File) {}

/// Starts the game, which holds the lease from here on.
pub(super) fn start(
    data: &Path,
    screen: &Screen,
    game: &[String],
    xdg_config: Option<&Path>,
    log: &Path,
) -> Result<Child> {
    let runtime = runtime(data);
    let session = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| err("This session has no runtime folder (XDG_RUNTIME_DIR)"))?;
    fs::create_dir_all(runtime.join("pads/all"))?;
    fs::write(runtime.join("stage.py"), HELPER)?;
    fs::write(runtime.join("alsa.conf"), alsa(&runtime))?;
    let lease = File::create(lease(data))?;
    lease
        .try_lock()
        .map_err(|_| err("The game before this one is still closing; try again"))?;
    if let Some(folder) = log.parent() {
        fs::create_dir_all(folder)?;
    }
    let out = File::create(log)?;
    let argv = command(screen, &runtime, &session, &desktop_sockets(&session), game);
    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out)
        .env_remove("DISPLAY")
        .env("WAYLAND_DISPLAY", runtime.join(&screen.display));
    marquee_platform::own_group(&mut command);
    if let Some(home) = xdg_config {
        command.env("XDG_CONFIG_HOME", home);
    }
    hand_over(&mut command, &lease);
    command.spawn().map_err(|e| {
        err(&format!(
            "Streaming needs gamescope, bubblewrap and Python on this computer: {e}"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(text: &str) -> Result<Option<Screen>> {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(runtime(temp.path())).unwrap();
        fs::write(runtime(temp.path()).join("screen.json"), text).unwrap();
        screen(temp.path())
    }

    #[test]
    fn the_screen_is_named_by_the_container_but_not_placed_by_it() {
        assert!(screen(Path::new("/nonexistent")).unwrap().is_none());
        let good =
            r#"{"display":"wayland-1","sink":"virtual_1","width":1280,"height":720,"refresh":60}"#;
        assert_eq!(told(good).unwrap().unwrap().width, 1280);
        assert!(told(&good.replace("wayland-1", "/run/user/1000/wayland-0")).is_err());
        assert!(told(&good.replace("virtual_1", "")).is_err());
    }

    // Paths and sockets of a Linux session.
    #[cfg(unix)]
    #[test]
    fn a_game_reaches_neither_the_desktop_nor_its_sound_and_is_no_shell_text() {
        let session = tempfile::tempdir().unwrap();
        for name in ["wayland-0", "wayland-0.lock", "pipewire-0", "bus"] {
            fs::write(session.path().join(name), "").unwrap();
        }
        let screen = Screen {
            display: "wayland-1".into(),
            sink: "sink".into(),
            width: 1920,
            height: 1080,
            refresh: 60,
        };
        let hidden = desktop_sockets(session.path());
        let game = ["/opt/emulator".to_string(), "Game's $(name).nes".into()];
        let argv = command(
            &screen,
            Path::new("/run/wolf"),
            session.path(),
            &hidden,
            &game,
        );
        assert_eq!(argv[argv.len() - 3..], ["--", &game[0], &game[1]]);
        let line = argv.join(" ");
        for name in ["wayland-0", "pipewire-0"] {
            let socket = session.path().join(name);
            assert!(line.contains(&format!("--ro-bind /dev/null {}", socket.display())));
        }
        assert!(!line.contains("/bus") && !line.contains(".lock"));
        assert!(line.contains("--tmpfs /dev/snd"));
        assert!(line.contains("--bind /run/wolf/pads /dev/input --dev-bind"));

        // One with a container of its own is told instead.
        let program = session.path().join("AppRun");
        fs::write(program.with_file_name("image-id"), "").unwrap();
        let game = [program.to_string_lossy().into_owned(), "game.md".into()];
        let argv = command(
            &screen,
            Path::new("/run/wolf"),
            session.path(),
            &hidden,
            &game,
        );
        assert!(!argv.contains(&"bwrap".into()));
        assert!(argv.contains(&"MARQUEE_STAGE=/run/wolf".into()));
        assert_eq!(argv[argv.len() - 2..], game);
    }
}
