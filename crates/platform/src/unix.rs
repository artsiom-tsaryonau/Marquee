use crate::FileId;
use std::ffi::CString;
use std::fs::{File, Metadata, Permissions};
use std::io::{Error, Result};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub use libc::{O_NOFOLLOW, O_NONBLOCK};
pub use std::fs::canonicalize;
pub use std::os::unix::fs::{symlink, MetadataExt, OpenOptionsExt};

pub mod net {
    pub use std::os::unix::net::{UnixListener, UnixStream};
}

fn c_path(path: &Path) -> Result<CString> {
    Ok(CString::new(path.as_os_str().as_bytes())?)
}

pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> Result<()> {
    std::fs::set_permissions(path, Permissions::from_mode(mode))
}

pub fn is_executable(_path: &Path, meta: &Metadata) -> bool {
    meta.permissions().mode() & 0o111 != 0
}

pub fn make_executable(path: &Path) -> Result<()> {
    let mode = std::fs::metadata(path)?.permissions().mode();
    set_mode(path, mode | 0o755)
}

/// Only for Windows: here the file was already created with its private mode.
pub fn restrict(_path: &Path) -> Result<()> {
    Ok(())
}

/// Whether nobody but this user may read or change it.
pub fn is_private(path: &Path) -> Result<bool> {
    Ok(std::fs::metadata(path)?.mode() & 0o077 == 0)
}

/// Make sure a directory exists that only this user can enter. False when what is
/// there belongs to someone else or is open to others.
pub fn private_directory(path: &Path) -> Result<bool> {
    use std::os::unix::fs::DirBuilderExt;
    if !path.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)?;
    }
    let meta = std::fs::symlink_metadata(path)?;
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    Ok(meta.is_dir() && meta.uid() == uid && meta.mode() & 0o077 == 0)
}

/// This user's folder of that name for sockets, in the shared temporary directory.
pub fn socket_folder(name: &str) -> PathBuf {
    // SAFETY: geteuid has no preconditions.
    std::env::temp_dir().join(format!("{name}-{}", unsafe { libc::geteuid() }))
}

/// The folder for this user's sockets.
pub fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Listen where only this user can connect.
pub fn listen(path: &Path) -> Result<net::UnixListener> {
    let listener = net::UnixListener::bind(path)?;
    set_mode(path, 0o600)?;
    Ok(listener)
}

pub fn is_socket(meta: &Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt;
    meta.file_type().is_socket()
}

/// Remove a link, never what it points to.
pub fn remove_link(link: impl AsRef<Path>) -> Result<()> {
    std::fs::remove_file(link)
}

/// Write a file or a directory's entries to the disk itself.
pub fn sync(path: impl AsRef<Path>) -> Result<()> {
    File::open(path)?.sync_all()
}

fn statvfs(path: &Path) -> Result<libc::statvfs> {
    let path = c_path(path)?;
    // SAFETY: a valid NUL-terminated path and a plain C struct.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stats) } != 0 {
        return Err(Error::last_os_error());
    }
    Ok(stats)
}

pub fn free_bytes(path: &Path) -> Result<u64> {
    let stats = statvfs(path)?;
    Ok((stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64))
}

/// The filesystem, by an identifier that survives a remount.
pub fn filesystem_id(path: &Path) -> Option<u64> {
    Some(statvfs(path).ok()?.f_fsid as u64).filter(|id| *id != 0)
}

/// The filesystem's identifier, the name of the place it is mounted at (which for an
/// external disk is the disk's name) and its size.
pub fn volume(path: &Path) -> Option<(u64, String, u64)> {
    let stats = statvfs(path).ok()?;
    let path = std::fs::canonicalize(path).ok()?;
    let device = std::fs::metadata(&path).ok()?.dev();
    let mount = path
        .ancestors()
        .take_while(|p| std::fs::metadata(p).is_ok_and(|m| m.dev() == device))
        .last()?;
    let name = match mount.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => "System disk".to_string(),
    };
    let bytes = (stats.f_blocks as u64).saturating_mul(stats.f_frsize as u64);
    Some((stats.f_fsid as u64, name, bytes))
}

pub fn file_id(path: &Path) -> Result<FileId> {
    Ok(id(&std::fs::metadata(path)?))
}

/// The same without following a link at the end of the path.
pub fn link_id(path: &Path) -> Result<FileId> {
    Ok(id(&std::fs::symlink_metadata(path)?))
}

pub fn open_file_id(file: &File) -> Result<FileId> {
    Ok(id(&file.metadata()?))
}

fn id(meta: &Metadata) -> FileId {
    FileId {
        device: meta.dev(),
        inode: meta.ino(),
    }
}

/// Renames, but never over something that is already there.
pub fn rename_new(source: &Path, destination: &Path) -> Result<()> {
    let (from, to) = (c_path(source)?, c_path(destination)?);
    // SAFETY: valid NUL-terminated paths.
    #[cfg(target_os = "linux")]
    let failed = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    // SAFETY: valid NUL-terminated paths.
    #[cfg(target_os = "macos")]
    let failed = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if failed != 0 {
        return Err(Error::last_os_error());
    }
    Ok(())
}

/// Where a path is, below the real path of its root. Here only the exact spelling counts.
pub fn below<'a>(path: &'a Path, root: &Path) -> Option<std::borrow::Cow<'a, Path>> {
    path.strip_prefix(root).ok().map(Into::into)
}

/// Open a file below `root`. The walk is relative to held directory descriptors, so
/// no link component can lead out of it while the file is being opened.
pub fn open_beneath(root: &Path, relative: &Path) -> Result<File> {
    let mut file = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)?;
    let parts: Vec<_> = relative.components().collect();
    for (index, part) in parts.iter().enumerate() {
        let name = CString::new(part.as_os_str().as_bytes())?;
        let flags = libc::O_RDONLY
            | libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if index + 1 < parts.len() {
                libc::O_DIRECTORY
            } else {
                0
            };
        // SAFETY: valid held directory fd and nul-terminated single component.
        let fd = unsafe { libc::openat(file.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(Error::last_os_error());
        }
        // SAFETY: openat returned a new descriptor, now owned by File.
        file = unsafe { File::from_raw_fd(fd) };
    }
    Ok(file)
}

/// Take the exclusive lock on an open file, without waiting.
pub fn try_lock(file: &File) -> bool {
    // SAFETY: the descriptor belongs to `file`.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

pub fn unlock(file: &File) {
    // SAFETY: the descriptor belongs to `file`.
    unsafe {
        libc::flock(file.as_raw_fd(), libc::LOCK_UN);
    }
}

/// Who is at the other end of a local socket.
#[cfg(target_os = "linux")]
fn peer(socket: libc::c_int) -> Option<libc::uid_t> {
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: valid socket descriptor and writable ucred/length buffers.
    let result = unsafe {
        libc::getsockopt(
            socket,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut credentials as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    (result == 0 && len as usize == std::mem::size_of::<libc::ucred>()).then_some(credentials.uid)
}

/// Who is at the other end of a local socket, asked the way macOS and the BSDs answer.
#[cfg(not(target_os = "linux"))]
fn peer(socket: libc::c_int) -> Option<libc::uid_t> {
    let (mut user, mut group) = (0, 0);
    // SAFETY: valid socket descriptor and writable identifiers.
    (unsafe { libc::getpeereid(socket, &mut user, &mut group) } == 0).then_some(user)
}

pub fn same_user(stream: &net::UnixStream) -> bool {
    // SAFETY: a valid socket descriptor.
    peer(stream.as_raw_fd()) == Some(unsafe { libc::geteuid() })
}

pub fn computer_name() -> String {
    let mut name = [0u8; 256];
    // SAFETY: the buffer is ours, and its last byte stays zero whatever happens.
    unsafe {
        libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1);
    }
    let end = name.iter().position(|b| *b == 0).unwrap_or(0);
    String::from_utf8_lossy(&name[..end]).into_owned()
}

/// Seconds since the computer started, without the time it slept.
pub fn uptime() -> Option<f64> {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid, writable timespec is supplied to the system clock API.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) } != 0 {
        return None;
    }
    Some(time.tv_sec as f64 + time.tv_nsec as f64 / 1_000_000_000.0)
}

/// Start the program as the leader of its own process group, so that a stop also
/// reaches what it starts.
pub fn own_group(command: &mut Command) -> &mut Command {
    command.process_group(0)
}

/// Start the program in its own session: closing what started it cannot signal it.
pub fn detach(command: &mut Command) -> &mut Command {
    // SAFETY: setsid is async-signal-safe; the child does not capture or
    // allocate anything before exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(Error::last_os_error());
            }
            Ok(())
        })
    }
}

/// Ask a process group to close. `leader` must be a process started with
/// [`own_group`] that has not been waited for.
pub fn close_group(leader: u32) {
    // SAFETY: a plain system call; the caller vouches for the group.
    unsafe {
        libc::kill(-(leader as i32), libc::SIGTERM);
    }
}

/// End a process group at once, under the same condition as [`close_group`].
pub fn kill_group(leader: u32) {
    // SAFETY: a plain system call; the caller vouches for the group.
    unsafe {
        libc::kill(-(leader as i32), libc::SIGKILL);
    }
}

/// Whether the process leads a group of its own, rather than sharing Marquee's.
pub fn leads_group(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: a plain system call on any process ID.
    unsafe { libc::getpgid(pid) == pid }
}

/// Whether anything is left of the group, its leader or what that started.
pub fn group_alive(leader: u32) -> bool {
    // SAFETY: signal 0 only asks.
    unsafe { libc::kill(-(leader as i32), 0) == 0 }
}

/// Ask a process to close, or with `force` end it, together with its group when it
/// leads one. The caller must know that the ID is still that process's.
pub fn end_process(pid: u32, force: bool) {
    match (leads_group(pid), force) {
        (true, false) => close_group(pid),
        (true, true) => kill_group(pid),
        // SAFETY: a plain system call; the caller vouches for the process.
        (false, _) => unsafe {
            libc::kill(
                pid as i32,
                if force { libc::SIGKILL } else { libc::SIGTERM },
            );
        },
    }
}

/// Low priority, and never left behind when Marquee closes.
pub fn background(command: &mut Command) -> &mut Command {
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setpriority(libc::PRIO_PROCESS, 0, 15);
            #[cfg(target_os = "linux")]
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(Error::last_os_error());
            }
            Ok(())
        })
    }
}

/// How far this computer's clock is ahead of UTC at that moment.
pub fn local_offset_secs(unix: i64) -> i64 {
    // SAFETY: a valid time; the result is read before another call can replace it.
    unsafe {
        let instant = unix as libc::time_t;
        let local = libc::localtime(&instant);
        if local.is_null() {
            0
        } else {
            (*local).tm_gmtoff
        }
    }
}
