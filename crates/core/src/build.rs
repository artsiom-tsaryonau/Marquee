//! Which source this program was built from, and whether that source has since
//! changed. The desktop app, `marquee` and the web UI each run their own build,
//! so an old one can show other content than a new one over the same library.

use crate::build_inputs::scan;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const COMMIT: &str = env!("MARQUEE_COMMIT");
const SOURCE_DIGEST: &str = env!("MARQUEE_SOURCE_DIGEST");

/// When the newest source file of this build was last changed. Later source has
/// a larger value, so it orders builds.
pub fn source_time() -> u64 {
    env!("MARQUEE_SOURCE_TIME").parse().unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildInfo {
    pub commit: String,
    pub source_time: u64,
    /// The source tree this was built from now differs. False when there is no
    /// source tree here (an installed copy) and so nothing to compare.
    pub outdated: bool,
    /// `linux`, `macos` or `windows`: the pages offer what works there.
    pub os: &'static str,
}

fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn differs(root: &Path, built: &str) -> bool {
    if built.is_empty() || !root.join("crates/core/Cargo.toml").is_file() {
        return false;
    }
    // A file that cannot be read says nothing either way.
    scan(root).is_ok_and(|now| now.digest != built)
}

pub fn info() -> BuildInfo {
    BuildInfo {
        commit: COMMIT.to_string(),
        source_time: source_time(),
        outdated: differs(&source_root(), SOURCE_DIGEST),
        os: std::env::consts::OS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_a_change_to_what_gets_built_makes_a_build_outdated() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for dir in ["crates/core/src", "crates/core/tests", "catalog", "docs"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("crates/core/Cargo.toml"), "a").unwrap();
        fs::write(root.join("catalog/entry.json"), "{}").unwrap();
        let built = scan(root).unwrap().digest;
        assert!(!differs(root, &built));
        fs::write(root.join("docs/notes.md"), "words").unwrap();
        fs::write(root.join("crates/core/tests/more.rs"), "test").unwrap();
        assert!(!differs(root, &built));
        fs::write(root.join("catalog/entry.json"), "{\"new\":1}").unwrap();
        assert!(differs(root, &built));
        // Without the source tree there is nothing to compare against.
        fs::remove_file(root.join("crates/core/Cargo.toml")).unwrap();
        assert!(!differs(root, &built));
    }

    #[test]
    fn this_build_is_stamped() {
        assert!(!COMMIT.is_empty());
        assert_eq!(SOURCE_DIGEST.len(), 64);
        assert!(source_time() > 0);
    }
}
