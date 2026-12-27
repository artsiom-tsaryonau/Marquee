// What a Marquee binary is built from. `build.rs` includes this file to stamp
// each build, and the running program uses it to see whether the source tree
// has moved on since. (No `//!` comment: it must also work through `include!`.)

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Paths under the repository root. Missing ones are skipped.
pub const INPUTS: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "crates",
    "catalog",
    "apps/desktop/src",
    "apps/desktop/public",
    "apps/desktop/index.html",
    "apps/desktop/package.json",
    "apps/desktop/pnpm-lock.yaml",
    "apps/desktop/vite.config.ts",
    "apps/desktop/svelte.config.js",
    "apps/desktop/tsconfig.json",
    "apps/desktop/src-tauri/src",
    "apps/desktop/src-tauri/Cargo.toml",
    "apps/desktop/src-tauri/build.rs",
    "apps/desktop/src-tauri/tauri.conf.json",
    "apps/desktop/src-tauri/capabilities",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    /// SHA-256 over every input's path and contents.
    pub digest: String,
    /// The newest input's modification time, in seconds since 1970.
    pub newest: u64,
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if !meta.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // Tests and caches do not change what a binary does.
        if name.starts_with('.') || matches!(name.as_ref(), "tests" | "__pycache__" | "target") {
            continue;
        }
        collect(&entry.path(), out)?;
    }
    Ok(())
}

pub fn scan(root: &Path) -> std::io::Result<Stamp> {
    let mut files = Vec::new();
    for input in INPUTS {
        let path = root.join(input);
        if path.exists() {
            collect(&path, &mut files)?;
        }
    }
    files.sort();
    let mut hash = Sha256::new();
    let mut newest = 0;
    for file in files {
        let contents = std::fs::read(&file)?;
        let name = file.strip_prefix(root).unwrap_or(&file).to_string_lossy();
        let name = name.replace('\\', "/");
        hash.update(name.as_bytes());
        hash.update([0]);
        hash.update((contents.len() as u64).to_le_bytes());
        hash.update(&contents);
        let modified = std::fs::metadata(&file)?.modified()?;
        if let Ok(age) = modified.duration_since(std::time::UNIX_EPOCH) {
            newest = newest.max(age.as_secs());
        }
    }
    Ok(Stamp {
        digest: format!("{:x}", hash.finalize()),
        newest,
    })
}
