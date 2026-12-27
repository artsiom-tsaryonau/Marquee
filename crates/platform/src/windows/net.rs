//! Local connections between Marquee's own programs, as named pipes.
//!
//! They carry the names of the Unix sockets they stand in for. Windows has Unix
//! sockets too, but there a connection closed right after an answer was now and then
//! never seen to end, or was reset and lost the answer (build 26300, about one in a
//! few hundred).
//!
//! The path only names the pipe: no file is made, so none is left behind. A pipe lets
//! in this user alone and nobody from the network.

use super::{check, current_user, handle, open_process, private_list, same_sid, sid, token_user};
use sha2::{Digest, Sha256};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Pipes::*;
use windows_sys::Win32::System::Threading::{
    CreateEventW, WaitForSingleObject, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

const BUFFER: u32 = 64 * 1024;
/// How long to wait for a listener that is busy with others.
const BUSY: Duration = Duration::from_secs(10);

fn pipe_name(path: &Path) -> Result<Vec<u16>> {
    // One folder can be written in several ways; its real path is always the same.
    let path = match (path.parent().map(super::canonicalize), path.file_name()) {
        (Some(Ok(folder)), Some(name)) => folder.join(name),
        _ => std::path::absolute(path)?,
    };
    let digest = Sha256::digest(path.as_os_str().as_encoded_bytes());
    let name = format!(r"\\.\pipe\marquee-{digest:x}");
    Ok(name.encode_utf16().chain([0]).collect())
}

/// One operation that Windows finishes on its own time. Boxed: Windows keeps the
/// address until the operation has ended, and dropping waits for that.
struct Pending {
    pipe: Arc<OwnedHandle>,
    event: OwnedHandle,
    state: Box<OVERLAPPED>,
    running: bool,
}

impl Pending {
    fn new(pipe: &Arc<OwnedHandle>) -> Result<Self> {
        // SAFETY: an unnamed event that is reset by hand and starts unset.
        let event = handle(unsafe { CreateEventW(null(), 1, 0, null()) })?;
        // SAFETY: a plain C struct.
        let mut state: Box<OVERLAPPED> = Box::new(unsafe { std::mem::zeroed() });
        state.hEvent = event.as_raw_handle();
        Ok(Self {
            pipe: Arc::clone(pipe),
            event,
            state,
            running: false,
        })
    }

    /// Note how the system call that started the operation returned.
    fn started(&mut self, result: windows_sys::core::BOOL) -> Result<()> {
        if result == 0 {
            let error = Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(error);
            }
        }
        self.running = true;
        Ok(())
    }

    /// Whether it has ended after at most this many milliseconds.
    fn ended(&self, wait: u32) -> bool {
        // SAFETY: a valid event.
        unsafe { WaitForSingleObject(self.event.as_raw_handle(), wait) == WAIT_OBJECT_0 }
    }

    /// Wait for the end, at most `wait` milliseconds, and return the bytes moved.
    fn finish(&mut self, wait: u32) -> Result<usize> {
        let late = !self.ended(wait);
        if late {
            self.cancel();
        }
        let mut count = 0;
        // SAFETY: the state belongs to an operation started on this handle. Waiting
        // here is short: it has ended or was cancelled.
        let result = check(unsafe {
            GetOverlappedResult(self.pipe.as_raw_handle(), &*self.state, &mut count, 1)
        });
        self.running = false;
        match result {
            // It may have ended just before it was cancelled.
            Ok(()) => Ok(count as usize),
            Err(_) if late => Err(Error::from(ErrorKind::TimedOut)),
            Err(error) => Err(error),
        }
    }

    fn cancel(&self) {
        // SAFETY: as in `finish`.
        unsafe {
            CancelIoEx(self.pipe.as_raw_handle(), &*self.state);
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.running {
            self.cancel();
            let _ = self.finish(INFINITE);
        }
    }
}

// SAFETY: the raw pointers inside are this value's own event and offsets; Windows
// lets any thread wait for or cancel the operation.
unsafe impl Send for Pending {}

#[derive(Debug)]
pub struct UnixStream {
    pipe: Arc<OwnedHandle>,
    server: bool,
    read_wait: Arc<AtomicU32>,
    write_wait: Arc<AtomicU32>,
}

impl UnixStream {
    fn new(pipe: Arc<OwnedHandle>, server: bool) -> Self {
        Self {
            pipe,
            server,
            read_wait: Arc::new(AtomicU32::new(INFINITE)),
            write_wait: Arc::new(AtomicU32::new(INFINITE)),
        }
    }

    pub fn connect(path: impl AsRef<Path>) -> Result<Self> {
        let name = pipe_name(path.as_ref())?;
        let deadline = Instant::now() + BUSY;
        loop {
            // SAFETY: a valid name. The other end may learn who connects, not act as
            // this user.
            let opened = handle(unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    null_mut(),
                )
            });
            match opened {
                Ok(pipe) => return Ok(Self::new(Arc::new(pipe), false)),
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && Instant::now() < deadline =>
                {
                    // SAFETY: a valid name. Whatever ends the wait, the next try tells.
                    unsafe {
                        WaitNamedPipeW(name.as_ptr(), 50);
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    pub fn try_clone(&self) -> Result<Self> {
        Ok(Self {
            pipe: Arc::clone(&self.pipe),
            server: self.server,
            read_wait: Arc::clone(&self.read_wait),
            write_wait: Arc::clone(&self.write_wait),
        })
    }

    pub fn set_read_timeout(&self, limit: Option<Duration>) -> Result<()> {
        set_limit(&self.read_wait, limit)
    }

    pub fn set_write_timeout(&self, limit: Option<Duration>) -> Result<()> {
        set_limit(&self.write_wait, limit)
    }

    /// The process at the other end.
    fn peer(&self) -> Result<u32> {
        let mut pid = 0;
        let pipe = self.pipe.as_raw_handle();
        // SAFETY: a valid pipe and a writable process ID.
        check(unsafe {
            match self.server {
                true => GetNamedPipeClientProcessId(pipe, &mut pid),
                false => GetNamedPipeServerProcessId(pipe, &mut pid),
            }
        })?;
        Ok(pid)
    }
}

fn set_limit(limit: &AtomicU32, value: Option<Duration>) -> Result<()> {
    let wait = match value {
        None => INFINITE,
        Some(Duration::ZERO) => return Err(Error::from(ErrorKind::InvalidInput)),
        Some(time) => u32::try_from(time.as_millis())
            .unwrap_or(INFINITE - 1)
            .clamp(1, INFINITE - 1),
    };
    limit.store(wait, Relaxed);
    Ok(())
}

/// Whether the other end of a local connection is a program of this user.
pub fn same_user(stream: &UnixStream) -> bool {
    let users = stream
        .peer()
        .and_then(|pid| open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION))
        .and_then(|process| token_user(process.as_raw_handle()))
        .and_then(|peer| Ok((peer, current_user()?)));
    users.is_ok_and(|(peer, me)| same_sid(sid(&peer), sid(&me)))
}

/// How a pipe says that the other end is closed and everything was read.
fn ended(error: &Error) -> bool {
    [ERROR_BROKEN_PIPE, ERROR_PIPE_NOT_CONNECTED]
        .iter()
        .any(|code| error.raw_os_error() == Some(*code as i32))
}

impl Read for &UnixStream {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let mut pending = Pending::new(&self.pipe)?;
        // SAFETY: the buffer outlives the operation: `finish`, or dropping `pending`,
        // waits for its end before this function returns.
        let result = unsafe {
            ReadFile(
                self.pipe.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len().min(u32::MAX as usize) as u32,
                null_mut(),
                &mut *pending.state,
            )
        };
        let read = pending
            .started(result)
            .and_then(|()| pending.finish(self.read_wait.load(Relaxed)));
        match read {
            Err(error) if ended(&error) => Ok(0),
            result => result,
        }
    }
}

impl Write for &UnixStream {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let mut pending = Pending::new(&self.pipe)?;
        // SAFETY: as in `read`.
        let result = unsafe {
            WriteFile(
                self.pipe.as_raw_handle(),
                bytes.as_ptr(),
                bytes.len().min(BUFFER as usize) as u32,
                null_mut(),
                &mut *pending.state,
            )
        };
        pending
            .started(result)
            .and_then(|()| pending.finish(self.write_wait.load(Relaxed)))
    }

    /// What was written is the other end's to read, also after this end is closed.
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Read for UnixStream {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        (&*self).read(buffer)
    }
}

impl Write for UnixStream {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        (&*self).write(bytes)
    }
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

/// Every caller gets a pipe of its own; one is always kept waiting for the next.
pub struct UnixListener {
    name: Vec<u16>,
    next: Mutex<Pending>,
    nonblocking: AtomicBool,
}

impl UnixListener {
    /// Fails when the name is taken, by another listener or another user.
    pub fn bind(path: impl AsRef<Path>) -> Result<Self> {
        let name = pipe_name(path.as_ref())?;
        let next = waiting(&name, true).map_err(|error| match error.raw_os_error() {
            Some(code) if code == ERROR_ACCESS_DENIED as i32 => Error::from(ErrorKind::AddrInUse),
            _ => error,
        })?;
        Ok(Self {
            name,
            next: Mutex::new(next),
            nonblocking: AtomicBool::new(false),
        })
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        self.nonblocking.store(nonblocking, Relaxed);
        Ok(())
    }

    /// The next caller. The second value is there because a Unix socket has one.
    pub fn accept(&self) -> Result<(UnixStream, ())> {
        let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if self.nonblocking.load(Relaxed) && !next.ended(0) {
                return Err(Error::from(ErrorKind::WouldBlock));
            }
            let connected = next.finish(INFINITE);
            let taken = std::mem::replace(&mut *next, waiting(&self.name, false)?);
            // Someone who connected and left at once is no caller.
            if connected.is_ok() {
                return Ok((UnixStream::new(Arc::clone(&taken.pipe), true), ()));
            }
        }
    }

    pub fn incoming(&self) -> impl Iterator<Item = Result<UnixStream>> + '_ {
        std::iter::from_fn(|| Some(self.accept().map(|(stream, _)| stream)))
    }
}

/// A new pipe of this name that waits for a caller.
fn waiting(name: &[u16], first: bool) -> Result<Pending> {
    let descriptor = private_list(false)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let first = if first {
        FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        0
    };
    // SAFETY: a valid name and attributes that outlive the call.
    let pipe = handle(unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            &attributes,
        )
    })?;
    let mut pending = Pending::new(&Arc::new(pipe))?;
    // SAFETY: a valid pipe, and a state that stays where it is until the end.
    let result = unsafe { ConnectNamedPipe(pending.pipe.as_raw_handle(), &mut *pending.state) };
    match pending.started(result) {
        // The caller was faster, or came and went. The first is no error; the second
        // shows when the pipe is read.
        Err(e)
            if [ERROR_PIPE_CONNECTED, ERROR_NO_DATA]
                .iter()
                .any(|code| e.raw_os_error() == Some(*code as i32)) =>
        {
            pending.connected()?;
        }
        result => result?,
    }
    Ok(pending)
}

impl Pending {
    /// Mark an operation as ended that Windows never had to start.
    fn connected(&mut self) -> Result<()> {
        use windows_sys::Win32::System::Threading::SetEvent;
        // SAFETY: a valid event. A zeroed state reads as success with no bytes.
        check(unsafe { SetEvent(self.event.as_raw_handle()) })
    }
}
