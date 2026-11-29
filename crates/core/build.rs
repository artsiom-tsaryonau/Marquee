//! Stamps the build with what it was made from (`src/build_inputs.rs`).

use std::path::Path;
use std::process::Command;

#[allow(dead_code)]
mod inputs {
    include!("src/build_inputs.rs");
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for input in inputs::INPUTS {
        let path = root.join(input);
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    // A commit changes this file, so the commit shown stays the right one.
    let head_log = root.join(".git/logs/HEAD");
    if head_log.exists() {
        println!("cargo:rerun-if-changed={}", head_log.display());
    }
    let stamp = inputs::scan(&root).unwrap_or(inputs::Stamp {
        digest: String::new(),
        newest: 0,
    });
    let commit = git(&root, &["rev-parse", "--short", "HEAD"]).map(|commit| {
        let mut args = vec!["status", "--porcelain", "--"];
        args.extend(inputs::INPUTS);
        match git(&root, &args) {
            Some(changes) if changes.is_empty() => commit,
            _ => format!("{commit}+edited"),
        }
    });
    println!(
        "cargo:rustc-env=MARQUEE_COMMIT={}",
        commit.as_deref().unwrap_or("unknown")
    );
    println!("cargo:rustc-env=MARQUEE_SOURCE_DIGEST={}", stamp.digest);
    println!("cargo:rustc-env=MARQUEE_SOURCE_TIME={}", stamp.newest);
}
