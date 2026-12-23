use crate::error::{AppError, Result};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

const USER_AGENT: &str = "Marquee/0.0 (https://github.com/artsiom-tsaryonau/Marquee)";
/// For requests that show what is in the owner's library: no link to a person.
const ANONYMOUS: &str = "Marquee";
pub const COVER_MAX_BYTES: u64 = 8 * 1024 * 1024;
pub const JSON_MAX_BYTES: u64 = 2 * 1024 * 1024;
pub const APPIMAGE_MAX_BYTES: u64 = 512 * 1024 * 1024;
pub const PORT_MAX_BYTES: u64 = 1024 * 1024 * 1024;

pub fn get_bytes(url: &str) -> Result<Vec<u8>> {
    read_limited(url, COVER_MAX_BYTES, Duration::from_secs(45))
}

/// Like [`get_bytes`], with room for a long series' episode list.
pub fn get_anonymous(url: &str) -> Result<Vec<u8>> {
    read_response(
        call_as(url, Duration::from_secs(20), ANONYMOUS)?,
        2 * COVER_MAX_BYTES,
    )
}

pub fn get_json(url: &str) -> Result<serde_json::Value> {
    let bytes = read_limited(url, JSON_MAX_BYTES, Duration::from_secs(45))?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Stream `url` to `dest`, hashing as we go. Returns lowercase sha256 hex.
/// Does not decide whether the URL or hash is acceptable; callers that install
/// programs use [`download_verified`].
pub fn download_file(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    timeout: Duration,
    mut on_progress: impl FnMut(u64),
) -> Result<String> {
    download_file_checked(url, dest, max_bytes, timeout, |n| {
        on_progress(n);
        Ok(())
    })
}

/// Cancellable transport; a failed progress checkpoint aborts and removes partial bytes.
pub fn download_file_checked(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    timeout: Duration,
    mut on_progress: impl FnMut(u64) -> Result<()>,
) -> Result<String> {
    let result = stream_to_file(url, dest, max_bytes, timeout, &mut on_progress);
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

fn stream_to_file(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    timeout: Duration,
    on_progress: &mut impl FnMut(u64) -> Result<()>,
) -> Result<String> {
    // A file server does not need to know whose Marquee asks.
    let resp = call_as(url, timeout, ANONYMOUS)?;
    let mut reader = resp.into_reader();
    let mut file = File::create(dest)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > max_bytes {
            let _ = std::fs::remove_file(dest);
            return Err(AppError::new(
                "NETWORK",
                format!("download exceeded {} MiB", max_bytes / (1024 * 1024)),
            ));
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        on_progress(total)?;
    }
    file.sync_all()?;
    Ok(format!("{:x}", hasher.finalize()))
}

fn read_limited(url: &str, max_bytes: u64, timeout: Duration) -> Result<Vec<u8>> {
    read_response(call(url, timeout)?, max_bytes)
}

fn read_response(resp: ureq::Response, max_bytes: u64) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    resp.into_reader()
        .take(max_bytes + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(AppError::new(
            "NETWORK",
            format!("download exceeded {} MiB", max_bytes / (1024 * 1024)),
        ));
    }
    Ok(buf)
}

fn call(url: &str, timeout: Duration) -> Result<ureq::Response> {
    call_as(url, timeout, USER_AGENT)
}

fn call_as(url: &str, timeout: Duration, agent: &str) -> Result<ureq::Response> {
    let mut req = ureq::get(url).set("User-Agent", agent).timeout(timeout);
    if url.contains("api.github.com") {
        req = req
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
    }
    let resp = req.call().map_err(|err| match err {
        ureq::Error::Status(404, _) => AppError::new("NOT_FOUND", format!("not found: {url}")),
        other => AppError::new("NETWORK", other.to_string()),
    })?;
    let status = resp.status();
    if status == 404 {
        return Err(AppError::new("NOT_FOUND", format!("not found: {url}")));
    }
    if !(200..300).contains(&status) {
        return Err(AppError::new("NETWORK", format!("HTTP {status} for {url}")));
    }
    Ok(resp)
}

/// GET JSON with a bearer token (used for provider APIs that need a key).
pub fn get_json_bearer(url: &str, token: &str) -> Result<serde_json::Value> {
    let resp = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .set("Authorization", &format!("Bearer {token}"))
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(401 | 403, _) => {
                AppError::new("NETWORK", "The provider rejected the API key")
            }
            ureq::Error::Status(404, _) => AppError::new("NOT_FOUND", format!("not found: {url}")),
            other => AppError::new("NETWORK", other.to_string()),
        })?;
    let mut buf = Vec::new();
    resp.into_reader()
        .take(JSON_MAX_BYTES + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > JSON_MAX_BYTES {
        return Err(AppError::new("NETWORK", "response too large"));
    }
    Ok(serde_json::from_slice(&buf)?)
}

/// Where a verified download is allowed to come from.
pub enum UrlRule<'a> {
    /// Any HTTPS URL without credentials or an explicit port.
    Https,
    /// `https://github.com/{repo}/releases/download/...`
    GithubRelease(&'a str),
    /// One exact URL.
    Exact(&'a str),
    /// Test servers on `127.0.0.1` only.
    #[cfg(test)]
    Loopback,
}

pub fn github_release_asset(url: &str, repo: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    if host != "github.com" || host.contains('@') || host.contains(':') {
        return false;
    }
    let parts: Vec<_> = repo.split('/').filter(|part| !part.is_empty()).collect();
    if parts.len() != 2 || parts.iter().any(|part| part.contains('.')) {
        return false;
    }
    let prefix = format!("{repo}/releases/download/");
    path.to_ascii_lowercase()
        .starts_with(&prefix.to_ascii_lowercase())
        && !path.split('/').any(|part| part == "." || part == "..")
}

fn allows(rule: &UrlRule<'_>, url: &str) -> bool {
    match rule {
        UrlRule::Exact(expected) => url == *expected,
        UrlRule::GithubRelease(repo) => github_release_asset(url, repo),
        UrlRule::Https => {
            let Some(rest) = url.strip_prefix("https://") else {
                return false;
            };
            let host = rest.split('/').next().unwrap_or("");
            !host.is_empty() && !host.contains('@') && !host.contains(':')
        }
        #[cfg(test)]
        UrlRule::Loopback => url.starts_with("http://127.0.0.1:"),
    }
}

/// Download `url` only when it matches `rule`, and only keep it when the SHA-256 matches.
pub fn download_verified(
    url: &str,
    expected_sha256: &str,
    rule: &UrlRule<'_>,
    dest: &Path,
    max_bytes: u64,
    timeout: Duration,
    mut on_progress: impl FnMut(u64) -> Result<()>,
) -> Result<String> {
    let expected = expected_sha256.to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::new(
            "CHECKSUM",
            "download has no reviewed SHA-256",
        ));
    }
    if !allows(rule, url) {
        return Err(AppError::new(
            "NETWORK",
            "download URL is outside the recipe's allowed location",
        ));
    }
    let got = download_file_checked(url, dest, max_bytes, timeout, &mut on_progress)?;
    if got != expected {
        let _ = std::fs::remove_file(dest);
        return Err(AppError::new(
            "CHECKSUM",
            "download checksum did not match its reviewed or published digest",
        ));
    }
    Ok(got)
}

/// Download a text file (for example a database list) up to `max_bytes`.
pub fn get_text_limited(url: &str, max_bytes: u64) -> Result<String> {
    let bytes = read_limited(url, max_bytes, Duration::from_secs(120))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_download_removes_partial_bytes() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/engine", server.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 131072\r\nConnection: close\r\n\r\n",
            );
            let _ = stream.write_all(&vec![b'x'; 131072]);
        });
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("partial");
        let error = download_file_checked(&url, &file, 1024 * 1024, Duration::from_secs(5), |_| {
            Err(AppError::new("PORT_CANCELLED", "cancel"))
        })
        .unwrap_err();
        assert_eq!(error.code, "PORT_CANCELLED");
        assert!(!file.exists());
        worker.join().unwrap();
    }

    #[test]
    fn github_release_urls_stay_on_the_named_repository() {
        let repo = "HarbourMasters/Shipwright";
        let ok =
            "https://github.com/HarbourMasters/Shipwright/releases/download/9.3.1/SoH.AppImage";
        assert!(super::github_release_asset(ok, repo));
        for rejected in [
            "http://github.com/HarbourMasters/Shipwright/releases/download/9.3.1/SoH.AppImage",
            "https://github.com.evil/HarbourMasters/Shipwright/releases/download/9.3.1/SoH.AppImage",
            "https://user@github.com/HarbourMasters/Shipwright/releases/download/9.3.1/SoH.AppImage",
            "https://example.invalid/SoH.AppImage",
            "https://github.com/other/Shipwright/releases/download/9.3.1/SoH.AppImage",
            "https://github.com/HarbourMasters/Shipwright/releases/download/../secret",
        ] {
            assert!(!super::github_release_asset(rejected, repo), "{rejected}");
        }
    }

    #[test]
    fn verified_download_rejects_a_bad_hash_and_removes_the_file() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/engine", server.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nabcd",
            );
        });
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("engine");
        let error = download_verified(
            &url,
            &"ab".repeat(32),
            &UrlRule::Loopback,
            &file,
            1024,
            Duration::from_secs(5),
            |_| Ok(()),
        )
        .unwrap_err();
        assert_eq!(error.code, "CHECKSUM");
        assert!(!file.exists());
        worker.join().unwrap();
    }
}
