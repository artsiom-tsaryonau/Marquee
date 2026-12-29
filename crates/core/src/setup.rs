//! What a game needs before it plays: its emulator, a build of Marquee's own
//! where the downloaded one is not enough, and firmware. `catalog/setup.json`
//! names the builds. A package or an import names needs by ID only: nothing in
//! a game file is ever run.
use crate::error::{AppError, Result};
use crate::sessions::EventSink;
use crate::Core;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

/// The reviewed recipes, as built into this Marquee, by their place under
/// `catalog/source-builds/`.
const RECIPE_FILES: &[(&str, &str)] = &[
    (
        "kytyps5-fixed/00-upstream-prs.patch",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/00-upstream-prs.patch"),
    ),
    (
        "kytyps5-fixed/avplayer-close-race.patch",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/avplayer-close-race.patch"),
    ),
    (
        "kytyps5-fixed/build.sh",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/build.sh"),
    ),
    (
        "kytyps5-fixed/depth-dcc-bits.patch",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/depth-dcc-bits.patch"),
    ),
    (
        "kytyps5-fixed/game-patches/PPSA21564-01.007.000.json",
        include_str!(
            "../../../catalog/source-builds/kytyps5-fixed/game-patches/PPSA21564-01.007.000.json"
        ),
    ),
    (
        "kytyps5-fixed/meta-clear-runs.patch",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/meta-clear-runs.patch"),
    ),
    (
        "kytyps5-fixed/shake-key.patch",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/shake-key.patch"),
    ),
    (
        "kytyps5-fixed/thread-dispatch-on-gpu.patch",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/thread-dispatch-on-gpu.patch"),
    ),
    (
        "kytyps5-fixed/user-service-init.patch",
        include_str!("../../../catalog/source-builds/kytyps5-fixed/user-service-init.patch"),
    ),
    (
        "kyty-demons-souls/Containerfile",
        include_str!("../../../catalog/source-builds/kyty-demons-souls/Containerfile"),
    ),
    (
        "kyty-demons-souls/build.sh",
        include_str!("../../../catalog/source-builds/kyty-demons-souls/build.sh"),
    ),
    (
        "kyty-demons-souls/marquee-layout.patch",
        include_str!("../../../catalog/source-builds/kyty-demons-souls/marquee-layout.patch"),
    ),
    (
        "kyty-demons-souls/precompile.sh",
        include_str!("../../../catalog/source-builds/kyty-demons-souls/precompile.sh"),
    ),
    (
        "rpcs3/Containerfile",
        include_str!("../../../catalog/source-builds/rpcs3/Containerfile"),
    ),
    (
        "rpcs3/build.sh",
        include_str!("../../../catalog/source-builds/rpcs3/build.sh"),
    ),
    (
        "rpcs3/vk-empty-framebuffer.patch",
        include_str!("../../../catalog/source-builds/rpcs3/vk-empty-framebuffer.patch"),
    ),
    (
        "shadps4/Containerfile",
        include_str!("../../../catalog/source-builds/shadps4/Containerfile"),
    ),
    (
        "shadps4/build.sh",
        include_str!("../../../catalog/source-builds/shadps4/build.sh"),
    ),
    (
        "shadps4/marquee-avplayer-eof.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-avplayer-eof.patch"),
    ),
    (
        "shadps4/marquee-barrier-runs.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-barrier-runs.patch"),
    ),
    (
        "shadps4/marquee-exec-write.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-exec-write.patch"),
    ),
    (
        "shadps4/marquee-glare.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-glare.patch"),
    ),
    (
        "shadps4/marquee-gt-cores.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-gt-cores.patch"),
    ),
    (
        "shadps4/marquee-gt.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-gt.patch"),
    ),
    (
        "shadps4/marquee-gt169.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-gt169.patch"),
    ),
    (
        "shadps4/marquee-host-sync.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-host-sync.patch"),
    ),
    (
        "shadps4/marquee-memory-safety.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-memory-safety.patch"),
    ),
    (
        "shadps4/marquee-motion.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-motion.patch"),
    ),
    (
        "shadps4/marquee-ngs2.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-ngs2.patch"),
    ),
    (
        "shadps4/marquee-sdl-default-device.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-sdl-default-device.patch"),
    ),
    (
        "shadps4/marquee-sxlock.patch",
        include_str!("../../../catalog/source-builds/shadps4/marquee-sxlock.patch"),
    ),
];
const CATALOGUE: &str = include_str!("../../../catalog/setup.json");

#[derive(Debug, Clone, Deserialize)]
pub struct BuildNeed {
    pub id: String,
    pub name: String,
    pub system: String,
    pub titles: Vec<String>,
    /// The emulator whose game this build serves.
    pub emulator: String,
    /// Present, relative to Marquee's data folder, once built.
    pub program: String,
    /// The recipe's version, which its script writes to `revision` beside the
    /// program. An older build then counts as missing.
    #[serde(default)]
    pub revision: Option<String>,
    pub script: String,
    pub required: bool,
    pub why: String,
}

impl BuildNeed {
    /// Built, from the recipe this Marquee has.
    pub fn built(&self, data: &Path) -> bool {
        let program = data.join(&self.program);
        program.is_file()
            && self.revision.as_ref().is_none_or(|wanted| {
                std::fs::read_to_string(program.with_file_name("revision"))
                    .is_ok_and(|found| found.trim() == wanted)
            })
    }
}

pub fn builds() -> Result<Vec<BuildNeed>> {
    #[derive(Deserialize)]
    struct File {
        builds: Vec<BuildNeed>,
    }
    Ok(serde_json::from_str::<File>(CATALOGUE)?.builds)
}

/// The builds a title has, required ones and others.
pub fn builds_for(system: &str, title_id: &str) -> Result<Vec<BuildNeed>> {
    Ok(builds()?
        .into_iter()
        .filter(|b| b.system == system && b.titles.iter().any(|t| t == title_id))
        .collect())
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NeedKind {
    Emulator,
    Build,
    Firmware,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Need {
    pub id: String,
    pub kind: NeedKind,
    pub name: String,
    pub why: String,
    pub ready: bool,
    /// The game does not work properly without it.
    pub required: bool,
    /// Marquee can set it up itself. Firmware and keys stay the owner's job.
    pub automatic: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Setup {
    pub system: String,
    pub title_id: String,
    pub needs: Vec<Need>,
}

impl Setup {
    /// Something Marquee can set up is still missing.
    pub fn pending(&self) -> bool {
        self.needs.iter().any(|n| !n.ready && n.automatic)
    }

    /// Missing needs, one line each.
    pub fn missing(&self) -> Vec<String> {
        self.needs
            .iter()
            .filter(|n| !n.ready)
            .map(|n| {
                let how = if n.automatic {
                    "Marquee can set this up"
                } else {
                    "add it yourself"
                };
                let optional = if n.required { "" } else { ", optional" };
                format!("{} ({how}{optional})", n.name)
            })
            .collect()
    }
}

#[derive(Default)]
pub struct SetupJob {
    running: bool,
    subject: Option<String>,
    step: Option<String>,
    error: Option<AppError>,
    finished: Vec<String>,
}

/// The emulator that starts this title: its own one, else the system's.
fn emulator_for(system: &str, title_id: &str) -> Result<Option<crate::emulators::EmulatorDef>> {
    let own = crate::emulators::catalogue()?
        .into_iter()
        .find(|d| d.systems.iter().any(|s| s == system) && d.titles.iter().any(|t| t == title_id));
    Ok(match own {
        Some(own) => Some(own),
        None => match crate::catalog::by_id(system)?.emulator {
            Some(id) => Some(crate::emulators::find(&id)?),
            None => None,
        },
    })
}

/// Write the built-in recipes under `<data>/recipes/` and return one script.
fn write_recipes(data: &Path, script: &str) -> Result<PathBuf> {
    let base = data.join("recipes");
    // Only these files: a patch left from an older Marquee would be applied too.
    // Build logs beside the folders stay.
    for (name, _) in RECIPE_FILES {
        let folder = base.join(name.split('/').next().unwrap_or(name));
        if folder.is_dir() {
            fs::remove_dir_all(folder)?;
        }
    }
    for (name, content) in RECIPE_FILES {
        let path = base.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
    }
    if !RECIPE_FILES.iter().any(|(name, _)| *name == script) {
        return Err(AppError::new("SETUP", "This build has no built-in recipe"));
    }
    Ok(base.join(script))
}

impl Core {
    /// What this title needs and what is already there. Changes nothing.
    pub fn title_setup(&self, system: &str, title_id: &str) -> Result<Setup> {
        let mut needs = Vec::new();
        let builds = builds_for(system, title_id)?;
        if let Some(def) = emulator_for(system, title_id)? {
            // An emulator Marquee only builds is covered by its build.
            if def.download.is_some() || !def.github.is_empty() {
                let ready = self
                    .with_db(|db| crate::emulators::installed(db, &def.id))?
                    .is_some();
                needs.push(Need {
                    id: def.id.clone(),
                    kind: NeedKind::Emulator,
                    name: def.name.clone(),
                    why: "Starts the game.".into(),
                    ready,
                    required: true,
                    automatic: true,
                });
            }
            for file in crate::emulators::firmware_status(&self.paths, &def) {
                if file.required {
                    needs.push(Need {
                        id: format!("firmware:{}", file.name),
                        kind: NeedKind::Firmware,
                        name: file.name,
                        why: file.note,
                        ready: file.present,
                        required: true,
                        automatic: false,
                    });
                }
            }
        }
        if matches!(system, "ps1" | "ps2") {
            let ready = crate::bios::list(&self.paths)?
                .iter()
                .any(|b| b.system == system);
            needs.push(Need {
                id: format!("bios:{system}"),
                kind: NeedKind::Firmware,
                name: format!("A {} BIOS", system.to_uppercase()),
                why: "Dumped from your own console. Import it in Tools.".into(),
                ready,
                required: true,
                automatic: false,
            });
        }
        for build in builds {
            needs.push(Need {
                ready: build.built(&self.paths.data_dir) && !self.unregistered(&build)?,
                id: build.id,
                kind: NeedKind::Build,
                name: build.name,
                why: build.why,
                required: build.required,
                automatic: true,
            });
        }
        Ok(Setup {
            system: system.into(),
            title_id: title_id.into(),
            needs,
        })
    }

    /// The setup of a game already in the library.
    pub fn edition_setup(&self, edition_id: &str) -> Result<Setup> {
        let snapshot = self.snapshot()?;
        let edition = snapshot
            .editions
            .iter()
            .find(|e| e.id == edition_id)
            .ok_or_else(|| AppError::new("NOT_FOUND", "title is not in the library"))?;
        let media = snapshot.media.iter().find(|m| m.edition_id == edition.id);
        let title_id = media
            .and_then(|m| {
                match edition.system.as_str() {
                    "ps5" => crate::library::ps5_param(&m.path),
                    "ps4" => crate::library::ps4_param(&m.path),
                    "ps3" => crate::library::ps3_folder_param(&m.path),
                    _ => None,
                }
                .map(|meta| meta.title_id)
                .or_else(|| m.serial.clone())
            })
            .unwrap_or_default();
        self.title_setup(&edition.system, &title_id)
    }

    /// Set up everything missing that Marquee can: install the emulator, then
    /// run the title's build recipes. Blocks; builds take minutes. `step` hears
    /// what is happening.
    pub fn run_setup(
        &self,
        system: &str,
        title_id: &str,
        sink: Arc<dyn EventSink>,
        step: &dyn Fn(&str),
    ) -> Result<Vec<String>> {
        let setup = self.title_setup(system, title_id)?;
        let builds = builds_for(system, title_id)?;
        let mut done = Vec::new();
        for need in setup.needs.iter().filter(|n| !n.ready && n.automatic) {
            match need.kind {
                NeedKind::Emulator => {
                    step(&format!("Installing {}", need.name));
                    self.install_emulator(&need.id, Arc::clone(&sink))?;
                }
                NeedKind::Build => {
                    let build = builds
                        .iter()
                        .find(|b| b.id == need.id)
                        .ok_or_else(|| AppError::new("SETUP", "Unknown build"))?;
                    step(&format!(
                        "Building {} (this can take 10 minutes or more)",
                        need.name
                    ));
                    if !build.built(&self.paths.data_dir) {
                        self.run_build(build)?;
                    }
                    if self.unregistered(build)? {
                        self.install_emulator(&build.emulator, Arc::clone(&sink))?;
                    }
                }
                NeedKind::Firmware => continue,
            }
            done.push(need.name.clone());
        }
        Ok(done)
    }

    /// A runner that is only a launcher for the build has nothing to download,
    /// so building has to add it to the library too.
    fn unregistered(&self, build: &BuildNeed) -> Result<bool> {
        let def = crate::emulators::find(&build.emulator)?;
        Ok(crate::emulators::is_local(&def)
            && self
                .with_db(|db| crate::emulators::installed(db, &def.id))?
                .is_none())
    }

    fn run_build(&self, build: &BuildNeed) -> Result<()> {
        crate::needs_linux(&build.name)?;
        for tool in ["podman", "git"] {
            if Command::new(tool)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_or(true, |s| !s.success())
            {
                return Err(AppError::new(
                    "SETUP",
                    format!("Building needs {tool}, which is not available"),
                ));
            }
        }
        let script = write_recipes(&self.paths.data_dir, &build.script)?;
        let log = self
            .paths
            .data_dir
            .join("recipes")
            .join(format!("{}.log", build.id));
        let out = fs::File::create(&log)?;
        // Low priority and half the cores: a game may be running.
        let jobs = (std::thread::available_parallelism().map_or(4, |n| n.get()) / 2).max(2);
        let status = Command::new("nice")
            .args(["-n", "15", "sh"])
            .arg(&script)
            .arg(&self.paths.data_dir)
            .env("BUILD_JOBS", jobs.to_string())
            .env_remove("BUILD_ONLY")
            .stdin(Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(out)
            .status()?;
        if !status.success() || !build.built(&self.paths.data_dir) {
            return Err(AppError::new(
                "SETUP",
                format!("Building {} failed. See {}", build.name, log.display()),
            ));
        }
        Ok(())
    }

    pub fn setup_status(&self) -> Value {
        let job = self.setup_job.lock().unwrap_or_else(|e| e.into_inner());
        json!({"running":job.running,"subject":job.subject,"step":job.step,"error":job.error,"finished":job.finished})
    }

    /// Run `run_setup` on its own thread, one at a time; poll `setup_status`.
    pub fn start_setup(self: &Arc<Self>, system: &str, title_id: &str) -> Result<()> {
        let subject = format!("{system}:{title_id}");
        {
            let mut job = self.setup_job.lock().unwrap_or_else(|e| e.into_inner());
            if job.running {
                return Err(AppError::new(
                    "SETUP_BUSY",
                    "Another setup is still running",
                ));
            }
            *job = SetupJob {
                running: true,
                subject: Some(subject),
                ..SetupJob::default()
            };
        }
        let core = Arc::clone(self);
        let (system, title_id) = (system.to_string(), title_id.to_string());
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let sink: Arc<dyn EventSink> = core.hub();
                core.run_setup(&system, &title_id, sink, &|step| {
                    core.setup_job
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .step = Some(step.to_string());
                })
            }))
            .unwrap_or_else(|_| Err(AppError::new("SETUP", "The setup stopped unexpectedly")));
            let mut job = core.setup_job.lock().unwrap_or_else(|e| e.into_inner());
            job.running = false;
            job.step = None;
            match result {
                Ok(done) => job.finished = done,
                Err(error) => job.error = Some(error),
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walkdir(folder: &Path) -> Vec<PathBuf> {
        let entries = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
        entries
            .flat_map(|p| if p.is_dir() { walkdir(&p) } else { vec![p] })
            .collect()
    }

    #[test]
    fn every_build_names_a_built_in_recipe_and_a_known_emulator() {
        let builds = builds().unwrap();
        assert!(!builds.is_empty());
        for build in &builds {
            assert!(
                RECIPE_FILES.iter().any(|(n, _)| *n == build.script),
                "{}",
                build.id
            );
            let emulator = crate::emulators::find(&build.emulator).unwrap();
            assert!(emulator.systems.contains(&build.system), "{}", build.id);
            assert!(build.program.starts_with("builds/") && !build.program.contains(".."));
            assert!(!build.titles.is_empty());
        }
        let tmp = tempfile::tempdir().unwrap();
        for build in &builds {
            let stale = tmp.path().join("recipes/kytyps5-fixed/old.patch");
            fs::create_dir_all(stale.parent().unwrap()).unwrap();
            fs::write(&stale, b"x").unwrap();
            let script = write_recipes(tmp.path(), &build.script).unwrap();
            assert!(script.is_file() && !stale.exists());
        }
        // A script applies every patch it finds, so a patch missing from the list
        // would silently build something else than the repository does.
        let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/source-builds");
        for script in builds.iter().map(|b| &b.script) {
            let folder = Path::new(script).parent().unwrap();
            for file in walkdir(&catalog.join(folder)) {
                let name = file.strip_prefix(&catalog).unwrap().to_str().unwrap();
                assert!(
                    name.ends_with(".md") || RECIPE_FILES.iter().any(|(n, _)| *n == name),
                    "{name} is not built into Marquee"
                );
            }
        }
        // The KytyPS5 recipe reads the image recipe beside it.
        assert!(tmp
            .path()
            .join("recipes/kyty-demons-souls/Containerfile")
            .is_file());
        assert!(write_recipes(tmp.path(), "../outside.sh").is_err());
    }

    #[test]
    fn a_package_carries_its_build_by_name_and_the_importer_hears_what_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let source = Core::open_isolated(Some(tmp.path().join("source")), false).unwrap();
        let games = tmp.path().join("games");
        let game = games.join("Fake Game");
        fs::create_dir_all(game.join("sce_sys")).unwrap();
        fs::write(game.join("eboot.bin"), b"program").unwrap();
        fs::write(
            game.join("sce_sys/param.json"),
            br#"{"titleId":"PPSA02530","localizedParameters":{"defaultLanguage":"en-US","en-US":{"titleName":"Fake"}}}"#,
        )
        .unwrap();
        source.add_root("ps5", games, None).unwrap();
        source.scan(None, None).unwrap();
        let edition = source.snapshot().unwrap().editions[0].id.clone();
        let setup = source.edition_setup(&edition).unwrap();
        assert_eq!(setup.title_id, "PPSA02530");
        let exported = source
            .export_package(&edition, &tmp.path().join("out"))
            .unwrap();

        let other = Core::open_isolated(Some(tmp.path().join("other")), false).unwrap();
        let library = tmp.path().join("library");
        fs::create_dir_all(&library).unwrap();
        other.add_root("ps5", library, None).unwrap();
        let preview = other.import_package(&exported.package, None, true).unwrap();
        assert_eq!(preview.title_id, "PPSA02530");
        assert!(
            preview.warnings.iter().any(
                |w| w.contains("KytyPS5 with Marquee's fixes") && w.contains("can set this up")
            ),
            "{:?}",
            preview.warnings
        );
        let plan = &other.identify_add(&exported.package).unwrap()[0];
        assert!(
            plan.setup.iter().any(|n| n.id == "kytyps5-fixed"),
            "{plan:?}"
        );
        let file = fs::File::open(&exported.package).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        let mut manifest = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("marquee.json").unwrap(), &mut manifest)
            .unwrap();
        assert!(manifest.contains("kytyps5-fixed"));
        // Names only: no recipe, script or program travels in a package.
        assert!(!zip
            .file_names()
            .any(|n| n.ends_with(".sh") || n.contains("kyty_emulator")));
    }

    #[test]
    fn a_title_needs_its_emulator_and_its_build_until_they_are_there() {
        let tmp = tempfile::tempdir().unwrap();
        let core = Core::open_isolated(Some(tmp.path().to_path_buf()), false).unwrap();
        let need = |setup: &Setup, id: &str| setup.needs.iter().find(|n| n.id == id).cloned();
        let pragmata = core.title_setup("ps5", "PPSA02530").unwrap();
        assert!(!need(&pragmata, "kytyps5").unwrap().ready);
        let build = need(&pragmata, "kytyps5-fixed").unwrap();
        assert!(!build.ready && build.required && build.automatic);
        assert!(pragmata.pending());
        // Another PS5 game needs no build of Marquee's own.
        let other = core.title_setup("ps5", "PPSA02257").unwrap();
        assert!(need(&other, "kytyps5-fixed").is_none());
        // Its own runner replaces the system's.
        let souls = core.title_setup("ps5", "PPSA01342").unwrap();
        assert!(need(&souls, "kyty-demons-souls").is_some() && need(&souls, "kytyps5").is_none());
        assert!(!need(&souls, "kyty-demons-souls-keyboard").unwrap().required);
        // A runner that is only built is not offered as a download.
        let guardian = core.title_setup("ps4", "CUSA03745").unwrap();
        assert!(guardian.needs.iter().all(|n| n.kind != NeedKind::Emulator));
        let program = core
            .paths
            .data_dir
            .join("builds/kytyps5-fixed/kyty_emulator");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(&program, b"x").unwrap();
        fs::write(program.with_file_name("revision"), "8\n").unwrap();
        let ready = core.title_setup("ps5", "PPSA02530").unwrap();
        assert!(need(&ready, "kytyps5-fixed").unwrap().ready);
        // A build from an older recipe counts as missing until it is rebuilt.
        let shad = builds_for("ps4", "CUSA02168").unwrap().remove(0);
        let folder = core.paths.data_dir.join("builds/shadps4-ngs2");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("shadps4"), b"x").unwrap();
        assert!(!shad.built(&core.paths.data_dir));
        fs::write(folder.join("revision"), "1\n").unwrap();
        assert!(!shad.built(&core.paths.data_dir));
        fs::write(
            folder.join("revision"),
            format!("{}\n", shad.revision.clone().unwrap()),
        )
        .unwrap();
        assert!(shad.built(&core.paths.data_dir));
        // Its runner is only a launcher, so setup still has to register it.
        let waiting = core.title_setup("ps4", "CUSA02168").unwrap();
        assert!(!need(&waiting, "shadps4-ngs2").unwrap().ready);
        if cfg!(windows) {
            let refused = core.run_setup("ps4", "CUSA02168", Arc::new(crate::NoopSink), &|_| {});
            assert_eq!(refused.unwrap_err().code, "UNSUPPORTED");
            return;
        }
        core.run_setup("ps4", "CUSA02168", Arc::new(crate::NoopSink), &|_| {})
            .unwrap();
        let registered = core.title_setup("ps4", "CUSA02168").unwrap();
        assert!(need(&registered, "shadps4-ngs2").unwrap().ready);
        // Its script writes the same revision the catalogue asks for.
        assert!(
            include_str!("../../../catalog/source-builds/shadps4/build.sh")
                .contains(&format!("\nrevision={}\n", shad.revision.unwrap()))
        );
        // PlayStation needs the owner's BIOS, which Marquee cannot set up.
        let ps2 = core.title_setup("ps2", "SCES_517.19").unwrap();
        let bios = need(&ps2, "bios:ps2").unwrap();
        assert!(!bios.ready && !bios.automatic);
    }
}
