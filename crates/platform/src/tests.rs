use super::*;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn a_lock_keeps_others_out_until_it_is_released_and_leaves_the_file_readable() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("lock");
    fs::write(&path, "contents").unwrap();
    let open = || File::options().read(true).write(true).open(&path).unwrap();
    let (first, second) = (open(), open());
    assert!(try_lock(&first));
    assert!(!try_lock(&second));
    assert_eq!(fs::read_to_string(&path).unwrap(), "contents");
    unlock(&first);
    assert!(try_lock(&second));
    drop(second);
    assert!(try_lock(&first));
}

#[test]
fn a_private_directory_is_made_once_and_accepted_again() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("one/two");
    assert!(private_directory(&path).unwrap());
    assert!(private_directory(&path).unwrap());
    fs::write(path.join("secret"), "x").unwrap();
    assert_eq!(fs::read_to_string(path.join("secret")).unwrap(), "x");
    assert!(is_private(&path).unwrap());
    fs::write(temp.path().join("file"), "x").unwrap();
    assert!(!private_directory(&temp.path().join("file")).unwrap());
}

/// The access list in text, from Windows' own tool.
#[cfg(windows)]
fn access(path: &Path) -> String {
    let output = Command::new("icacls").arg(path).output().unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[cfg(windows)]
#[test]
fn windows_private_files_shut_out_other_users_even_where_the_folder_lets_them_in() {
    let temp = tempfile::tempdir().unwrap();
    let open = temp.path().join("open");
    fs::create_dir(&open).unwrap();
    // Everyone, by number: the name is translated in other languages.
    let given = Command::new("icacls")
        .arg(&open)
        .args(["/grant", "*S-1-1-0:(OI)(CI)F"])
        .output()
        .unwrap();
    assert!(given.status.success());
    let everyone = |path: &Path| {
        let probe = access(&open);
        // The entry that `open` has and a private folder does not.
        let name = probe
            .lines()
            .find(|line| line.contains("(OI)(CI)(F)") && !line.contains("(I)"))
            .and_then(|line| line.rsplit(' ').next())
            .and_then(|entry| entry.split(':').next())
            .unwrap()
            .to_string();
        access(path).contains(&format!("{name}:"))
    };
    let file = open.join("key");
    fs::write(&file, "x").unwrap();
    assert!(everyone(&file) && !is_private(&file).unwrap());
    restrict(&file).unwrap();
    assert!(!everyone(&file));
    assert_eq!(fs::read_to_string(&file).unwrap(), "x");

    // An existing folder of ours is closed, with what is in it.
    let inside = open.join("folder");
    fs::create_dir(&inside).unwrap();
    fs::write(inside.join("old"), "x").unwrap();
    assert!(everyone(&inside));
    assert!(private_directory(&inside).unwrap());
    fs::write(inside.join("new"), "x").unwrap();
    for path in [&inside, &inside.join("old"), &inside.join("new")] {
        assert!(!everyone(path), "{}", access(path));
        assert!(is_private(path).unwrap());
    }
}

#[test]
fn a_local_connection_carries_bytes_knows_its_user_and_always_ends() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("test.sock");
    assert!(net::UnixStream::connect(&path).is_err());
    let listener = listen(&path).unwrap();
    assert!(net::UnixListener::bind(&path).is_err());
    // More than a pipe or socket holds at once, so both ends must wait for the other.
    let large = vec![7u8; 1 << 20];
    let server = std::thread::spawn({
        let large = large.clone();
        move || {
            for round in 0..300 {
                let (mut stream, _) = listener.accept().unwrap();
                assert!(same_user(&stream));
                let mut word = [0; 5];
                stream.read_exact(&mut word).unwrap();
                assert_eq!(&word, b"hello");
                // Closed right after the answer, as the manager does.
                stream
                    .write_all(if round % 50 == 0 { &large } else { b"goodbye" })
                    .unwrap();
            }
        }
    });
    for round in 0..300 {
        let mut stream = net::UnixStream::connect(&path).unwrap();
        assert!(same_user(&stream));
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream.write_all(b"hello").unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        match round % 50 == 0 {
            true => assert!(answer == large),
            false => assert_eq!(answer, b"goodbye"),
        }
    }
    server.join().unwrap();
    assert!(net::UnixStream::connect(&path).is_err());
}

#[test]
fn a_silent_connection_times_out_and_an_idle_listener_does_not_wait() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("test.sock");
    let listener = listen(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    assert_eq!(
        listener.accept().err().unwrap().kind(),
        std::io::ErrorKind::WouldBlock
    );
    let mut client = net::UnixStream::connect(&path).unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut server = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock),
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    };
    let mut byte = [0; 1];
    assert!(client.read(&mut byte).is_err());
    // A read that gave up takes nothing from what comes later.
    server.write_all(b"x").unwrap();
    assert_eq!(client.read(&mut byte).unwrap(), 1);
    drop(client);
    assert_eq!(server.read(&mut byte).unwrap(), 0);
}

#[test]
fn a_file_keeps_its_identity_under_another_name() {
    let temp = tempfile::tempdir().unwrap();
    let (a, b, c) = (
        temp.path().join("a"),
        temp.path().join("b"),
        temp.path().join("c"),
    );
    fs::write(&a, "a").unwrap();
    fs::write(&c, "c").unwrap();
    let id = file_id(&a).unwrap();
    assert_eq!(id, open_file_id(&File::open(&a).unwrap()).unwrap());
    assert_ne!(id, file_id(&c).unwrap());
    assert_eq!(
        rename_new(&a, &c).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_to_string(&c).unwrap(), "c");
    rename_new(&a, &b).unwrap();
    assert_eq!(id, file_id(&b).unwrap());
    assert!(filesystem_id(temp.path()).is_some());
    assert!(free_bytes(temp.path()).unwrap() > 0);
    assert!(free_bytes(&temp.path().join("missing")).is_err());
}

#[test]
fn a_linked_folder_is_a_link_and_leads_to_its_target() {
    let temp = tempfile::tempdir().unwrap();
    let (real, link) = (temp.path().join("real"), temp.path().join("link"));
    fs::create_dir(&real).unwrap();
    fs::write(real.join("file"), "x").unwrap();
    symlink(&real, &link).unwrap();
    assert!(link.is_symlink());
    assert_eq!(fs::read_to_string(link.join("file")).unwrap(), "x");
    assert_eq!(canonicalize(&link).unwrap(), canonicalize(&real).unwrap());
    assert_eq!(file_id(&link).unwrap(), file_id(&real).unwrap());
    assert_ne!(link_id(&link).unwrap(), file_id(&real).unwrap());

    // A path is below its root by what it leads to, not by how it looks.
    let real_root = canonicalize(&real).unwrap();
    let file = real_root.join("file");
    let inside = below(&file, &real_root).unwrap();
    assert_eq!(&*inside, Path::new("file"));
    assert!(below(&link.join("file"), &link.join("none")).is_none());
    assert!(below(&temp.path().join("other"), &real_root).is_none());

    // Neither as the start nor on the way does a link lead out of a root.
    assert!(open_beneath(&real, Path::new("file")).is_ok());
    assert!(open_beneath(&link, Path::new("file")).is_err());
    assert!(open_beneath(temp.path(), Path::new("real/file")).is_ok());
    assert!(open_beneath(temp.path(), Path::new("link/file")).is_err());
    assert!(open_beneath(&real, Path::new("missing")).is_err());

    assert!(remove_link(real.join("missing")).is_err());
    remove_link(&link).unwrap();
    assert!(!link.exists() && real.join("file").exists());
}

#[test]
fn files_and_folders_can_be_written_through_to_the_disk() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("file");
    fs::write(&file, "x").unwrap();
    sync(&file).unwrap();
    sync(temp.path()).unwrap();
    assert!(sync(temp.path().join("missing")).is_err());
}

#[test]
fn the_computer_has_a_name_a_home_and_a_clock() {
    assert!(!computer_name().is_empty());
    assert!(home_dir().unwrap().is_dir());
    let before = uptime().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert!(uptime().unwrap() > before);
    let offset = local_offset_secs(1_750_000_000);
    assert!(offset % 900 == 0 && offset.abs() <= 14 * 3600, "{offset}");
}

/// A program that starts a second one, prints that one's ID and waits.
fn family() -> std::process::Child {
    #[cfg(unix)]
    let mut command = {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 60 & echo $!; wait"]);
        command
    };
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("powershell");
        command.args([
            "-NoProfile",
            "-Command",
            "(Start-Process ping '-n 60 127.0.0.1' -PassThru -WindowStyle Hidden).Id; \
             Start-Sleep 60",
        ]);
        command
    };
    own_group(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn ending_a_group_reaches_what_its_leader_started() {
    let mut leader = family();
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(leader.stdout.take().unwrap()),
        &mut line,
    )
    .unwrap();
    let child: u32 = line.trim().parse().unwrap();
    let alive = |pid: u32| -> bool {
        #[cfg(unix)]
        // SAFETY: signal 0 only asks whether the process is there.
        return unsafe { libc::kill(pid as i32, 0) == 0 };
        #[cfg(windows)]
        return process_started(pid).is_some();
    };
    assert!(alive(child));
    kill_group(leader.id());
    assert!(!leader.wait().unwrap().success());
    let deadline = Instant::now() + Duration::from_secs(5);
    while alive(child) {
        assert!(Instant::now() < deadline, "the second program still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(windows)]
#[test]
fn windows_paths_stay_readable_and_programs_go_by_their_names() {
    let temp = tempfile::tempdir().unwrap();
    let path = canonicalize(temp.path()).unwrap();
    assert!(!path.to_string_lossy().starts_with(r"\\?\"));
    let is = |name: &str| {
        let path = temp.path().join(name);
        fs::write(&path, "").unwrap();
        is_executable(&path, &fs::metadata(&path).unwrap())
    };
    assert!(is("game.EXE") && !is("game.txt") && !is("game"));
    assert_eq!(program_name("tool"), "tool.exe");
    assert_eq!(
        portable(&Path::new("game").join("data").join("a.bin")),
        "game/data/a.bin"
    );
}

#[test]
fn a_limited_program_gives_its_output_or_is_ended() {
    let (echo, sleep): (&[&str], &[&str]) = if cfg!(windows) {
        (
            &["cmd", "/c", "echo hello"],
            &["ping", "-n", "30", "127.0.0.1"],
        )
    } else {
        (&["echo", "hello"], &["sleep", "30"])
    };
    for limited in [Limited::new, Limited::gentle] {
        let mut quick = limited(Path::new(echo[0]), 20);
        quick.command().args(&echo[1..]);
        let output = quick.output().unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "hello");
        let begun = Instant::now();
        let mut slow = limited(Path::new(sleep[0]), 1);
        slow.command().args(&sleep[1..]);
        assert!(!slow.output().unwrap().status.success());
        assert!(begun.elapsed() < Duration::from_secs(10));
    }
}
