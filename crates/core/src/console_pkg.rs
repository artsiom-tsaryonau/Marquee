//! Add PS4 and PS5 packages: unpack the package into the library as an ordinary
//! game folder. PS3 packages are installed by RPCS3 instead (`ps3_packages`).
//!
//! The unpackers are other people's programs. Each is downloaded on first use
//! from a pinned release, checked against its SHA-256, and run in a sandbox with
//! no network and no home folder, the package read-only and one new folder to
//! write into.
//!
//! - PS4: [ShadPKG](https://github.com/seregonwar/ShadPKG) 2.1.0. Base games
//!   only: it crashes on updates.
//! - PS5: `fpkg-cli` from
//!   [PSVIETHOA FPKG Builder](https://github.com/thanhsondev/PSVIETHOA-FPKG-Builder)
//!   3.3.0, for debug packages with an unencrypted image. Retail-encrypted
//!   packages are not handled. The project has no licence, so Marquee downloads
//!   it for this computer and never ships it.
use crate::add::{walk, Plan, Route};
use crate::error::{AppError, Result};
use crate::intake::{
    check_program_in_place, extract, free_bytes, game_roots, identify_game, kind_of,
    list_entries_within, require_preparation_space, Source, GAME_MAX_ENTRIES, GAME_MAX_TOTAL,
};
use crate::Core;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use uuid::Uuid;

const FREE_MARGIN: u64 = 1024 * 1024 * 1024;

struct Tool {
    folder: &'static str,
    url: &'static str,
    sha256: &'static str,
    /// The program, relative to the tool's folder.
    program: &'static str,
    /// For a `.tar.gz` download: the only folder in it that is kept.
    keep: Option<&'static str>,
}

const SHADPKG: Tool = Tool {
    folder: "shadpkg-2.1.0",
    url: "https://github.com/seregonwar/ShadPKG/releases/download/v2.1.0/shadpkg-debian",
    sha256: "8fb98f60a2bf0d3995b5635c1cb5f92964ceeb25bb0202822fa63ca7aa1cd8ee",
    program: "shadpkg",
    keep: None,
};

const FPKG_CLI: Tool = Tool {
    folder: "fpkg-cli-3.3.0",
    url: "https://github.com/thanhsondev/PSVIETHOA-FPKG-Builder/releases/download/v3.3.0/PSVIETHOA-FPKG-Builder-3.3.0-Linux-x64.tar.gz",
    sha256: "94a9408577632db21aed4bab15cd650df416a56cceb1b7c992d54bd75024fd7a",
    program: "fpkg-cli/fpkg-cli",
    keep: Some("fpkg-cli"),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Console {
    Ps4,
    Ps5,
}

impl Console {
    pub(crate) fn of(head: &[u8]) -> Option<Self> {
        if head.starts_with(b"\x7fCNT") {
            Some(Self::Ps4)
        } else if head.starts_with(b"\x7fFIH") {
            Some(Self::Ps5)
        } else {
            None
        }
    }

    fn system(self) -> &'static str {
        match self {
            Self::Ps4 => "ps4",
            Self::Ps5 => "ps5",
        }
    }

    fn tool(self) -> &'static Tool {
        match self {
            Self::Ps4 => &SHADPKG,
            Self::Ps5 => &FPKG_CLI,
        }
    }
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::new("PACKAGE", message)
}

fn head_of(path: &Path) -> Result<Vec<u8>> {
    let mut head = Vec::new();
    fs::File::open(path)?.take(8).read_to_end(&mut head)?;
    Ok(head)
}

/// What a package says it is, read from its own header.
struct Identity {
    title_id: String,
    title: Option<String>,
}

fn identify(path: &Path, console: Console) -> Result<Identity> {
    match console {
        Console::Ps4 => {
            let found = crate::console::inspect(path, "ps4")?;
            match found.role.as_str() {
                "update" => Err(invalid(
                    "A PS4 update. Marquee adds base games only; the unpackers crash on updates.",
                )),
                "dlc" => Err(invalid("A PS4 add-on. Marquee adds base games only.")),
                _ => {
                    let sfo = found
                        .metadata
                        .ok_or_else(|| invalid("The package does not say what game it is."))?;
                    Ok(Identity {
                        title_id: sfo.title_id,
                        title: Some(sfo.title),
                    })
                }
            }
        }
        Console::Ps5 => Ok(Identity {
            title_id: ps5_title_id(path)?,
            title: None,
        }),
    }
}

/// A debug package holds a PS4-style `CNT` block after its file system; the
/// content ID in it names the title.
fn ps5_title_id(path: &Path) -> Result<String> {
    let broken = || invalid("The PS5 package is incomplete or not a debug package.");
    let mut file = fs::File::open(path)?;
    let mut head = [0u8; 0x20];
    file.read_exact(&mut head).map_err(|_| broken())?;
    let word = |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().unwrap_or_default());
    let block = word(0x10).checked_add(word(0x18)).ok_or_else(broken)?;
    let mut cnt = [0u8; 0x64];
    file.seek(SeekFrom::Start(block)).map_err(|_| broken())?;
    file.read_exact(&mut cnt).map_err(|_| broken())?;
    let content_id = &cnt[0x40..0x64];
    let id = &content_id[7..16];
    if &cnt[..4] != b"\x7fCNT"
        || !id.starts_with(b"PPSA")
        || !id[4..].iter().all(u8::is_ascii_digit)
    {
        return Err(broken());
    }
    Ok(String::from_utf8_lossy(id).into_owned())
}

impl Core {
    pub(crate) fn plan_package(&self, path: &Path, console: Console) -> Result<Plan> {
        let mut plan = Plan::new(path, Route::UnpackPkg, "").system(console.system());
        let identity = match identify(path, console) {
            Ok(identity) => identity,
            Err(e) => {
                plan.route = Route::Refused;
                plan.note = e.message;
                return Ok(plan);
            }
        };
        if let Some(have) = self.installed_title(console.system(), &identity.title_id)? {
            plan.route = Route::InLibrary;
            plan.note = format!("Already in the library at {}.", have.display());
        }
        plan.id = Some(identity.title_id);
        plan.title = identity.title;
        Ok(plan)
    }

    /// Unpack a package, or an archive holding one package, into the library.
    /// Returns what was added.
    pub(crate) fn add_package(&self, path: &Path) -> Result<String> {
        if let Some(console) = Console::of(&head_of(path)?) {
            return self
                .unpack_package(path, console, |c, pkg, out| self.run_unpacker(c, pkg, out));
        }
        let kind = kind_of(path)?;
        let wanted: Vec<_> = list_entries_within(path, kind, GAME_MAX_ENTRIES, GAME_MAX_TOTAL)?
            .into_iter()
            .filter(|e| crate::intake::ext_of(&e.rel) == "pkg")
            .map(|e| {
                let name = PathBuf::from("package.pkg");
                (e, name)
            })
            .collect();
        let [(entry, name)] = wanted.as_slice() else {
            return Err(invalid("The archive must hold exactly one package."));
        };
        // Which console it is shows only once it is out, so it waits on the PS4
        // library's disk.
        let root = self.intake_root("ps4")?;
        require_preparation_space(free_bytes(&root), entry.size.saturating_add(FREE_MARGIN))?;
        let staging = Staging::new(&root)?;
        extract(path, kind, &wanted, &staging.0)?;
        let package = staging.0.join(name);
        let console = Console::of(&head_of(&package)?).ok_or_else(|| {
            invalid(
                "The archive holds a package Marquee cannot unpack. A PS3 package goes to \
                 `marquee add` on its own, outside the archive.",
            )
        })?;
        self.unpack_package(&package, console, |c, pkg, out| {
            self.run_unpacker(c, pkg, out)
        })
    }

    fn unpack_package(
        &self,
        package: &Path,
        console: Console,
        run: impl Fn(Console, &Path, &Path) -> Result<()>,
    ) -> Result<String> {
        let identity = identify(package, console)?;
        let system = console.system();
        if self.installed_title(system, &identity.title_id)?.is_some() {
            return Ok(format!("{} is already in the library.", identity.title_id));
        }
        let root = self.intake_root(system)?;
        // Games are compressed inside their package; twice its size covers them.
        let need = fs::metadata(package)?.len().saturating_mul(2);
        require_preparation_space(free_bytes(&root), need.saturating_add(FREE_MARGIN))?;
        let staging = Staging::new(&root)?;
        run(console, package, &staging.0)?;
        let game_dir = find_game(&staging.0)
            .ok_or_else(|| invalid("The package unpacked, but no game program came out of it."))?;
        let entries = walk(&game_dir)?;
        let paths: Vec<&Path> = entries.iter().map(|e| e.rel.as_path()).collect();
        let roots = game_roots(&paths);
        let [game] = roots.as_slice() else {
            return Err(invalid("What came out of the package is not one game."));
        };
        let source = Source::Disk(game_dir.clone());
        let info = identify_game(&game_dir, &source, &entries, game)?;
        if info.system != system || info.title_id != identity.title_id {
            return Err(invalid(format!(
                "The package says it is {}, but {} came out of it.",
                identity.title_id, info.title_id
            )));
        }
        check_program_in_place(&game_dir, &source, &entries, game)?;
        let label = format!("{} [{}]", info.title, info.title_id);
        let dest = root.join(folder_name(&label));
        if dest.exists() {
            return Err(invalid(format!(
                "{} exists already. Nothing was changed.",
                dest.display()
            )));
        }
        fs::rename(&game_dir, &dest)?;
        Ok(format!("Added {label}: {} files.", entries.len()))
    }

    /// The tool's folder, downloading it first if this computer lacks it.
    fn unpacker(&self, tool: &Tool) -> Result<PathBuf> {
        let tools = self.paths.data_dir.join("tools");
        let folder = tools.join(tool.folder);
        if folder.join(tool.program).is_file() {
            return Ok(folder);
        }
        fs::create_dir_all(&tools)?;
        let staging = Staging::new(&tools)?;
        let download = staging.0.join("download");
        crate::http::download_verified(
            tool.url,
            tool.sha256,
            &crate::http::UrlRule::Exact(tool.url),
            &download,
            512 * 1024 * 1024,
            Duration::from_secs(1800),
            |_| Ok(()),
        )?;
        let ready = staging.0.join("tool");
        fs::create_dir_all(&ready)?;
        match tool.keep {
            Some(keep) => unpack_tar_gz(&download, &ready, keep)?,
            None => {
                fs::rename(&download, ready.join(tool.program))?;
            }
        }
        make_executable(&ready.join(tool.program))?;
        let _ = fs::remove_dir_all(&folder);
        fs::rename(&ready, &folder)?;
        Ok(folder)
    }

    fn run_unpacker(&self, console: Console, package: &Path, out: &Path) -> Result<()> {
        let tool = console.tool();
        let folder = self.unpacker(tool)?;
        let program = format!("/tool/{}", tool.program);
        let passcode = "0".repeat(32);
        let arguments: Vec<&str> = match console {
            Console::Ps4 => vec!["extract", "/in.pkg", "/out"],
            Console::Ps5 => vec![
                "pkg-extract",
                "/in.pkg",
                "--output",
                "/out/game",
                "--temp",
                "/out",
                "--passcode",
                &passcode,
            ],
        };
        let log = out.join("unpack.log");
        let file = fs::File::create(&log)?;
        let status = Command::new("bwrap")
            .args(["--ro-bind", "/usr", "/usr"])
            .args(["--symlink", "usr/lib64", "/lib64"])
            .args(["--symlink", "usr/lib", "/lib"])
            .args(["--symlink", "usr/bin", "/bin"])
            .arg("--ro-bind")
            .arg(&folder)
            .arg("/tool")
            .arg("--ro-bind")
            .arg(package)
            .arg("/in.pkg")
            .arg("--bind")
            .arg(out)
            .arg("/out")
            .args(["--tmpfs", "/tmp", "--proc", "/proc", "--dev", "/dev"])
            .args(["--unshare-all", "--die-with-parent", "--clearenv"])
            .args(["--setenv", "HOME", "/tmp", "--setenv", "LANG", "C.UTF-8"])
            .args(["--chdir", "/out"])
            .arg(&program)
            .args(&arguments)
            .stdin(Stdio::null())
            .stdout(file.try_clone()?)
            .stderr(file)
            .status()
            .map_err(|e| invalid(format!("Unpacking needs bubblewrap (`bwrap`): {e}")))?;
        if !status.success() {
            let text = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).into_owned();
            let last: Vec<&str> = text
                .split(['\n', '\r'])
                .filter(|l| !l.trim().is_empty())
                .collect();
            let tail = last[last.len().saturating_sub(3)..].join(" / ");
            return Err(invalid(format!("The unpacker failed ({status}): {tail}")));
        }
        Ok(())
    }
}

/// A new folder that is removed, with whatever is left in it, when dropped.
struct Staging(PathBuf);

impl Staging {
    fn new(parent: &Path) -> Result<Self> {
        let path = parent.join(format!(".marquee-intake-{}", Uuid::new_v4()));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The folder holding the unpacked game's program, at most two levels down.
fn find_game(base: &Path) -> Option<PathBuf> {
    let mut level = vec![base.to_path_buf()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for dir in level {
            if dir.join("eboot.bin").is_file() && dir.join("sce_sys").is_dir() {
                return Some(dir);
            }
            for child in fs::read_dir(&dir).into_iter().flatten().flatten() {
                if child.file_type().is_ok_and(|t| t.is_dir()) {
                    next.push(child.path());
                }
            }
        }
        level = next;
    }
    None
}

fn folder_name(label: &str) -> String {
    let name: String = label
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Unpack only the files under `keep/` of a `.tar.gz`.
fn unpack_tar_gz(archive: &Path, to: &Path, keep: &str) -> Result<()> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(archive)?));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path: PathBuf = entry
            .path()?
            .components()
            .filter(|c| !matches!(c, Component::CurDir))
            .collect();
        if path.starts_with(keep) {
            // Refuses paths that would leave `to`.
            entry.unpack_in(to)?;
        }
    }
    Ok(())
}

fn make_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARAM: &[u8] = br#"{"titleId":"PPSA00002","localizedParameters":{"defaultLanguage":"en-US","en-US":{"titleName":"Packed: Game"}}}"#;

    fn core(dir: &Path) -> Core {
        Core::open(Some(dir.join("data")), true).unwrap()
    }

    /// The parts of a debug package Marquee reads: where the CNT block is, and
    /// the content ID inside it.
    fn ps5_package(path: &Path, content_id: &str) {
        let mut bytes = vec![0u8; 0x200];
        bytes[..4].copy_from_slice(b"\x7fFIH");
        bytes[0x10..0x18].copy_from_slice(&0x80u64.to_le_bytes());
        bytes[0x18..0x20].copy_from_slice(&0x80u64.to_le_bytes());
        bytes[0x100..0x104].copy_from_slice(b"\x7fCNT");
        bytes[0x140..0x140 + content_id.len()].copy_from_slice(content_id.as_bytes());
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_ps5_package_is_unpacked_into_the_library_and_leaves_no_staging() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let package = tmp.path().join("game.pkg");
        ps5_package(&package, "UP0000-PPSA00002_00-0000000000000000");

        let plan = &c.identify_add(&package).unwrap()[0];
        assert_eq!(plan.route, Route::UnpackPkg, "{}", plan.note);
        assert_eq!(plan.id.as_deref(), Some("PPSA00002"));

        let message = c
            .unpack_package(&package, Console::Ps5, |_, _, out| {
                fs::create_dir_all(out.join("game/sce_sys"))?;
                fs::write(out.join("game/eboot.bin"), b"\x4f\x15\x3d\x1dprogram")?;
                fs::write(out.join("game/sce_sys/param.json"), PARAM)?;
                Ok(())
            })
            .unwrap();
        assert!(message.contains("PPSA00002"), "{message}");
        let root = c.intake_root("ps5").unwrap();
        assert!(root.join("Packed Game [PPSA00002]/eboot.bin").is_file());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert!(package.exists());
    }

    #[test]
    fn a_package_that_unpacks_to_another_game_adds_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let package = tmp.path().join("game.pkg");
        ps5_package(&package, "UP0000-PPSA00009_00-0000000000000000");
        let error = c
            .unpack_package(&package, Console::Ps5, |_, _, out| {
                fs::create_dir_all(out.join("game/sce_sys"))?;
                fs::write(out.join("game/eboot.bin"), b"\x4f\x15\x3d\x1dprogram")?;
                fs::write(out.join("game/sce_sys/param.json"), PARAM)?;
                Ok(())
            })
            .unwrap_err();
        assert_eq!(error.code, "PACKAGE");
        let root = c.intake_root("ps5").unwrap();
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    fn a_cut_off_ps5_package_is_refused_with_a_reason() {
        let tmp = tempfile::tempdir().unwrap();
        let c = core(tmp.path());
        let package = tmp.path().join("game.pkg");
        fs::write(&package, b"\x7fFIH\x01\0\x03\0").unwrap();
        let plan = &c.identify_add(&package).unwrap()[0];
        assert_eq!(plan.route, Route::Refused);
        assert!(plan.note.contains("incomplete"), "{}", plan.note);
    }
}
