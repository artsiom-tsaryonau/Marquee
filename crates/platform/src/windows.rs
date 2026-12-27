use crate::FileId;
use std::ffi::{c_void, OsStr};
use std::fs::{File, Metadata};
use std::io::{Error, ErrorKind, Result};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::*;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};

pub mod names;
pub mod net;
pub use net::same_user;

/// Open a link itself instead of what it points to. Unlike on Unix the open then
/// succeeds, on the link: check that the opened file `is_file()` before using it.
pub const O_NOFOLLOW: i32 = FILE_FLAG_OPEN_REPARSE_POINT as i32;
/// Opening a file here never waits for a writer.
pub const O_NONBLOCK: i32 = 0;

/// From 1601 to 1970, in the 100 ns steps of Windows' file times.
const EPOCH: i64 = 116_444_736_000_000_000;
const STEPS: i64 = 10_000_000;

fn wide(text: impl AsRef<OsStr>) -> Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.as_ref().encode_wide().collect();
    if wide.contains(&0) {
        return Err(Error::new(ErrorKind::InvalidInput, "path contains NUL"));
    }
    wide.push(0);
    Ok(wide)
}

/// A path for a system call: without the 260 character limit where it can be.
fn wide_path(path: &Path) -> Result<Vec<u16>> {
    // `absolute` also turns `/` into `\`, which a verbatim path needs.
    let path = std::path::absolute(path)?;
    let text = path.as_os_str().to_string_lossy();
    if text.len() >= 240 && !text.starts_with(r"\\") {
        let mut long = std::ffi::OsString::from(r"\\?\");
        long.push(&path);
        return wide(long);
    }
    wide(path)
}

fn check(result: windows_sys::core::BOOL) -> Result<()> {
    if result == 0 {
        return Err(Error::last_os_error());
    }
    Ok(())
}

fn check_code(code: u32) -> Result<()> {
    if code != 0 {
        return Err(Error::from_raw_os_error(code as i32));
    }
    Ok(())
}

/// Memory that Windows allocated for us.
struct Local(*mut c_void);
impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: every `Local` holds a LocalAlloc block returned by a system call.
        unsafe {
            LocalFree(self.0);
        }
    }
}

fn handle(raw: HANDLE) -> Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        return Err(Error::last_os_error());
    }
    // SAFETY: a new handle from a successful system call, owned by nobody else.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

// ---- Who the user is ----

/// The user a process runs as, as a `TOKEN_USER` in a buffer aligned for it.
fn token_user(process: HANDLE) -> Result<Vec<u64>> {
    let mut token = null_mut();
    // SAFETY: a valid process handle and a writable handle.
    check(unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) })?;
    let token = handle(token)?;
    let mut size = 0;
    // SAFETY: asks only for the size.
    unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut size) };
    let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(1)];
    // SAFETY: the buffer holds at least `size` bytes.
    check(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        )
    })?;
    Ok(buffer)
}

fn sid(user: &[u64]) -> PSID {
    // SAFETY: `user` comes from `token_user`, which filled in a TOKEN_USER.
    unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid }
}

fn current_user() -> Result<Vec<u64>> {
    // SAFETY: the pseudo handle of this process needs no closing.
    token_user(unsafe { GetCurrentProcess() })
}

fn same_sid(a: PSID, b: PSID) -> bool {
    // SAFETY: both point to valid SIDs held by the caller.
    unsafe { EqualSid(a, b) != 0 }
}

// ---- Private files ----

/// Full control for this user, Windows itself and administrators, who can take it
/// anyway; nothing inherited from the folder above.
fn private_list(directory: bool) -> Result<Local> {
    let me = current_user()?;
    let mut text = null_mut();
    // SAFETY: a valid SID and a writable string pointer.
    check(unsafe { ConvertSidToStringSidW(sid(&me), &mut text) })?;
    let text = Local(text.cast());
    // SAFETY: a NUL-terminated string from the call above.
    let user = unsafe {
        let start = text.0.cast::<u16>();
        let length = (0..).take_while(|i| *start.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(start, length))
    };
    let inherit = if directory { "OICI" } else { "" };
    let list = wide(format!(
        "D:P(A;{inherit};FA;;;{user})(A;{inherit};FA;;;SY)(A;{inherit};FA;;;BA)"
    ))?;
    let mut descriptor = null_mut();
    // SAFETY: a valid string and a writable descriptor pointer.
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            list.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    })?;
    Ok(Local(descriptor))
}

/// Leave a file or directory, and what is created in it, to this user.
pub fn restrict(path: &Path) -> Result<()> {
    let descriptor = private_list(path.is_dir())?;
    let (mut present, mut list, mut defaulted) = (0, null_mut(), 0);
    // SAFETY: a valid descriptor and writable results that point into it.
    check(unsafe {
        GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut list, &mut defaulted)
    })?;
    let path = wide_path(path)?;
    // SAFETY: a valid path and an access list that lives as long as `descriptor`.
    check_code(unsafe {
        SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            list,
            null_mut(),
        )
    })
}

/// A private mode becomes a private access list. Other modes say nothing Windows
/// needs: it runs a program by its name and guards folders by their own lists.
pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> Result<()> {
    let path = path.as_ref();
    std::fs::symlink_metadata(path)?;
    if mode & 0o077 == 0 {
        return restrict(path);
    }
    Ok(())
}

pub fn is_executable(path: &Path, meta: &Metadata) -> bool {
    meta.is_file()
        && path.extension().is_some_and(|e| {
            ["exe", "com", "bat", "cmd"]
                .iter()
                .any(|known| e.eq_ignore_ascii_case(known))
        })
}

/// Windows runs a program by its name.
pub fn make_executable(path: &Path) -> Result<()> {
    std::fs::metadata(path).map(|_| ())
}

/// Make sure a directory exists that only this user can enter. False when what is
/// there belongs to someone else. One of ours that is open to others is closed to
/// them: a copied library arrives with the access list of the drive it is put on.
pub fn private_directory(path: &Path) -> Result<bool> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let descriptor = private_list(true)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        // SAFETY: a valid path and attributes that outlive the call.
        if let Err(error) =
            check(unsafe { CreateDirectoryW(wide_path(path)?.as_ptr(), &attributes) })
        {
            if error.kind() != ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
    }
    if !std::fs::symlink_metadata(path)?.is_dir() {
        return Ok(false);
    }
    let me = current_user()?;
    let (ours, private) = access(path, |owner, list| {
        // What an elevated program creates belongs to the administrators.
        let ours = same_sid(owner, sid(&me)) || well_known(owner, WinBuiltinAdministratorsSid);
        (ours, only_for(list, sid(&me)))
    })?;
    if ours && !private {
        restrict(path)?;
    }
    Ok(ours)
}

/// Whether nobody but this user, Windows and administrators may read or change it.
pub fn is_private(path: &Path) -> Result<bool> {
    let me = current_user()?;
    access(path, |_, list| only_for(list, sid(&me)))
}

/// Look at the owner and the access list of a file or directory.
fn access<T>(path: &Path, look: impl FnOnce(PSID, *const ACL) -> T) -> Result<T> {
    let name = wide_path(path)?;
    let (mut owner, mut list, mut descriptor) = (null_mut(), null_mut(), null_mut());
    // SAFETY: a valid path and writable results that point into `descriptor`.
    check_code(unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut list,
            null_mut(),
            &mut descriptor,
        )
    })?;
    let _descriptor = Local(descriptor);
    Ok(look(owner, list))
}

fn well_known(sid: PSID, kind: WELL_KNOWN_SID_TYPE) -> bool {
    // SAFETY: a valid SID held by the caller.
    unsafe { IsWellKnownSid(sid, kind) != 0 }
}

/// Whether an access list lets in nobody but this user, Windows and administrators.
fn only_for(list: *const ACL, me: PSID) -> bool {
    if list.is_null() {
        return false; // No list at all lets everybody in.
    }
    // SAFETY: a valid list held by the caller.
    let count = unsafe { (*list).AceCount };
    (0..u32::from(count)).all(|index| {
        let mut entry = null_mut();
        // SAFETY: an index inside a valid list. Each entry starts with its header,
        // and an allowing entry's SID starts at `SidStart`.
        unsafe {
            if GetAce(list, index, &mut entry) == 0 {
                return false;
            }
            match u32::from((*entry.cast::<ACE_HEADER>()).AceType) {
                1 => true, // An entry that denies.
                0 => {
                    let allowed = entry.cast::<ACCESS_ALLOWED_ACE>();
                    let sid: PSID = (&raw mut (*allowed).SidStart).cast();
                    same_sid(sid, me)
                        || [
                            WinLocalSystemSid,
                            WinBuiltinAdministratorsSid,
                            WinCreatorOwnerSid,
                            WinCreatorOwnerRightsSid,
                        ]
                        .into_iter()
                        .any(|kind| well_known(sid, kind))
                }
                _ => false,
            }
        }
    })
}

// ---- Folders ----

/// Where programs of one user keep their own files on this computer.
pub fn local_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(home_dir()?.join(r"AppData\Local")))
}

/// This user's folder of that name for local connections. Not in the temporary folder,
/// which two programs may be told is in different places: they must meet here.
pub fn socket_folder(name: &str) -> PathBuf {
    local_data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Marquee")
        .join(name)
}

/// The folder for this user's sockets.
pub fn runtime_dir() -> Option<PathBuf> {
    let folder = socket_folder("run");
    private_directory(&folder).ok()?.then_some(folder)
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

// ---- Files ----

/// The real path, as `D:\Games` rather than `\\?\D:\Games` wherever both work: other
/// programs and people read these.
pub fn canonicalize(path: impl AsRef<Path>) -> Result<PathBuf> {
    dunce::canonicalize(path)
}

/// Listen where only this user can connect.
pub fn listen(path: &Path) -> Result<net::UnixListener> {
    net::UnixListener::bind(path)
}

/// Local connections have no file here, so whatever has one is not a socket.
pub fn is_socket(_meta: &Metadata) -> bool {
    false
}

/// A link to a file needs Windows' Developer Mode or an administrator. A link to a
/// folder does not: where it is refused, a junction does the same.
pub fn symlink(target: impl AsRef<Path>, link: impl AsRef<Path>) -> Result<()> {
    let (target, link) = (target.as_ref(), link.as_ref());
    let beside = link.parent().unwrap_or(Path::new("")).join(target);
    if !beside.is_dir() {
        return std::os::windows::fs::symlink_file(target, link);
    }
    match std::os::windows::fs::symlink_dir(target, link) {
        Err(e) if e.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD as i32) => {
            junction::create(beside, link)
        }
        result => result,
    }
}

/// Remove a link, never what it points to. A link to a folder counts as a folder.
pub fn remove_link(link: impl AsRef<Path>) -> Result<()> {
    use std::os::windows::fs::MetadataExt;
    let link = link.as_ref();
    let meta = std::fs::symlink_metadata(link)?;
    if !meta.is_symlink() {
        return Err(Error::from(ErrorKind::InvalidInput));
    }
    match meta.file_attributes() & FILE_ATTRIBUTE_DIRECTORY {
        0 => std::fs::remove_file(link),
        _ => std::fs::remove_dir(link),
    }
}

/// Write a file or a directory's entries to the disk itself.
pub fn sync(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    let meta = std::fs::metadata(path)?;
    // Windows flushes only what may be written.
    if meta.is_file() && meta.permissions().readonly() {
        return Ok(());
    }
    let opened = File::options()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path);
    match opened.and_then(|file| file.sync_all()) {
        // Not every filesystem can flush a folder (exFAT cannot); NTFS journals them.
        Err(_) if meta.is_dir() => Ok(()),
        result => result,
    }
}

pub fn free_bytes(path: &Path) -> Result<u64> {
    let mut free = 0;
    // SAFETY: a valid path and a writable count.
    check(unsafe {
        GetDiskFreeSpaceExW(wide_path(path)?.as_ptr(), &mut free, null_mut(), null_mut())
    })?;
    Ok(free)
}

/// The volume, by its serial number: it stays when the drive letter changes.
pub fn filesystem_id(path: &Path) -> Option<u64> {
    Some(file_id(path).ok()?.device).filter(|id| *id != 0)
}

/// The volume's serial number, its name and its size.
pub fn volume(path: &Path) -> Option<(u64, String, u64)> {
    let mut root = [0u16; 261];
    let path = wide_path(path).ok()?;
    // SAFETY: a valid path and a buffer with its length.
    check(unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) })
        .ok()?;
    let (mut name, mut serial, mut bytes) = ([0u16; 261], 0, 0);
    // SAFETY: the root from above, a buffer with its length, and a writable count.
    check(unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            name.as_mut_ptr(),
            name.len() as u32,
            &mut serial,
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        )
    })
    .ok()?;
    // SAFETY: as above.
    let _ = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut bytes, null_mut()) };
    let text = |wide: &[u16]| {
        let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    };
    let name = match text(&name).trim() {
        "" => {
            let root = text(&root);
            let letter = root
                .trim_start_matches(r"\\?\")
                .trim_end_matches(['\\', ':']);
            format!("Drive {letter}")
        }
        name => name.to_string(),
    };
    Some((u64::from(serial), name, bytes))
}

pub fn file_id(path: &Path) -> Result<FileId> {
    open_file_id(&open_any(path, 0)?)
}

/// The same without following a link at the end of the path.
pub fn link_id(path: &Path) -> Result<FileId> {
    open_file_id(&open_any(path, FILE_FLAG_OPEN_REPARSE_POINT)?)
}

/// Open a file or folder only to ask about it.
fn open_any(path: &Path, flags: u32) -> Result<File> {
    File::options()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | flags)
        .open(path)
}

pub fn open_file_id(file: &File) -> Result<FileId> {
    // SAFETY: a plain C struct, filled in for an open handle.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    check(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) })?;
    Ok(FileId {
        device: u64::from(info.dwVolumeSerialNumber),
        inode: u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
    })
}

/// Renames, but never over something that is already there.
pub fn rename_new(source: &Path, destination: &Path) -> Result<()> {
    let (from, to) = (wide_path(source)?, wide_path(destination)?);
    // SAFETY: valid NUL-terminated paths. Without the flag to replace, Windows refuses.
    check(unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) })
}

/// Where a path is, below the real path of its root. The same folder can also be
/// written with short names (`ATSARY~1`) or in other letter case, so its real path is
/// asked for; the last part stays as it is, for [`open_beneath`] to refuse a link.
pub fn below<'a>(path: &'a Path, root: &Path) -> Option<std::borrow::Cow<'a, Path>> {
    let folder = canonicalize(path.parent()?).ok()?;
    let folder = folder.strip_prefix(canonicalize(root).ok()?).ok()?;
    Some(folder.join(path.file_name()?).into())
}

/// Open a file below `root`. Every folder on the way stays open without permission to
/// rename or delete it, so none can be swapped for a link while the file is opened.
pub fn open_beneath(root: &Path, relative: &Path) -> Result<File> {
    let hold = |path: &Path| -> Result<File> {
        let folder = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        match folder.metadata()?.is_dir() {
            true => Ok(folder),
            false => Err(Error::from(ErrorKind::NotADirectory)),
        }
    };
    let mut path = root.to_path_buf();
    let mut held = vec![hold(&path)?];
    let parts: Vec<_> = relative.components().collect();
    let Some((name, folders)) = parts.split_last() else {
        return Err(Error::from(ErrorKind::InvalidInput));
    };
    for folder in folders {
        path.push(folder);
        held.push(hold(&path)?);
    }
    path.push(name);
    let file = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)?;
    match file.metadata()?.is_symlink() {
        true => Err(Error::other("The path ends in a link")),
        false => Ok(file),
    }
}

/// A place no file reaches. Windows' locks also stop others from reading the locked
/// bytes, so the lock is not put on the contents.
fn lock_place() -> OVERLAPPED {
    // SAFETY: a plain C struct.
    let mut place: OVERLAPPED = unsafe { std::mem::zeroed() };
    place.Anonymous.Anonymous.OffsetHigh = 0x7fff_ffff;
    place
}

/// Take the exclusive lock on an open file, without waiting.
pub fn try_lock(file: &File) -> bool {
    let mut place = lock_place();
    // SAFETY: an open file and a place that outlives this call, which does not wait.
    unsafe {
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut place,
        ) != 0
    }
}

pub fn unlock(file: &File) {
    let mut place = lock_place();
    // SAFETY: as in `try_lock`.
    unsafe {
        UnlockFileEx(file.as_raw_handle(), 0, 1, 0, &mut place);
    }
}

// ---- The computer ----

pub fn computer_name() -> String {
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    // SAFETY: a writable buffer of the given length.
    if unsafe { GetComputerNameExW(ComputerNameDnsHostname, name.as_mut_ptr(), &mut length) } == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&name[..length as usize])
}

/// Seconds since the computer started, without the time it slept.
pub fn uptime() -> Option<f64> {
    let mut time = 0;
    // SAFETY: a writable count of 100 ns steps.
    check(unsafe { QueryUnbiasedInterruptTime(&mut time) }).ok()?;
    Some(time as f64 / STEPS as f64)
}

/// How far this computer's clock is ahead of UTC at that moment.
pub fn local_offset_secs(unix: i64) -> i64 {
    let time = |steps: i64| FILETIME {
        dwLowDateTime: steps as u32,
        dwHighDateTime: (steps >> 32) as u32,
    };
    let utc = unix * STEPS + EPOCH;
    // SAFETY: plain C structs, each filled in before it is read.
    unsafe {
        let (mut there, mut here): (SYSTEMTIME, SYSTEMTIME) = std::mem::zeroed();
        let mut local = time(0);
        if FileTimeToSystemTime(&time(utc), &mut there) == 0
            || SystemTimeToTzSpecificLocalTime(null(), &there, &mut here) == 0
            || SystemTimeToFileTime(&here, &mut local) == 0
        {
            return 0;
        }
        let local = i64::from(local.dwHighDateTime) << 32 | i64::from(local.dwLowDateTime);
        (local - utc) / STEPS
    }
}

// ---- Processes ----

fn open_process(pid: u32, access: u32) -> Result<OwnedHandle> {
    // SAFETY: any process ID may be asked for.
    handle(unsafe { OpenProcess(access, 0, pid) })
}

/// When a process started. With its ID this names one process for good: Windows gives
/// the ID to another only later. `None` once it has ended.
pub fn process_started(pid: u32) -> Option<u64> {
    let process =
        open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE).ok()?;
    let raw = process.as_raw_handle();
    // An ended process can still be opened while someone holds it.
    // SAFETY: a valid handle, asked without waiting.
    if unsafe { WaitForSingleObject(raw, 0) } != WAIT_TIMEOUT {
        return None;
    }
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut started, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: a valid handle and four writable times.
    check(unsafe { GetProcessTimes(raw, &mut started, &mut ended, &mut kernel, &mut user) })
        .ok()?;
    Some(u64::from(started.dwHighDateTime) << 32 | u64::from(started.dwLowDateTime))
}

/// A process and all it started, itself first. Windows has no process groups to ask;
/// a parent's ID can have been used again, so a child must also be the younger one.
fn tree(leader: u32) -> Vec<u32> {
    let mut all = Vec::new();
    // SAFETY: takes no pointers.
    if let Ok(list) = handle(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) {
        // SAFETY: a plain C struct that must know its own size.
        let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        // SAFETY: a valid snapshot and a writable entry.
        let mut more = unsafe { Process32FirstW(list.as_raw_handle(), &mut entry) };
        while more != 0 {
            all.push((entry.th32ProcessID, entry.th32ParentProcessID));
            // SAFETY: as above.
            more = unsafe { Process32NextW(list.as_raw_handle(), &mut entry) };
        }
    }
    let mut found = vec![(leader, process_started(leader).unwrap_or(0))];
    let mut next = 0;
    while let Some(&(parent, since)) = found.get(next) {
        for &(pid, _) in all.iter().filter(|(pid, of)| *of == parent && *pid != 0) {
            if let Some(started) = process_started(pid).filter(|started| *started >= since) {
                if found.iter().all(|(known, _)| *known != pid) {
                    found.push((pid, started));
                }
            }
        }
        next += 1;
    }
    found.into_iter().map(|(pid, _)| pid).collect()
}

/// Windows gives a new program every handle that may be inherited, also the output this
/// one was started with. Whoever reads that output would then wait for the new program
/// to end too. A child that is meant to have it still gets it, as a copy.
fn keep_output() {
    for stream in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: a missing or closed stream only makes the call fail.
        unsafe {
            SetHandleInformation(GetStdHandle(stream), HANDLE_FLAG_INHERIT, 0);
        }
    }
}

/// Start the program without a console window and apart from this one's Ctrl+C.
/// [`close_group`] and [`kill_group`] find what it starts by asking Windows.
pub fn own_group(command: &mut Command) -> &mut Command {
    keep_output();
    command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
}

/// Start the program without a console window, behind others when it is gentle.
pub(crate) fn quiet(command: &mut Command, gentle: bool) -> &mut Command {
    let priority = if gentle {
        BELOW_NORMAL_PRIORITY_CLASS
    } else {
        0
    };
    command.creation_flags(CREATE_NO_WINDOW | priority)
}

/// Start the program on its own: closing what started it does not end it.
pub fn detach(command: &mut Command) -> &mut Command {
    own_group(command)
}

/// Ask a process and what it started to close, as the X of their windows does. A
/// program without a window does not notice. `leader` must not have been waited for.
pub fn close_group(leader: u32) {
    unsafe extern "system" fn close(window: HWND, processes: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `processes` is the list below, which outlives the enumeration.
        unsafe {
            let processes = &*(processes as *const Vec<u32>);
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if processes.contains(&owner) && IsWindowVisible(window) != 0 {
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
        }
        1
    }
    let processes = tree(leader);
    // SAFETY: the callback only reads the list while this call lasts.
    unsafe {
        EnumWindows(Some(close), &processes as *const Vec<u32> as LPARAM);
    }
}

/// End a process and what it started at once, under the same condition.
pub fn kill_group(leader: u32) {
    for pid in tree(leader) {
        if let Ok(process) = open_process(pid, PROCESS_TERMINATE) {
            // SAFETY: a valid handle with the right to end the process.
            unsafe {
                TerminateProcess(process.as_raw_handle(), 1);
            }
        }
    }
}

/// Windows has no groups. What a game started is found through the game itself, as
/// long as that runs; nothing is known of it afterwards.
pub fn leads_group(_pid: u32) -> bool {
    false
}

/// See [`leads_group`].
pub fn group_alive(_leader: u32) -> bool {
    false
}

/// Ask a process and what it started to close, or with `force` end them. The caller
/// must know that the ID is still that process's.
pub fn end_process(pid: u32, force: bool) {
    match force {
        true => kill_group(pid),
        false => close_group(pid),
    }
}

/// Low priority and without a window. Unlike on Linux it goes on if Marquee is killed.
pub fn background(command: &mut Command) -> &mut Command {
    quiet(command, true)
}
