use clap::{Parser, Subcommand};
use marquee_core::error::AppError;
use marquee_core::model::CoreEvent;
use marquee_core::model::SessionState;
use marquee_core::{Core, FnSink, NoopSink};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "marquee", about = "Marquee library diagnostics")]
struct Args {
    /// Isolated data directory (never the real user DB in tests)
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Install the in-process test runner (not for real play)
    #[arg(long)]
    allow_fake: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Native local streaming controls; does not open the library or start Wolf
    Streaming {
        /// Absolute path to Wolf's Unix API socket (WOLF_SOCKET_PATH)
        #[arg(long)]
        socket: Option<PathBuf>,
        #[command(subcommand)]
        command: StreamingCmd,
    },
    /// Paired browser worker bridge; never opens library.db
    #[command(subcommand)]
    Browser(BrowserCmd),
    /// Manage the hidden worker without opening or locking the library database
    #[command(subcommand)]
    Manager(ManagerCmd),
    /// Durable reviewed local-archive preparation jobs (manager M1)
    #[command(subcommand)]
    Prepare(PrepareCmd),
    #[command(subcommand)]
    AppList(AppListCmd),
    #[command(subcommand)]
    Catalogue(CatalogueCmd),
    #[command(subcommand)]
    Library(LibraryCmd),
    Scan {
        #[arg(long)]
        root: Option<String>,
    },
    /// Unpack downloaded .zip/.7z/.rar game archives into the library, then rescan.
    /// Pass archive files or folders that contain them.
    Intake {
        paths: Vec<PathBuf>,
        /// Delete each archive after it unpacked and verified
        #[arg(long)]
        delete: bool,
        /// Do not rescan the library afterwards
        #[arg(long)]
        no_scan: bool,
    },
    /// Add games: any archive, game folder, disc image or package, or a folder
    /// of them. Says what each one is, then adds it and rescans.
    Add {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Only say what each one is; change nothing
        #[arg(long)]
        dry_run: bool,
        /// Delete each archive after it unpacked and verified
        #[arg(long)]
        delete: bool,
        /// Allow packages that run an installer (PS3)
        #[arg(long)]
        install: bool,
        /// Do not set up what an added game still needs (emulator, build)
        #[arg(long)]
        no_setup: bool,
    },
    /// What a library game or a title needs, and set it up
    Setup {
        /// A library edition ID, or `<system> <title ID>`
        #[arg(required = true, num_args = 1..=2)]
        game: Vec<String>,
        /// Only say what is needed; change nothing
        #[arg(long)]
        check: bool,
    },
    /// Remove entries whose files are gone (never played, not favourites).
    Prune,
    List {
        #[arg(long)]
        system: Option<String>,
        #[arg(long)]
        json: bool,
    },
    #[command(subcommand)]
    Runners(RunnersCmd),
    #[command(subcommand)]
    Artwork(ArtworkCmd),
    #[command(subcommand)]
    Ports(PortsCmd),
    #[command(subcommand)]
    Bios(BiosCmd),
    #[command(subcommand)]
    Emulators(EmulatorsCmd),
    /// Optional private transfer of your library between your own devices
    #[command(subcommand)]
    Torrent(TorrentCmd),
    Launch {
        edition_id: String,
    },
    /// Run Marquee: `run web` serves the UI and API on 127.0.0.1 without a window
    #[command(subcommand)]
    Run(RunCmd),
    /// Read-only native/Flatpak Steam clients, library folders and installed manifests
    SteamInspect,
    /// Manager-owned reviewed PS3 firmware setup
    #[command(subcommand)]
    Ps3Firmware(Ps3FirmwareCmd),
    /// Read-only PS3 archive/folder discovery; never installs or registers games
    Ps3Inspect {
        path: PathBuf,
    },
    /// What has been seen to run, for every library game (catalog/compat.json)
    Compat {
        #[arg(long)]
        json: bool,
    },
    /// Windows games run by Marquee itself (umu-launcher and Proton)
    #[command(subcommand)]
    Windows(WindowsCmd),
    /// Install PS3 packages (game, update, add-ons) into Marquee's RPCS3, then rescan
    Ps3Install {
        /// Packages in install order: a game before its update
        #[arg(required = true)]
        packages: Vec<PathBuf>,
        /// Your licence file(s), each named <content id>.rap
        #[arg(long)]
        rap: Vec<PathBuf>,
    },
    /// `.marquee` game packages: one file holding a prepared game
    #[command(subcommand)]
    Package(PackageCmd),
    /// Add Xbox 360 Arcade games from a package, or from a disc image carrying them
    Xbox360Arcade {
        source: PathBuf,
        /// Library folder to put the games in
        #[arg(long)]
        out: PathBuf,
    },
    /// Read-only PS4 package / PS5 and Xbox-family archive inventory; never extracts or launches
    ConsoleInspect {
        #[arg(long)]
        system: String,
        path: PathBuf,
    },
    Health,
}

#[derive(Subcommand)]
enum WindowsCmd {
    /// Download Marquee's umu-launcher and create the games folder
    Setup,
    /// Find games in this download folder from now on
    Watch {
        folder: PathBuf,
        /// Stop watching it
        #[arg(long)]
        off: bool,
    },
    /// Look through the watched download folders now
    Discover {
        #[arg(long)]
        dry_run: bool,
    },
    /// Take over the Windows games configured in Lutris (its files are only read)
    ImportLutris {
        #[arg(long)]
        dry_run: bool,
    },
    /// Add a Windows program to the library
    Add {
        exe: PathBuf,
        #[arg(long)]
        name: String,
        /// Use an existing Wine prefix; otherwise the game gets its own
        #[arg(long)]
        prefix: Option<PathBuf>,
        #[arg(long, default_value = "GE-Proton11-7-x86_64")]
        proton: String,
    },
    /// Run something in a game's prefix: an installer, winecfg, winetricks
    Run {
        game_file: PathBuf,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        program: Vec<String>,
    },
}

#[derive(Subcommand)]
enum PackageCmd {
    /// Write a library game (PS4 with its update and add-ons, or a single-file game)
    Export {
        edition_id: String,
        /// Folder to write the package into
        #[arg(long)]
        out: PathBuf,
    },
    /// Package every library game into <out>/<system>/; existing packages stay
    ExportAll {
        #[arg(long)]
        out: PathBuf,
        /// Only these systems (repeatable)
        #[arg(long)]
        system: Vec<String>,
    },
    /// Write marquee.json and config/ into every game folder again
    Describe,
    /// Read every file in each package back and check its SHA-256
    Verify {
        #[arg(required = true)]
        packages: Vec<PathBuf>,
    },
    /// Say whether every file in old .zip/.7z/.rar archives is inside a package
    Covers {
        #[arg(required = true)]
        archives: Vec<PathBuf>,
        /// Folder holding the packages
        #[arg(long = "in")]
        packages: PathBuf,
    },
    /// Check a package and show what importing it would create; changes nothing
    Inspect {
        package: PathBuf,
        #[arg(long)]
        into: Option<PathBuf>,
    },
    /// Add a package's game to this library without replacing anything
    Import {
        package: PathBuf,
        /// Which of the system's library folders, when it has several
        #[arg(long)]
        into: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ManagerCmd {
    Status,
    Start,
    Stop,
}

#[derive(Subcommand)]
enum StreamingCmd {
    /// Open an owned loopback reference viewer; requires the host and receiver already set up
    View {
        #[arg(long)]
        app_id: String,
    },
    /// Report receiver-process ownership; does not claim stream readiness
    ViewerStatus,
    /// Disconnect only Marquee's owned reference viewer; leave the game running
    DisconnectViewer,
    /// Compose the explicit Sonic acceptance image from reviewed local Wolf/BlastEm builds
    GamePilotBuild {
        #[arg(long)]
        blastem_dir: PathBuf,
    },
    /// Install the checksum-pinned optional Moonlight reference receiver; no window is opened
    ReceiverInstall,
    /// Read the managed reference receiver receipt without opening the library
    ReceiverStatus,
    /// Build the reviewed Wolf backend in rootless Podman; does not start streaming
    Build,
    /// Read the immutable managed backend receipt
    RuntimeStatus,
    /// Recheck and select the previous image; does not interrupt running games
    Rollback,
    /// Probe the managed image without network access or starting a game
    Probe {
        /// Use the host's configured NVIDIA CDI device mapping
        #[arg(long)]
        nvidia: bool,
        #[arg(long)]
        render_node: Option<PathBuf>,
    },
    /// Inspect advertised apps, paired clients and active sessions (keys omitted)
    Inspect,
    /// Show pending client addresses (pairing secrets omitted)
    Pending,
    /// Accept a pending client's PIN; read the four digits from stdin, never argv
    Pair {
        #[arg(long)]
        client_ip: String,
    },
    /// Revoke the selected paired client's access
    Unpair { client_id: String },
    /// End the selected stream session; this can also stop its running game
    Stop { session_id: String },
}

#[derive(Subcommand)]
enum BrowserCmd {
    /// Recheck completed bytes and bind one platform review; never starts preparation
    Inspect {
        id: String,
        #[arg(long)]
        system: String,
    },
    /// Read a typed browser operation from bounded stdin (no credentials)
    Request {
        #[arg(long)]
        client_id: String,
    },
    List,
    /// Request cancellation; the connected browser must acknowledge it
    Cancel {
        id: String,
    },
}

#[derive(Subcommand)]
enum PrepareCmd {
    /// Accept a reviewed job and detach; registration happens when Marquee reconnects
    Start {
        id: String,
        #[arg(long)]
        review_token: String,
    },
    /// Inspect an archive and persist its review; writes no game files
    Inspect {
        path: PathBuf,
        #[arg(long)]
        system: String,
    },
    List,
    /// Prepare/register a reviewed job, or retry its interrupted phase
    Run {
        id: String,
        #[arg(long)]
        review_token: String,
    },
    /// Cancel before output preparation (keeps source archives)
    Cancel {
        id: String,
    },
}

#[derive(Subcommand)]
enum AppListCmd {
    /// Review a local Quiver-format list; does not install or run entries
    Preview {
        path: PathBuf,
        #[arg(long, default_value = "my-app-list")]
        source: String,
    },
    /// Approve selected entry IDs from a preview token
    Approve { token: String, ids: Vec<String> },
    /// List approved discovery entries
    List,
}

#[derive(Subcommand)]
enum CatalogueCmd {
    /// Import provider metadata exported from saved HTML (never installs games)
    Import {
        path: PathBuf,
    },
    List,
    Match {
        edition_id: String,
    },
    Link {
        edition_id: String,
        record_id: String,
        media_id: String,
    },
    Unlink {
        edition_id: String,
    },
}

#[derive(Subcommand)]
enum RunCmd {
    /// Serve the UI and API for a browser (the desktop app is `scripts/run.sh desktop`)
    Web {
        #[arg(long)]
        port: Option<u16>,
        /// Built UI directory
        #[arg(long, default_value = "apps/desktop/dist")]
        web_dir: PathBuf,
        /// Serve without opening a browser (headless use and development tools)
        #[arg(long)]
        no_open: bool,
    },
}

#[derive(Subcommand)]
enum TorrentCmd {
    /// Show whether transfer is enabled and its limits
    Status,
    /// Inspect a local torrent without contacting trackers or peers
    Inspect {
        path: PathBuf,
    },
    /// List durable transfers and download locations
    List,
    /// List completed torrent files and their linked preparation reviews
    Artifacts,
    /// Inspect a completed archive for a platform; approval remains separate
    Prepare {
        info_hash: String,
        path: PathBuf,
        #[arg(long)]
        system: String,
    },
    /// Legacy settings reset; public discovery is no longer supported
    Discovery {
        #[arg(long, action = clap::ArgAction::Set)]
        trackers: bool,
        #[arg(long, action = clap::ArgAction::Set)]
        dht: bool,
    },
    Pause {
        info_hash: String,
    },
    Resume {
        info_hash: String,
    },
    Stop {
        info_hash: String,
    },
    /// Turn library transfer on
    Enable,
    /// Turn library transfer off
    Disable,
    /// Allow or stop serving pieces to other devices
    Seeding {
        #[arg(action = clap::ArgAction::Set)]
        on: bool,
    },
    /// Limit speeds in KiB/s (0 is unlimited)
    Limits {
        upload: u32,
        download: u32,
    },
    /// Clear a legacy proxy setting with --off; transfers are LAN-only
    Proxy {
        #[arg(required_unless_present = "off")]
        url: Option<String>,
        #[arg(long, conflicts_with = "url")]
        off: bool,
    },
    /// Make a .torrent for a game file or folder (saved under the data dir)
    Create {
        path: PathBuf,
    },
    /// Seed a file or folder in the background manager; prints the address and magnet
    Seed {
        path: PathBuf,
        /// Address to accept peers on
        #[arg(long, default_value = "0.0.0.0:51413")]
        listen: std::net::SocketAddr,
    },
    /// Download a .torrent file or magnet link from your other device
    Get {
        source: String,
        #[arg(long)]
        into: PathBuf,
        /// Address of the device seeding it (host:port); repeatable
        #[arg(long = "peer")]
        peers: Vec<std::net::SocketAddr>,
        #[arg(long, default_value_t = 86400)]
        timeout_secs: u64,
        /// Metadata SHA-256 from torrent inspect; rejects a file changed after review
        #[arg(long)]
        review_token: Option<String>,
    },
}

#[derive(Subcommand)]
enum EmulatorsCmd {
    /// Preview the verified DuckStation profile and detected host (no settings writes)
    Profile { id: String },
    /// Apply a profile: recommended, custom, or disabled (preserves current values)
    ProfileSet {
        id: String,
        #[arg(long, default_value = "recommended", value_parser = ["recommended", "custom", "disabled"])]
        mode: String,
        #[arg(long, default_value = "Automatic", value_parser = ["Automatic", "Vulkan", "OpenGL", "Software"])]
        renderer: String,
        #[arg(long, default_value_t = 1)]
        scale: u8,
        #[arg(long)]
        vsync: bool,
    },
    /// Emulators Marquee can install, and what is installed
    List,
    /// Ask GitHub whether installed emulators have a newer version
    Check,
    /// Install or update an emulator inside Marquee's own folder
    Install { id: String },
    /// Install every emulator your library folders need and that is not installed yet
    InstallNeeded,
    /// Build a reviewed pinned recipe with rootless Podman; wait and report logs
    Build { id: String },
    /// Last source-build status (including interrupted builds)
    BuildStatus { id: String },
    /// Restore the previous source-built program, preserving saves
    Rollback { id: String },
    /// Open an installed emulator's own window
    Open { id: String },
    /// Remove an emulator's program (settings and saves stay unless --purge-data)
    Uninstall {
        id: String,
        #[arg(long)]
        purge_data: bool,
    },
}

#[derive(Subcommand)]
enum BiosCmd {
    /// BIOS images Marquee holds and the region of each
    List,
    /// Copy every recognisable BIOS from a folder or file into Marquee
    Import { path: PathBuf },
    /// Delete every BIOS Marquee holds for ps1 or ps2
    Remove { system: String },
}

#[derive(Subcommand)]
enum PortsCmd {
    /// Catalogue and install state (offline)
    List,
    /// Ask GitHub whether installed ports have a newer release
    Check,
    /// Install or update a port from its official GitHub release
    Install { id: String },
    /// Start an installed port
    Launch { id: String },
    /// Copy a verified ROM into a port folder (Shipwright, 2Ship)
    Setup { id: String, path: PathBuf },
}

#[derive(Subcommand)]
enum LibraryCmd {
    AddRoot {
        #[arg(long, default_value = "ps2")]
        system: String,
        path: PathBuf,
    },
}

#[derive(Subcommand)]
enum Ps3FirmwareCmd {
    Status,
    Review {
        path: PathBuf,
    },
    /// Opens RPCS3's isolated installer; finish its prompts, then close it
    Start {
        review_token: String,
    },
}

#[derive(Subcommand)]
enum RunnersCmd {
    List {
        #[arg(long)]
        json: bool,
    },
    Select {
        runner_id: String,
        /// Save the default for this platform (gb, gbc, ps1, ps2)
        #[arg(long)]
        system: Option<String>,
    },
    /// Set a game override; omit runner_id to return to the platform default
    ForGame {
        edition_id: String,
        runner_id: Option<String>,
    },
    /// Start a PS4 game with an update as `update` or `base` (the original)
    Version {
        edition_id: String,
        version: String,
    },
    Setup {
        runner_id: String,
    },
    Install {
        #[arg(long, default_value = "auto")]
        channel: String,
    },
    /// Delete the PCSX2 Marquee installed (settings, saves and BIOS stay)
    Uninstall,
}

#[derive(Subcommand)]
enum ArtworkCmd {
    Refresh {
        #[arg(long)]
        edition: Option<String>,
    },
}

/// Answer other starts while this window-less web server holds the library.
fn own_headless(core: &Arc<Core>, url: String, port: u16) -> marquee_core::error::Result<()> {
    use marquee_core::owner::{self, Answer, Reply, Request};
    let held = Arc::downgrade(core);
    owner::listen(&core.paths.data_dir, move |request| match request {
        Request::Web => Reply {
            url: Some(url.clone()),
            ..Reply::default()
        }
        .into(),
        // The desktop app is taking over: leave when nothing would be lost.
        Request::Yield => {
            let busy = held.upgrade().map(|core| core.busy_reason());
            match busy {
                Some(Ok(None)) => Answer {
                    reply: Reply {
                        yielded_port: Some(port),
                        ..Reply::default()
                    },
                    then: Some(Box::new(|| {
                        println!("The desktop app took over this library and web address.");
                        std::process::exit(0);
                    })),
                },
                Some(Ok(Some(reason))) => Reply {
                    refused: Some(reason.into()),
                    ..Reply::default()
                }
                .into(),
                _ => Reply {
                    refused: Some("the web server could not tell whether it is busy".into()),
                    ..Reply::default()
                }
                .into(),
            }
        }
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{}: {}", err.code, err.message);
            if let Some(ctx) = err.context {
                eprintln!("{}", ctx);
            }
            ExitCode::FAILURE
        }
    }
}

fn announce_web(url: &str, no_open: bool) {
    if no_open {
        // Explicit headless mode retains the machine-readable bootstrap link.
        println!("Marquee web UI: {url}");
    } else {
        println!("Marquee web UI: {}", url.split('#').next().unwrap_or(url));
        match marquee_core::server::open_browser(url) {
            Ok(()) => println!("Opening your library in the default browser."),
            Err(error) => {
                eprintln!("Could not open a browser: {}", error.message);
                println!("Open this private access link manually: {url}");
            }
        }
    }
}

fn streaming(
    socket: Option<&std::path::Path>,
    command: &StreamingCmd,
    data_dir: Option<PathBuf>,
) -> marquee_core::error::Result<()> {
    use marquee_core::streaming::runtime;
    use marquee_core::streaming::wolf::WolfClient;
    use std::io::Read;

    if matches!(
        command,
        StreamingCmd::Build
            | StreamingCmd::View { .. }
            | StreamingCmd::ViewerStatus
            | StreamingCmd::DisconnectViewer
            | StreamingCmd::GamePilotBuild { .. }
            | StreamingCmd::ReceiverInstall
            | StreamingCmd::ReceiverStatus
            | StreamingCmd::RuntimeStatus
            | StreamingCmd::Rollback
            | StreamingCmd::Probe { .. }
    ) {
        let paths = marquee_core::paths::Paths::resolve(data_dir)?;
        let value = match command {
            StreamingCmd::View { app_id } => {
                let socket = socket.ok_or_else(|| {
                    AppError::new(
                        "STREAMING_SOCKET",
                        "Pass the running Wolf host's absolute API socket",
                    )
                })?;
                marquee_core::streaming::viewer::view(&paths.data_dir, socket, app_id)?
            }
            StreamingCmd::ViewerStatus => marquee_core::streaming::viewer::status(&paths.data_dir)?,
            StreamingCmd::DisconnectViewer => {
                marquee_core::streaming::viewer::disconnect(&paths.data_dir)?
            }
            StreamingCmd::GamePilotBuild { blastem_dir } => {
                marquee_core::streaming::game_pilot::build(
                    &paths.data_dir,
                    blastem_dir,
                    &std::sync::atomic::AtomicBool::new(false),
                )?
            }
            StreamingCmd::ReceiverInstall => {
                serde_json::to_value(marquee_core::streaming::receiver::install(
                    &paths.data_dir,
                    &std::sync::atomic::AtomicBool::new(false),
                )?)?
            }
            StreamingCmd::ReceiverStatus => {
                serde_json::to_value(marquee_core::streaming::receiver::status(&paths.data_dir)?)?
            }
            StreamingCmd::Build => {
                eprintln!(
                    "Building pinned Wolf source; log: {}",
                    paths.data_dir.join("streaming/wolf/build.log").display()
                );
                serde_json::to_value(runtime::build(
                    &paths.data_dir,
                    &std::sync::atomic::AtomicBool::new(false),
                )?)?
            }
            StreamingCmd::RuntimeStatus => serde_json::to_value(runtime::status(&paths.data_dir)?)?,
            StreamingCmd::Rollback => serde_json::to_value(runtime::rollback(&paths.data_dir)?)?,
            StreamingCmd::Probe {
                nvidia,
                render_node,
            } => runtime::probe(
                &paths.data_dir,
                *nvidia,
                render_node.as_deref(),
                &std::sync::atomic::AtomicBool::new(false),
            )?,
            _ => unreachable!(),
        };
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    let socket = socket.ok_or_else(|| {
        AppError::new(
            "STREAMING_SOCKET",
            "Pass --socket with the absolute path to Wolf's local API socket",
        )
    })?;
    let client = WolfClient::new(socket)?;
    let value = match command {
        StreamingCmd::Build
        | StreamingCmd::View { .. }
        | StreamingCmd::ViewerStatus
        | StreamingCmd::DisconnectViewer
        | StreamingCmd::GamePilotBuild { .. }
        | StreamingCmd::ReceiverInstall
        | StreamingCmd::ReceiverStatus
        | StreamingCmd::RuntimeStatus
        | StreamingCmd::Rollback
        | StreamingCmd::Probe { .. } => {
            unreachable!("handled above")
        }
        StreamingCmd::Inspect => serde_json::to_value(client.inspect()?)?,
        StreamingCmd::Pending => serde_json::to_value(client.pending()?)?,
        StreamingCmd::Pair { client_ip } => {
            let mut bytes = Vec::new();
            std::io::stdin().take(65).read_to_end(&mut bytes)?;
            if bytes.len() > 64 {
                return Err(AppError::new(
                    "STREAMING_PIN",
                    "Enter only the four-digit PIN shown by Moonlight",
                ));
            }
            let pin = std::str::from_utf8(&bytes)
                .map_err(|_| AppError::new("STREAMING_PIN", "Enter a four-digit PIN"))?;
            client.pair(client_ip, pin.trim())?;
            serde_json::json!({"accepted": true, "message": "PIN accepted by Wolf; confirm pairing in Moonlight"})
        }
        StreamingCmd::Unpair { client_id } => {
            client.unpair(client_id)?;
            serde_json::json!({"accepted": true})
        }
        StreamingCmd::Stop { session_id } => {
            client.stop_session(session_id)?;
            serde_json::json!({"accepted": true, "message": "Stop requested; inspect sessions to confirm exit"})
        }
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn run() -> marquee_core::error::Result<()> {
    let args = Args::parse();
    if let Command::ConsoleInspect { system, path } = &args.command {
        println!(
            "{}",
            serde_json::to_string_pretty(&marquee_core::console::inspect(path, system)?)?
        );
        return Ok(());
    }
    if let Command::Ps3Inspect { path } = &args.command {
        println!(
            "{}",
            serde_json::to_string_pretty(&marquee_core::ps3::inspect(path)?)?
        );
        return Ok(());
    }
    if matches!(&args.command, Command::Ps3Firmware(Ps3FirmwareCmd::Status)) {
        let paths = marquee_core::paths::Paths::resolve(args.data_dir)?;
        let status = marquee_manager::ps3_firmware::read_status(&paths.data_dir)?;
        println!("{}", serde_json::to_string_pretty(&status)?);
        return Ok(());
    }
    // Streaming must remain usable while the desktop holds the library lease.
    // No data-directory resolution, manager start or transfer recovery here.
    if let Command::Streaming { socket, command } = &args.command {
        return streaming(socket.as_deref(), command, args.data_dir.clone());
    }
    // Inspect must stay offline even if the selected library has enabled jobs.
    // Do this before Core::open can restore transfers or acquire its DB lease.
    if let Command::Torrent(TorrentCmd::Inspect { path }) = &args.command {
        let (manifest, token) = marquee_core::transfer::inspect_file(path)?;
        let mut value = serde_json::to_value(&manifest)?;
        value["preparation_files"] =
            serde_json::to_value(marquee_manager::torrent::preparation_files(&manifest))?;
        value["review_token"] = token.into();
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    if matches!(&args.command, Command::Torrent(_)) {
        let paths = marquee_core::paths::Paths::resolve(args.data_dir.clone())?;
        let client = marquee_manager::Client::new(&paths.data_dir);
        if let Command::Torrent(command) = args.command {
            return torrent(&client, command);
        }
    }
    // Worker controls and preparation handoff must work while the launcher
    // owns library.db, and cannot start recovery/network work in Core.
    match &args.command {
        Command::Browser(command) => {
            use std::io::Read;
            let paths = marquee_core::paths::Paths::resolve(args.data_dir.clone())?;
            let client = marquee_manager::Client::new(&paths.data_dir);
            let value = match command {
                BrowserCmd::Request { client_id } => {
                    let mut bytes = Vec::new();
                    std::io::stdin()
                        .take(256 * 1024 + 1)
                        .read_to_end(&mut bytes)?;
                    if bytes.len() > 256 * 1024 {
                        return Err(AppError::new(
                            "BROWSER_REQUEST",
                            "Browser request exceeds 256 KiB",
                        ));
                    }
                    client.browser_request(client_id, serde_json::from_slice(&bytes)?)?
                }
                BrowserCmd::List => serde_json::to_value(client.browser_jobs()?)?,
                BrowserCmd::Inspect { id, system } => {
                    serde_json::to_value(client.inspect_browser(id, system)?)?
                }
                BrowserCmd::Cancel { id } => {
                    serde_json::to_value(client.request_browser_cancel(id)?)?
                }
            };
            println!("{}", serde_json::to_string(&value)?);
            return Ok(());
        }
        Command::Manager(command) => {
            let paths = marquee_core::paths::Paths::resolve(args.data_dir.clone())?;
            let client = marquee_manager::Client::new(&paths.data_dir);
            let status = match command {
                ManagerCmd::Status => client.status()?,
                ManagerCmd::Start => client.start_manager()?,
                ManagerCmd::Stop => client.stop()?,
            };
            println!("{}", serde_json::to_string_pretty(&status)?);
            return Ok(());
        }
        Command::Prepare(PrepareCmd::Inspect { path, system }) => {
            let paths = marquee_core::paths::Paths::resolve(args.data_dir.clone())?;
            let client = marquee_manager::Client::new(&paths.data_dir);
            println!(
                "{}",
                serde_json::to_string_pretty(&client.inspect(path, system)?)?
            );
            return Ok(());
        }
        Command::Prepare(PrepareCmd::Start { id, review_token }) => {
            let paths = marquee_core::paths::Paths::resolve(args.data_dir.clone())?;
            let client = marquee_manager::Client::new(&paths.data_dir);
            println!(
                "{}",
                serde_json::to_string_pretty(&client.start_job(id, review_token)?)?
            );
            return Ok(());
        }
        _ => {}
    }
    let web = matches!(args.command, Command::Run(RunCmd::Web { .. }));
    let no_open = matches!(
        args.command,
        Command::Run(RunCmd::Web { no_open: true, .. })
    );
    let core = match Core::open(args.data_dir.clone(), args.allow_fake) {
        Ok(core) => Arc::new(core),
        // The library is open elsewhere: show that same backend instead.
        Err(error) if web && error.code == "INSTANCE_BUSY" => {
            let data = marquee_core::owner::data_dir(args.data_dir)?;
            let reply = marquee_core::owner::ask(&data, marquee_core::owner::Request::Web);
            return match reply.and_then(|r| r.url) {
                Some(url) => {
                    announce_web(&url, no_open);
                    println!("Marquee is already running; this is the same live library.");
                    Ok(())
                }
                None => Err(error),
            };
        }
        Err(error) => return Err(error),
    };
    match args.command {
        Command::Streaming { .. } => unreachable!("handled without Core"),
        Command::Browser(_) => unreachable!("handled without Core"),
        Command::Manager(_) => unreachable!("handled without Core"),
        Command::Prepare(command) => {
            let value = match command {
                PrepareCmd::Start { .. } => unreachable!("handled without Core"),
                PrepareCmd::Inspect { path, system } => {
                    serde_json::to_value(core.inspect_preparation(&path, &system)?)?
                }
                PrepareCmd::List => serde_json::to_value(core.preparation_jobs()?)?,
                PrepareCmd::Cancel { id } => serde_json::to_value(core.cancel_preparation(&id)?)?,
                PrepareCmd::Run { id, review_token } => {
                    let job = core.run_preparation(&id, &review_token)?;
                    println!("{}", serde_json::to_string_pretty(&job)?);
                    if job.state != marquee_core::preparation::State::Registered {
                        return Err(AppError::new(
                            job.error_code.as_deref().unwrap_or("PREPARATION_FAILED"),
                            job.error
                                .unwrap_or_else(|| "Preparation needs attention".into()),
                        ));
                    }
                    return Ok(());
                }
            };
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Command::AppList(command) => match command {
            AppListCmd::Preview { path, source } => println!(
                "{}",
                serde_json::to_string_pretty(
                    &core
                        .preview_app_list(&source, &marquee_core::app_lists::read_local(&path)?)?
                )?
            ),
            AppListCmd::Approve { token, ids } => println!(
                "{} discovery entries approved",
                core.approve_app_list(&token, &ids)?
            ),
            AppListCmd::List => println!(
                "{}",
                serde_json::to_string_pretty(&core.app_list_entries()?)?
            ),
        },
        Command::Catalogue(command) => match command {
            CatalogueCmd::Import { path } => {
                use std::io::Read;
                let mut bytes = Vec::new();
                std::fs::File::open(path)?
                    .take(900_001)
                    .read_to_end(&mut bytes)?;
                if bytes.len() > 900_000 {
                    return Err(AppError::new("METADATA", "Snapshot exceeds 900 KB"));
                }
                let result = core.import_catalogue(serde_json::from_slice(&bytes)?)?;
                println!(
                    "Imported {} catalogue records and {} source systems",
                    result.records.len(),
                    result.systems.len()
                );
            }
            CatalogueCmd::List => println!(
                "{}",
                serde_json::to_string_pretty(&core.snapshot()?.catalogue)?
            ),
            CatalogueCmd::Match { edition_id } => println!(
                "{}",
                serde_json::to_string_pretty(&core.match_catalogue(&edition_id)?)?
            ),
            CatalogueCmd::Link {
                edition_id,
                record_id,
                media_id,
            } => core.link_catalogue(&edition_id, &record_id, &media_id)?,
            CatalogueCmd::Unlink { edition_id } => core.unlink_catalogue(&edition_id)?,
        },
        Command::Compat { json } => {
            let rows = core.compat_report()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else {
                for row in &rows {
                    let status = format!("{:?}", row.status).to_lowercase();
                    let note = row.note.as_deref().unwrap_or("");
                    println!("{status:9} {:8} {}  {note}", row.system, row.title);
                }
                let mut totals = std::collections::BTreeMap::new();
                for row in &rows {
                    *totals.entry(row.status).or_insert(0) += 1;
                }
                let totals: Vec<_> = totals
                    .iter()
                    .map(|(s, n)| format!("{n} {}", format!("{s:?}").to_lowercase()))
                    .collect();
                println!("{} games: {}", rows.len(), totals.join(", "));
            }
        }
        Command::Windows(WindowsCmd::Watch { folder, off }) => {
            let folders = core.watch_downloads(&folder, !off)?;
            println!("{}", serde_json::to_string_pretty(&folders)?);
        }
        Command::Windows(WindowsCmd::Discover { dry_run }) => {
            let report = core.discover_downloads(dry_run)?;
            if !dry_run && !report.is_empty() {
                core.scan(None, None)?;
            }
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Windows(WindowsCmd::Setup) => {
            println!("{}", core.setup_windows()?.display());
        }
        Command::Windows(WindowsCmd::ImportLutris { dry_run }) => {
            let report = core.import_lutris(dry_run)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Windows(WindowsCmd::Add {
            exe,
            name,
            prefix,
            proton,
        }) => {
            let path = core.add_windows_game(&exe, &name, prefix, &proton)?;
            println!("{}", path.display());
        }
        Command::Windows(WindowsCmd::Run { game_file, program }) => {
            let code = core.run_in_windows_game(&game_file, &program)?;
            println!("exit {code}");
        }
        Command::Ps3Install { packages, rap } => {
            let installed = core.install_ps3_packages(&packages, &rap)?;
            core.scan(None, None)?;
            println!("{}", serde_json::to_string_pretty(&installed)?);
        }
        Command::Package(PackageCmd::Export { edition_id, out }) => {
            let exported = core.export_package(&edition_id, &out)?;
            println!("{}", serde_json::to_string_pretty(&exported)?);
        }
        Command::Xbox360Arcade { source, out } => {
            let games = core.add_xbox360_arcade(&source, &out)?;
            println!("{}", serde_json::to_string_pretty(&games)?);
        }
        Command::Package(PackageCmd::ExportAll { out, system }) => {
            let outcomes = core.export_all_packages(&out, &system, &mut |o| {
                eprintln!(
                    "{:8} {:8} {:7.2} GB ({:6.2} GB shared)  {}{}",
                    o.status,
                    o.system,
                    o.bytes as f64 / 1e9,
                    o.shared_bytes as f64 / 1e9,
                    o.title,
                    o.reason
                        .as_ref()
                        .map(|r| format!(": {r}"))
                        .unwrap_or_default()
                );
            })?;
            println!("{}", serde_json::to_string_pretty(&outcomes)?);
        }
        Command::Package(PackageCmd::Describe) => {
            let described = core.describe_games(true)?;
            println!("Described {} game folders", described.len());
        }
        Command::Package(PackageCmd::Verify { packages }) => {
            let mut failed = 0;
            for package in packages {
                match marquee_core::packages::verify_package(&package) {
                    Ok(v) => println!(
                        "ok      {} files {:.2} GB  {}",
                        v.files,
                        v.bytes as f64 / 1e9,
                        package.display()
                    ),
                    Err(error) => {
                        failed += 1;
                        println!("FAILED  {}: {error}", package.display());
                    }
                }
            }
            if failed > 0 {
                return Err(marquee_core::error::AppError::new(
                    "PORTABLE",
                    format!("{failed} package(s) failed verification"),
                ));
            }
        }
        Command::Package(PackageCmd::Covers { archives, packages }) => {
            let report = marquee_core::packages::package_coverage(&archives, &packages)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Package(PackageCmd::Inspect { package, into }) => {
            let report = core.import_package(&package, into.as_deref(), true)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Package(PackageCmd::Import { package, into }) => {
            let report = core.import_package(&package, into.as_deref(), false)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Library(LibraryCmd::AddRoot { system, path }) => {
            // Validates against the shipped descriptors (ps2, ps1).
            let label = marquee_core::catalog::by_id(&system)?.display_name;
            let root = core.add_root(&system, path, Some(label))?;
            println!("{}", serde_json::to_string_pretty(&root)?);
        }
        Command::Intake {
            paths,
            delete,
            no_scan,
        } => {
            let mut archives = Vec::new();
            for p in paths {
                if p.is_dir() {
                    for e in std::fs::read_dir(&p)?.flatten() {
                        let f = e.path();
                        let ext = f.extension().map(|x| x.to_string_lossy().to_lowercase());
                        if f.is_file() && matches!(ext.as_deref(), Some("zip" | "7z" | "rar")) {
                            archives.push(f);
                        }
                    }
                } else {
                    archives.push(p);
                }
            }
            archives.sort();
            let mut changed = false;
            let mut failed = 0usize;
            for a in &archives {
                match core.intake_archive(a, delete) {
                    Ok(r) => {
                        changed |= matches!(
                            r.outcome,
                            marquee_core::intake::Outcome::Imported
                                | marquee_core::intake::Outcome::KeptArchive
                                | marquee_core::intake::Outcome::AlreadyPresent
                        );
                        println!(
                            "{}: {:?}{} - {}",
                            a.display(),
                            r.outcome,
                            r.system.map(|s| format!(" ({s})")).unwrap_or_default(),
                            r.message
                        );
                    }
                    Err(e) => {
                        failed += 1;
                        println!("{}: error {} - {}", a.display(), e.code, e.message);
                    }
                }
            }
            if changed && !no_scan {
                let report = core.scan(None, None)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
            if failed > 0 {
                return Err(AppError::new(
                    "INTAKE_FAILED",
                    format!(
                        "{failed} of {} archive imports failed; successful imports were kept",
                        archives.len()
                    ),
                ));
            }
        }
        Command::Torrent(_) => unreachable!("handled without Core"),
        Command::Add {
            paths,
            dry_run,
            delete,
            install,
            no_setup,
        } => {
            use marquee_core::add::{AddOptions, Route};
            let mut to_set_up: Vec<(String, String)> = Vec::new();
            let options = AddOptions {
                delete_source: delete,
                allow_install: install,
            };
            let mut plans = Vec::new();
            for path in paths {
                plans.extend(core.identify_add(&path)?);
            }
            if plans.is_empty() {
                println!("Nothing to add.");
            }
            let mut changed = false;
            let mut failed = 0usize;
            for plan in &plans {
                let route = serde_json::to_value(plan.route)?;
                let mut line = format!(
                    "{}\n  {}",
                    plan.path.display(),
                    route.as_str().unwrap_or_default()
                );
                for part in [&plan.system, &plan.title, &plan.id].into_iter().flatten() {
                    line.push_str(&format!(" | {part}"));
                }
                if plan.bytes > 0 {
                    line.push_str(&format!(" | {:.1} GB", plan.bytes as f64 / 1e9));
                }
                println!("{line}");
                for need in &plan.setup {
                    let how = if need.automatic {
                        "Marquee sets it up"
                    } else {
                        "add it yourself"
                    };
                    println!("  needs: {} ({how})", need.name);
                }
                if dry_run || !plan.actionable() {
                    if !plan.note.is_empty() {
                        println!("  {}", plan.note);
                    }
                    continue;
                }
                if plan.route == Route::InstallPs3 && !install {
                    println!("  Skipped: it runs an installer. Pass --install to allow it.");
                    continue;
                }
                match core.add_path(&plan.path, &options) {
                    Ok(report) => {
                        changed |= report.changed;
                        println!("  {}", report.message);
                        if report.changed && plan.setup.iter().any(|n| n.automatic) {
                            if let (Some(system), Some(id)) = (&plan.system, &plan.id) {
                                let id = id.split(' ').next().unwrap_or(id);
                                to_set_up.push((system.clone(), id.to_string()));
                            }
                        }
                    }
                    Err(e) => {
                        failed += 1;
                        println!("  error {} - {}", e.code, e.message);
                    }
                }
            }
            if changed {
                let report = core.scan(None, None)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
            if !no_setup {
                for (system, id) in &to_set_up {
                    println!("Setting up {system} {id}");
                    match core.run_setup(system, id, core.hub(), &|step| println!("  {step}")) {
                        Ok(done) => println!("  ready: {}", done.join(", ")),
                        Err(e) => {
                            failed += 1;
                            println!("  error {} - {}", e.code, e.message);
                        }
                    }
                }
            }
            if failed > 0 {
                return Err(AppError::new(
                    "ADD_FAILED",
                    format!("{failed} item(s) failed; the others were kept"),
                ));
            }
        }
        Command::Setup { game, check } => {
            let setup = match game.as_slice() {
                [edition] => core.edition_setup(edition)?,
                [system, id] => core.title_setup(system, id)?,
                _ => unreachable!("clap takes one or two values"),
            };
            if setup.needs.is_empty() {
                println!("Nothing special is needed.");
            }
            for need in &setup.needs {
                let state = if need.ready { "ready  " } else { "missing" };
                let how = if need.ready || need.automatic {
                    ""
                } else {
                    " (add it yourself)"
                };
                println!("{state}  {}{how}", need.name);
            }
            if !check && setup.pending() {
                let done = core.run_setup(&setup.system, &setup.title_id, core.hub(), &|step| {
                    println!("{step}")
                })?;
                println!("Set up: {}", done.join(", "));
            }
        }
        Command::Prune => {
            println!("removed {}", core.prune_missing()?);
        }
        Command::Scan { root } => {
            let report = core.scan(root.as_deref(), None)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::List { system, json } => {
            let mut snap = core.snapshot()?;
            if let Some(system) = system {
                snap.editions.retain(|e| e.system == system);
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&snap.editions)?);
            } else {
                for edition in snap.editions {
                    println!(
                        "{}\t{}\t{}\t{}",
                        edition.id,
                        edition.system,
                        if edition.missing { "missing" } else { "ok" },
                        edition.title
                    );
                }
            }
        }
        Command::Ps3Firmware(command) => {
            let status = match command {
                Ps3FirmwareCmd::Status => core.ps3_firmware_status()?,
                Ps3FirmwareCmd::Review { path } => core.review_ps3_firmware(&path)?,
                Ps3FirmwareCmd::Start { review_token } => {
                    core.install_ps3_firmware(&review_token)?
                }
            };
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        Command::ConsoleInspect { .. } => unreachable!("handled without Core"),
        Command::Ps3Inspect { .. } => unreachable!("handled without Core"),
        Command::Runners(RunnersCmd::List { json }) => {
            let runners = core.refresh_runners()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&runners)?);
            } else {
                for runner in runners {
                    println!(
                        "{}\t{}\t{}\t{}",
                        runner.id,
                        runner.source,
                        runner.bios_state.as_str(),
                        runner.display_name
                    );
                }
            }
        }
        Command::Runners(RunnersCmd::Select { runner_id, system }) => {
            if let Some(system) = system {
                core.select_system_runner(&system, &runner_id)?;
            } else {
                core.select_runner(&runner_id)?;
            }
            println!("selected {runner_id}");
        }
        Command::Runners(RunnersCmd::ForGame {
            edition_id,
            runner_id,
        }) => {
            core.set_game_runner(&edition_id, runner_id.as_deref())?;
            println!("saved emulator choice for {edition_id}");
        }
        Command::Runners(RunnersCmd::Version {
            edition_id,
            version,
        }) => {
            core.set_game_version(&edition_id, &version)?;
            println!("saved version choice for {edition_id}");
        }
        Command::Runners(RunnersCmd::Setup { runner_id }) => {
            core.open_setup(&runner_id)?;
            println!("opened setup for {runner_id}");
        }
        Command::Runners(RunnersCmd::Install { channel }) => {
            let sink = Arc::new(FnSink(|event: CoreEvent| match event {
                CoreEvent::ToolInstallProgress { message, .. } => println!("{message}"),
                CoreEvent::ToolInstallFinished { runner_id, .. } => {
                    println!("installed {}", runner_id.unwrap_or_else(|| "pcsx2".into()));
                }
                CoreEvent::ToolInstallFailed { message, .. } => {
                    eprintln!("{message}");
                }
                _ => {}
            }));
            let runners = core.install_pcsx2(&channel, sink)?;
            println!("{}", serde_json::to_string_pretty(&runners)?);
        }
        Command::Runners(RunnersCmd::Uninstall) => {
            core.uninstall_pcsx2()?;
            println!("PCSX2 removed. Settings, saves and BIOS were kept.");
        }
        Command::Emulators(cmd) => {
            let list = match cmd {
                EmulatorsCmd::Profile { id } => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&core.emulator_profile(&id)?)?
                    );
                    return Ok(());
                }
                EmulatorsCmd::ProfileSet {
                    id,
                    mode,
                    renderer,
                    scale,
                    vsync,
                } => {
                    let mode = match mode.as_str() {
                        "custom" => marquee_core::profiles::Mode::Custom,
                        "disabled" => marquee_core::profiles::Mode::Disabled,
                        _ => marquee_core::profiles::Mode::Recommended,
                    };
                    let config = marquee_core::profiles::Config {
                        mode,
                        custom: marquee_core::profiles::Options {
                            renderer,
                            resolution_scale: scale,
                            vsync,
                        },
                    };
                    println!(
                        "{}",
                        serde_json::to_string_pretty(
                            &core.configure_emulator_profile(&id, config)?
                        )?
                    );
                    return Ok(());
                }
                EmulatorsCmd::List => core.list_emulators()?,
                EmulatorsCmd::Check => core.check_emulator_updates()?,
                EmulatorsCmd::BuildStatus { id } => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(
                            &core.source_builds.status(&core.paths, &id)?
                        )?
                    );
                    return Ok(());
                }
                EmulatorsCmd::Rollback { id } => core.rollback_emulator(&id)?,
                EmulatorsCmd::Build { id } => {
                    core.build_emulator(&id)?;
                    let mut last_phase = String::new();
                    loop {
                        if let Some(status) = core.source_builds.status(&core.paths, &id)? {
                            if status.phase != last_phase {
                                println!("{}", status.message);
                                last_phase = status.phase.clone();
                            }
                            if status.state != "running" {
                                println!("Log: {}", status.log_path.display());
                                if status.state != "succeeded" {
                                    return Err(AppError::new("BUILD_FAILED", status.message));
                                }
                                break;
                            }
                        }
                        thread::sleep(Duration::from_millis(500));
                    }
                    core.list_emulators()?
                }
                EmulatorsCmd::Install { id } => {
                    let sink = Arc::new(FnSink(|event: CoreEvent| match event {
                        CoreEvent::ToolInstallProgress { message, .. } => println!("{message}"),
                        CoreEvent::ToolInstallFailed { message, .. } => eprintln!("{message}"),
                        _ => {}
                    }));
                    core.install_emulator(&id, sink)?
                }
                EmulatorsCmd::InstallNeeded => {
                    let sink = Arc::new(FnSink(|event: CoreEvent| match event {
                        CoreEvent::ToolInstallProgress { message, .. } => println!("{message}"),
                        CoreEvent::ToolInstallFailed { message, .. } => eprintln!("{message}"),
                        _ => {}
                    }));
                    let done = core.install_needed(sink)?;
                    println!(
                        "{}",
                        if done.is_empty() {
                            "nothing to install: every emulator your library needs is already there"
                                .to_string()
                        } else {
                            format!("installed: {}", done.join(", "))
                        }
                    );
                    return Ok(());
                }
                EmulatorsCmd::Open { id } => {
                    core.open_emulator(&id)?;
                    println!("opened {id}");
                    return Ok(());
                }
                EmulatorsCmd::Uninstall { id, purge_data } => {
                    core.uninstall_emulator(&id, purge_data)?
                }
            };
            println!("{}", serde_json::to_string_pretty(&list)?);
        }
        Command::Bios(cmd) => match cmd {
            BiosCmd::List => {
                for b in core.list_bios()? {
                    println!("{}\t{}\tv{}\t{}", b.system, b.region, b.version, b.file);
                }
            }
            BiosCmd::Import { path } => {
                let report = core.import_bios(&path)?;
                for b in &report.added {
                    println!("added {} {} v{} {}", b.system, b.region, b.version, b.file);
                }
                println!("{} added, {} ignored", report.added.len(), report.ignored);
            }
            BiosCmd::Remove { system } => {
                println!("removed {} file(s)", core.remove_bios(&system)?);
            }
        },
        Command::Ports(cmd) => {
            let list = match cmd {
                PortsCmd::List => core.list_ports()?,
                PortsCmd::Check => core.check_port_updates()?,
                PortsCmd::Install { id } => {
                    let sink = Arc::new(FnSink(|event: CoreEvent| {
                        if let CoreEvent::PortProgress { message, .. } = event {
                            println!("{message}");
                        }
                    }));
                    core.install_port(&id, sink)?
                }
                PortsCmd::Launch { id } => {
                    core.launch_port(&id)?;
                    println!("started {id}");
                    return Ok(());
                }
                PortsCmd::Setup { id, path } => core.start_port_setup(&id, path)?,
            };
            println!("{}", serde_json::to_string_pretty(&list)?);
        }
        Command::Artwork(ArtworkCmd::Refresh { edition }) => {
            let report = core.refresh_artwork(edition.as_deref(), None)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Run(RunCmd::Web {
            port,
            web_dir,
            no_open,
        }) => {
            let assets = marquee_core::server::dir_assets(web_dir);
            core.start_receipt_publisher();
            core.devices_resume();
            let handle = marquee_core::server::start(Arc::clone(&core), Some(assets), port)?;
            own_headless(&core, handle.url(), handle.addr.port())?;
            announce_web(&handle.url(), no_open);
            println!("Press Ctrl+C to stop.");
            loop {
                thread::sleep(Duration::from_secs(3600));
            }
        }
        Command::SteamInspect => {
            println!("{}", serde_json::to_string_pretty(&core.inspect_steam())?)
        }
        Command::Health => {
            println!("{}", core.health()?);
        }
        Command::Launch { edition_id } => {
            let session = core.launch(&edition_id, &[], Arc::new(NoopSink))?;
            println!("session {}", session.id);
            loop {
                thread::sleep(Duration::from_millis(100));
                let snap = core.snapshot()?;
                let current = snap.sessions.iter().find(|s| s.id == session.id);
                match current {
                    Some(s) if s.state == SessionState::Running => continue,
                    Some(s) => {
                        println!(
                            "{} duration={}s exit={:?}",
                            s.state.as_str(),
                            s.duration_seconds.unwrap_or(0),
                            s.exit_code
                        );
                        if s.state == SessionState::Failed {
                            return Err(AppError::new(
                                "SPAWN_FAILED",
                                s.error.clone().unwrap_or_else(|| "session failed".into()),
                            ));
                        }
                        break;
                    }
                    None => break,
                }
            }
        }
    }
    Ok(())
}

fn torrent(
    client: &marquee_manager::Client,
    command: TorrentCmd,
) -> marquee_core::error::Result<()> {
    use marquee_manager::torrent::{Request, TorrentSettings, TransferStatus};
    if !matches!(
        command,
        TorrentCmd::Status | TorrentCmd::List | TorrentCmd::Artifacts | TorrentCmd::Inspect { .. }
    ) {
        client.start_manager()?;
    }
    let settings = || {
        if marquee_manager::torrent::adopted(client.data_dir())? {
            marquee_manager::torrent::read_settings(client.data_dir())
        } else {
            client.torrent::<TorrentSettings>(Request::Settings)
        }
    };
    let status = || client.torrent::<TransferStatus>(Request::Status);
    let save = |settings| client.torrent::<()>(Request::SetSettings { settings });
    let pause = |hash: &str, paused| {
        client.torrent::<()>(Request::Pause {
            hash: hash.into(),
            paused,
        })
    };
    match command {
        TorrentCmd::Artifacts => println!(
            "{}",
            serde_json::to_string_pretty(&client.torrent_downloads()?)?
        ),
        TorrentCmd::Prepare {
            info_hash,
            path,
            system,
        } => println!(
            "{}",
            serde_json::to_string_pretty(&client.inspect_torrent(&info_hash, &path, &system)?)?
        ),
        TorrentCmd::Inspect { path } => println!(
            "{}",
            serde_json::to_string_pretty(&marquee_core::transfer::inspect_file(&path)?.0)?
        ),
        TorrentCmd::List => println!("{}", serde_json::to_string_pretty(&status()?)?),
        TorrentCmd::Discovery { trackers, dht } => {
            let mut settings = settings()?;
            settings.trackers = trackers;
            settings.dht = dht;
            save(settings)?;
        }
        TorrentCmd::Pause { info_hash } => pause(&info_hash, true)?,
        TorrentCmd::Resume { info_hash } => pause(&info_hash, false)?,
        TorrentCmd::Stop { info_hash } => {
            client.torrent::<()>(Request::Stop { hash: info_hash })?
        }
        TorrentCmd::Status => println!("{}", serde_json::to_string_pretty(&settings()?)?),
        TorrentCmd::Enable | TorrentCmd::Disable => {
            let mut t = settings()?;
            t.enabled = matches!(command, TorrentCmd::Enable);
            save(t.clone())?;
            println!("library transfer {}", if t.enabled { "on" } else { "off" });
        }
        TorrentCmd::Seeding { on } => {
            let mut t = settings()?;
            t.seeding = on;
            save(t.clone())?;
        }
        TorrentCmd::Proxy { url, off: _ } => {
            let mut t = settings()?;
            t.proxy = url;
            save(t.clone())?;
            println!("local-network transfers only; public discovery is disabled");
        }
        TorrentCmd::Limits { upload, download } => {
            let mut t = settings()?;
            t.upload_kbps = upload;
            t.download_kbps = download;
            save(t.clone())?;
        }
        TorrentCmd::Create { path } => {
            let path = std::fs::canonicalize(path)?;
            let created: marquee_manager::torrent::Created = client.torrent(Request::Create {
                path,
                listen: None,
                seed: false,
            })?;
            println!(
                "{}\n{}\n{}",
                created.path.display(),
                created.info_hash,
                created.magnet
            );
        }
        TorrentCmd::Seed { path, listen } => {
            let path = std::fs::canonicalize(path)?;
            let created: marquee_manager::torrent::Created = client.torrent(Request::Create {
                path,
                listen: Some(listen),
                seed: true,
            })?;
            println!("torrent file: {}\nmagnet: {}\nSeeding in marquee-manager; use torrent stop {} to stop.", created.path.display(),created.magnet,created.info_hash);
        }
        TorrentCmd::Get {
            source,
            into,
            peers,
            timeout_secs,
            review_token,
        } => {
            std::fs::create_dir_all(&into)?;
            let destination = std::fs::canonicalize(&into)?;
            let (hash, result) = if source.starts_with("magnet:") {
                let mut link = source.clone();
                for peer in &peers {
                    link.push_str(&format!("&x.pe={peer}"));
                }
                // Queue first, then get its identity from the durable list.
                let result = client.torrent::<()>(Request::Get {
                    link,
                    destination: Some(destination.clone()),
                });
                let hash = marquee_core::transfer::magnet_hash(&source)?;
                (hash, result)
            } else {
                let path = std::path::Path::new(&source);
                let path = std::fs::canonicalize(path)?;
                let (manifest, token) = marquee_core::transfer::inspect_file(&path)?;
                let result = client.torrent::<()>(Request::AddFile {
                    path,
                    review_token: review_token.unwrap_or(token),
                    peers,
                    destination: Some(destination.clone()),
                });
                (manifest.info_hash, result)
            };
            if let Err(error) = result {
                if error.code != "TORRENT_EXISTS" {
                    return Err(error);
                }
                let state = status()?;
                if !state
                    .items
                    .iter()
                    .any(|e| e.info_hash == hash && e.directory == destination.join(&hash))
                {
                    return Err(AppError::new("TORRENT_CONFLICT", "This torrent already has a different destination; use torrent list and resume"));
                }
                pause(&hash, false)?;
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
            loop {
                let status = status()?;
                if let Some(item) = status.items.iter().find(|e| e.info_hash == hash) {
                    if matches!(item.state.as_str(), "complete" | "sharing" | "seeding") {
                        println!(
                            "Downloaded: {} ({} bytes) in {}. Installation is separate.",
                            item.name,
                            item.total,
                            item.directory.display()
                        );
                        break;
                    }
                    if item.state == "error" || item.state == "source_missing" {
                        return Err(AppError::new(
                            "TORRENT",
                            item.error
                                .clone()
                                .unwrap_or_else(|| "Source files are missing".into()),
                        ));
                    }
                }
                if std::time::Instant::now() >= deadline {
                    pause(&hash, true)?;
                    return Err(AppError::new(
                        "TORRENT_TIMEOUT",
                        "Download paused after timeout; progress and transfer record were kept",
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    Ok(())
}
