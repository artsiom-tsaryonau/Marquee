use crate::{AppError, Result};
use marquee_platform::OpenOptionsExt;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::path::{Path, PathBuf};

pub fn private_directory(path: &Path) -> Result<()> {
    if !marquee_platform::private_directory(path)? {
        return Err(AppError::new(
            "MANAGER_PRIVATE_PATH",
            "Manager directory must be owned by this user with mode 700",
        ));
    }
    Ok(())
}

pub fn socket(data: &Path) -> Result<PathBuf> {
    let data = marquee_platform::canonicalize(data)?;
    // Short paths also work with deeply nested isolated library directories.
    let parent = marquee_platform::socket_folder("marquee-manager");
    private_directory(&parent)?;
    let key = format!("{:x}", Sha256::digest(data.as_os_str().as_encoded_bytes()));
    if cfg!(windows) {
        // Only the name of a pipe: nothing is created here.
        return Ok(parent.join(format!("{}.sock", &key[..24])));
    }
    let dir = parent.join(&key[..24]);
    private_directory(&dir)?;
    Ok(dir.join("ipc.sock"))
}

pub struct Lock(File);
impl Lock {
    pub fn acquire(data: &Path) -> Result<Self> {
        let dir = data.join("manager");
        private_directory(&dir)?;
        let file = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(marquee_platform::O_NOFOLLOW)
            .open(dir.join("instance.lock"))?;
        // Held for the whole service.
        if !marquee_platform::try_lock(&file) {
            return Err(AppError::new(
                "MANAGER_BUSY",
                "A manager already owns this data directory",
            ));
        }
        Ok(Self(file))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        marquee_platform::unlock(&self.0);
    }
}

pub fn same_user(stream: &marquee_platform::net::UnixStream) -> Result<()> {
    if !marquee_platform::same_user(stream) {
        return Err(AppError::new(
            "MANAGER_PEER",
            "Manager connection requires the same local user",
        ));
    }
    Ok(())
}
