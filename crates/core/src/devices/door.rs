//! The way from the encrypted connections to the HTTP server behind them, which only
//! [`Door::connect`] can use.
use crate::error::Result;
use tiny_http::{Request, Server};

/// A socket in a private folder.
#[cfg(unix)]
pub(super) struct Door {
    folder: tempfile::TempDir,
}

#[cfg(unix)]
impl Door {
    pub fn open() -> Result<(Server, Self)> {
        let folder = tempfile::Builder::new().prefix("marquee-").tempdir()?;
        let server = Server::http_unix(&folder.path().join("devices"))
            .map_err(|e| super::err(e.to_string()))?;
        Ok((server, Self { folder }))
    }

    pub async fn connect(&self) -> std::io::Result<Inside> {
        let stream = tokio::net::UnixStream::connect(self.folder.path().join("devices")).await?;
        Ok(Inside { stream })
    }

    /// Nobody else can reach the socket.
    pub fn admits(&self, _request: &Request) -> bool {
        true
    }
}

#[cfg(unix)]
pub(super) struct Inside {
    pub stream: tokio::net::UnixStream,
}

/// The HTTP server cannot listen on anything but a port here, which every program on
/// this computer can reach. So it answers only the connections made by this door,
/// known by the port they come from.
#[cfg(windows)]
#[derive(Default)]
pub(super) struct Door {
    port: u16,
    ours: std::sync::Mutex<std::collections::HashSet<u16>>,
}

#[cfg(windows)]
impl Door {
    pub fn open() -> Result<(Server, Self)> {
        let server = Server::http("127.0.0.1:0").map_err(|e| super::err(e.to_string()))?;
        let port = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| super::err("The device server has no port"))?
            .port();
        let door = Self {
            port,
            ..Self::default()
        };
        Ok((server, door))
    }

    pub async fn connect(&self) -> std::io::Result<Inside<'_>> {
        let here = std::net::Ipv4Addr::LOCALHOST;
        let socket = tokio::net::TcpSocket::new_v4()?;
        socket.bind((here, 0).into())?;
        let port = socket.local_addr()?.port();
        // Known before it connects, and until it has closed.
        self.ports().insert(port);
        let known = Known { door: self, port };
        let stream = socket.connect((here, self.port).into()).await?;
        stream.set_nodelay(true)?;
        Ok(Inside { stream, known })
    }

    pub fn admits(&self, request: &Request) -> bool {
        request
            .remote_addr()
            .is_some_and(|from| from.ip().is_loopback() && self.ports().contains(&from.port()))
    }

    fn ports(&self) -> std::sync::MutexGuard<'_, std::collections::HashSet<u16>> {
        self.ours.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(windows)]
struct Known<'a> {
    door: &'a Door,
    port: u16,
}

#[cfg(windows)]
impl Drop for Known<'_> {
    fn drop(&mut self) {
        self.door.ports().remove(&self.port);
    }
}

/// One such connection. Fields drop in order: closed first, then forgotten.
#[cfg(windows)]
pub(super) struct Inside<'a> {
    pub stream: tokio::net::TcpStream,
    #[allow(dead_code)]
    known: Known<'a>,
}
