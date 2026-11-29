# Marquee

A Fedora/Linux game library and launcher with managed emulators, native ports,
game media and private-display streaming. The desktop app and authenticated
browser UI share one Rust core and library.

## Features

- **Unified library:** platform shelves, search, favourites, editions, play history,
  and a per-game emulator selector with a clear platform default.
- **Managed emulation:** supported console adapters, pinned runtime installs/source
  builds, BIOS/firmware setup and separate settings/save folders. PS3 and Xbox 360
  have direct verified-ISO launch adapters; compatibility remains title-specific.
- **Downloads and preparation:** background manager jobs for reviewed archives,
  LAN-only torrent transport and browser-assisted downloads, with resumable history and
  verified installation receipts.
- **Native ports and discovery:** managed port/recomp recipes, local Quiver app-list
  import and a link to its community catalogue. Required original assets remain
  part of each recipe's setup.
- **Artwork and metadata:** cached covers and game facts, provider search with
  release review, and automatic enrichment after supported imports.
- **Game media:** linked soundtracks, a music player, image/video collections and
  reviewed YouTube/yt-dlp workflows.
- **Headless streaming:** private display/audio through Wolf and a managed viewer.
  Library Stream launches begin with BlastEm and Xenia; other runners need their
  own adapters and acceptance. Streamed saves are separate from local profiles.

Steam has read-only inventory and launches through its official client. Direct
Epic/GOG installation, game package transfer between PCs (export and import work)
and library-wide streaming remain unfinished. PS4 compatibility is
per title ([play results](catalog/compat.json)); PS5 games do not play. See the [roadmap](docs/ROADMAP.md) and [documentation index](docs/README.md).

## What Marquee adds on top of the emulators

Each emulator is a good program on its own; Marquee is the layer that makes them
behave like one console you just play.

- **Games start ready.** Marquee writes each emulator's first-run settings before
  launch, so there are no setup wizards, update prompts, exit confirmations or menus:
  Cemu skips Getting Started, xemu its welcome screen, RPCS3 its "Exit Game?" box,
  Shipwright most of its first-launch dialogs. Fullscreen is the default.
- **Keyboard layouts that work.** Emulators that ship no keyboard mapping get one
  (RMG for N64, Cemu's GamePad, Xenia, PCSX2), written once so your own later
  layout or controller is kept.
- **Stop game.** A frozen fullscreen game can be ended from Marquee (close, then
  kill after 8 s), and the time played still counts.
- **One library, isolated profiles.** Every emulator runs from Marquee's own folder
  with its own settings and saves, never your host installs; pinned versions with
  checksums, rollback for source builds, play time and save snapshots per game.
- **Dumps become playable.** Archive intake, BIOS/firmware import matched by name,
  size or hash, Wii U titles read from `meta.xml`, Xbox redump images trimmed to
  XISO, PS4 packages unpacked for recomps (with a fixed LibOrbisPkg).
- **Streaming.** Games can run on a private virtual display and stream to Moonlight,
  so the same library plays on another screen.

## Technologies and tools

| Area | Technologies | Role in Marquee |
| --- | --- | --- |
| Languages | **Rust**, **TypeScript / JavaScript**, **HTML / CSS**, **SQL**, **Python**, **Bash** | Core/CLI/manager; UI and styling; database schemas; media/build/streaming helpers; shell setup and runtime wrappers |
| Desktop and web UI | **Tauri 2**, **Svelte 5**, **Vite**, **WebKitGTK** | Native Linux shell and shared browser interface |
| Data and jobs | **SQLite / rusqlite**, JSON manifests, SHA-256, **librqbit**, UnRAR | Library/job state, verified preparation receipts and torrent transport |
| Builds and isolation | **Cargo**, **Node.js**, **pnpm**, rootless **Podman** | Application builds, selected source-built runtimes and isolated streaming hosts |
| Streaming host | **Wolf**, **GStreamer**, **gst-wayland-display**, **PulseAudio** | Private virtual desktops, game audio, video encoding and transport |
| Graphics bridge | **Wayland**, **Gamescope**, **XWayland**, **SDL**, **Vulkan**, NVIDIA **NVENC** | Native/private display paths, X11 emulator compatibility and hardware-assisted streaming where supported |
| Streaming client | **Moonlight Qt** | Managed reference viewer: video/audio playback and forwarded keyboard/mouse/controller input; physical-controller acceptance is still pending |
| Discovery | **Quiver** app-list conventions | Imported discovery data and reviewed native-port recipes. Upstream Quiver uses **C# / .NET / Avalonia**; Marquee does not embed its application |
| Artwork and facts | **libretro-database / thumbnails**, **TheGamesDB**, **SteamGridDB**, **ScreenScraper** | Cached artwork and metadata, with provider-specific keys, matching and release review |
| Soundtracks and video | **yt-dlp**, **FFmpeg**, browser/native media playback | YouTube discovery, reviewed import experiments and supported media preparation; durable acquisition coverage remains incomplete |
| Store ecosystem | **Steam**, **Legendary**, **GOG / gogdl**, **umu-launcher**, **Proton / GE-Proton** | Steam inventory/official-client launch and the store/compatibility integration track. **Lutris / Heroic** are optional, not required backends |
| Diagrams | Aircloud Creative Studio **ELK / elkjs** | Automatic node placement and edge routing for the architecture SVG |

**Sunshine and Apollo are planned alternative streaming hosts**, not currently
active Marquee backends. Wolf supplies the implemented Linux private-display
path; Moonlight is the receiving client. **Jellyfin** is a planned optional media
connector; Marquee's own hosted media-library direction is tracked separately.
See [streaming roles](docs/STREAMING.md#project-roles-and-backend-choice),
[Quiver integration](docs/QUIVER_INTEGRATION.md) and [media hosting](docs/MEDIA_LIBRARY.md).

## Emulators and native runtimes

Catalogue presence, a library launch adapter and a successful game test are
separate levels of support. The current emulator names and roles are:

| Systems | Emulator | Current role |
| --- | --- | --- |
| PlayStation / PlayStation 2 | **DuckStation / PCSX2** | Library launch adapters |
| PlayStation 3 | **RPCS3** | Verified disc-ISO launch and managed firmware setup; God of War III menu/audio/input accepted |
| Xbox 360 | **Xenia Canary** | Verified ISO launch; initial native headless adapter |
| Genesis / Mega Drive | **BlastEm** | Library launch and initial native headless adapter |
| NES, SNES, GB, GBC, PC Engine | **Mesen** | Library launch adapters; NES/SNES local acceptance recorded |
| GB / GBC; GBA tool | **mGBA** | Alternative GB/GBC runner and managed source-build tool; no general GBA library adapter yet |
| Nintendo DS / Nintendo 64 | **melonDS / Rosalie's Mupen GUI (RMG)** | Library launch adapters |
| Dreamcast / Neo Geo | **Flycast / FinalBurn Neo (FBNeo)** | Library launch adapters; firmware and matching game-set requirements apply |
| Sega Saturn / Nintendo 3DS | **Ymir / Azahar** | Library launch; Saturn BIOS matched by hash; Euro 96 and Pokémon Moon boot |
| Wii U | **Cemu** | Library launch of decrypted folder games named from `meta.xml`; update and DLC from Cemu's storage; Smash Bros. boots |
| Original Xbox | **xemu** | Library launch with the owner's BIOS, MCPX ROM and hard disk; XISO images (redump trimmed); Forza Motorsport starts |
| PSP / PS Vita | **PPSSPP / Vita3K** | PSP library launch (ISO/CSO/CHD/PBP); Persona 3 Portable runs. Vita3K installed with firmware 3.74, games need their licence key |
| GameCube / Switch | **Dolphin / Eden** | Library launch; Metroid Prime (CISO) and Nightshade / Breath of the Wild run; Switch keys and firmware placed by Marquee |
| PS4 / PS5 | **shadPS4 / KytyPS5** | PS4 library launch of extracted games named from `param.sfo`, per-game fixes as config overrides; compatibility is per title. KytyPS5 setup only |

Managed native-engine recipes include **Shipwright / Ship of Harkinian**,
**2Ship2Harkinian**, **Zelda 64: Recompiled**, **sm64coopdx**, **Fallout 2 Community
Edition**, **UZDoom** and **DriveClub Recomp** (PS4, native Linux; plays from the
owner's base and 1.28 update dumps). Installing an engine does not supply its required original
game data. See [emulators](docs/EMULATORS.md), [console preparation](docs/CONSOLE_PREPARATION.md)
and [native-port discovery](docs/QUIVER_INTEGRATION.md).

## Architecture

![Marquee architecture: one library with local and private-display launch paths](docs/diagrams/architecture.svg)

Marquee owns the library and launch decisions. The hidden `marquee-manager` owns
supported acquisition/preparation jobs; downloaded files become library entries
only after validation. Emulator programs, original sources, firmware and writable
profiles have separate lifecycles. See [storage design](docs/STORAGE_LAYOUT.md)
and the [game packages](docs/PORTABLE_PACKAGES.md).

The [offline storage relocation tool](docs/STORAGE_LAYOUT.md#offline-relocation-tool)
moves collection trees onto a chosen root with SHA-256 inventories, interruption
recovery, rollback and compatibility links for existing library paths. Managed
emulator profiles and active torrent/streaming storage retain their current paths.

The diagram uses Aircloud Creative Studio's **ELK** auto-layout engine. Its
[editable source](docs/diagrams/architecture.mmd), [layout data](docs/diagrams/architecture.layout.json)
and [render script](scripts/render-architecture.ts) are included. To regenerate
with the sibling Studio checkout and its installed dependencies:

```bash
../aircloud-creative-studio/node_modules/.bin/tsx scripts/render-architecture.ts
```

## Run

See [runtime files, BIOS locations and safe cleanup](docs/RUNTIME_FILES.md) for
what the built app needs, where firmware and saves live, and how existing games
get covers and metadata.
**Settings → Storage** now shows those locations and measures usage on demand.
It also configures the collection folder for new-platform immediate imports and
an additional BIOS input folder. See [storage controls and migration limits](docs/STORAGE_MANAGER.md).
Managed installations can be moved on the same filesystem through a reviewed,
exclusive workflow with receipt verification, interruption recovery and rollback.

**Native streaming:** Wolf API controls are available through `marquee streaming
--socket /absolute/path/wolf.sock` (inspect, pending, pair, unpair, stop). Native
`streaming build`, `runtime-status`, `probe` and `rollback` manage a pinned local
source build with software/NVIDIA checks and image receipts. ST2 Fedora-to-itself
passed 2026-10-24 (synthetic stream and Sonic/BlastEm in Wolf's virtual desktop,
keyboard/mouse, saves, disconnect/reconnect). Library-owned headless launch is available for BlastEm and Xenia. First-run
host setup UI, an embedded receiver and a second-device gate remain open.
See [source reuse, commands and gates](docs/STREAMING.md).

Needs Node 22+, pnpm (`corepack enable pnpm`), and Rust for the desktop/CLI. On Fedora, install WebKit and the other Tauri devel packages first:

```bash
./scripts/setup.sh                # Fedora devel packages, then checks rustc / node / pnpm
(cd apps/desktop && pnpm install)
./scripts/run.sh desktop          # optimized app, built when needed; no Vite/web server
./scripts/run.sh dev              # explicit browser development with hot reload
```

Desktop rendering automatically uses an accelerated shared-memory transport on NVIDIA/Wayland. `MARQUEE_RENDERER=software ./scripts/run.sh desktop` retains the compatibility fallback. See [rendering modes, production launch and live benchmark results](docs/DESKTOP_RENDERING.md).

CLI (same core; use `--data-dir` for an isolated database):

```bash
cargo run -p marquee-cli -- --data-dir /tmp/marquee-dev library add-root --system ps2 ~/Games/ps2
cargo run -p marquee-cli -- --data-dir /tmp/marquee-dev scan
cargo run -p marquee-cli -- --data-dir /tmp/marquee-dev list --system ps2 --json
cargo run -p marquee-cli -- --data-dir /tmp/marquee-dev runners install --channel auto
cargo run -p marquee-cli -- --data-dir /tmp/marquee-dev artwork refresh
cargo build -p marquee-manager -p marquee-cli        # scripts/run.sh builds the companion automatically
cargo run -p marquee-cli -- prepare inspect /absolute/path/Game.zip --system genesis
cargo run -p marquee-cli -- prepare run JOB_ID --review-token TOKEN_FROM_INSPECTION
cargo run -p marquee-cli -- prepare start JOB_ID --review-token TOKEN_FROM_INSPECTION  # detach
cargo run -p marquee-cli -- prepare list             # register pending receipts
cargo run -p marquee-cli -- manager status           # also: manager start | stop
cargo run -p marquee-cli -- intake "Game (USA).zip"    # legacy immediate importer
cargo run -p marquee-cli -- emulators build blastem   # Linux x86_64; Git + rootless Podman
cargo run -p marquee-cli -- --data-dir /tmp/marquee-dev ports install zelda64recomp   # also: ports list | check | launch
```

**One app, two surfaces.** The desktop app is standalone by default. In **Settings → Local sharing**, choose **Open in browser** to enable browser access on demand and open the same library in your default browser. There is no token to copy, paste or manage. `scripts/run.sh both` opens desktop and browser together, including when the desktop is already running. `scripts/run.sh web` (`marquee run web`) opens the browser version without a native window and reuses the existing backend when the library is already open. Both surfaces show the same games, covers, ports and launches, and see each other's changes live.

Authentication remains automatic: the launcher supplies a private access fragment, the browser saves it and removes it from the address bar. Later visits in that browser can use the plain loopback address. If this browser has not connected before, or its saved access has expired, the connection screen points to **Open in browser** in the desktop app. API requests remain authenticated; the server is loopback-only, rejects foreign `Host` headers, and serves covers with a separate capability. The internal token stays in `<data dir>/server.token` (mode 600). `--no-open` runs the browser backend headlessly and prints the private bootstrap link for scripts or manual fallback: `scripts/run.sh web --no-open`. Keep that link private. Set `MARQUEE_WEB=1` (or `MARQUEE_PORT=<port>`) to serve browser access without opening a tab on native startup. Playing music or game media alone opens a separate loopback surface that serves only those files.

Every UI build is stamped; a window or tab left open across a rebuild shows a Reload banner. While developing, `scripts/run.sh dev` waits for a healthy backend and opens the authenticated Vite URL automatically. Its backend uses `--no-open` to avoid opening a second tab before Vite. It proxies API and artwork to the backend's actual selected port, reuses an authenticated backend for the same library, and honors `MARQUEE_DATA_DIR` (or `--data-dir PATH`). `MARQUEE_DEV_PORT` changes Vite's port; `MARQUEE_API_URL` selects an existing loopback backend outside the default port range. Failed browser startup is visible on every route with a retry button. Controller input in the browser is not evidence for the Tauri window.

**Desktop** uses the real library and the same Home/Games/Music/Media/Tools/Streaming/Settings chrome. With no imported media or enabled source it is empty; the optional legacy Lutris bridge stays disconnected until explicitly enabled. Install PCSX2 from Home, Games, or Settings: Marquee downloads the official AppImage and unpacks it into its own data dir (no Flatpak wizard). Point library roots at your disc folders (automated acquisition jobs are the target); covers are looked up by disc serial and cached. **Native ports** appear as tagged games, with engine installation/configuration in Tools; retail data should eventually flow from store/detection jobs, with **Open folder** as fallback today. **Tools → Purple for Aion 2** provides managed setup and opening with progress, stop/retry and private diagnostics; Purple performs account sign-in, game downloads and patching. This is an unverified Linux compatibility recipe. A persistent Downloads screen is not implemented; Purple progress is on its Tools card. Other Windows-app recipes remain demo-only.

Dev URL params: `?route=library`, `?mode=big`, `?theme=light`, `?splash=0`, `?motion=0`.

Before pushing, run `scripts/check.sh` (there is no hosted CI). It formats and tests the Rust core/CLI, compiles the desktop crate (prints `BLOCKED` if WebKit/DBus devel are missing; **fails** if they are present and compile errors), then `pnpm check` / `pnpm test` / `pnpm build`. Frontend-only: `pnpm test` inside `apps/desktop/`.

## Layout

```
apps/desktop/   Svelte 5 + TypeScript + Vite UI and Tauri 2 shell
crates/core/    library DB/receipt import, scan, launch/session adapters, command layer, events, web server
crates/manager/ hidden preparation worker, private socket/client, jobs/receipts and ownership migration
crates/media/   shared bounded archive/CUE/ISO helpers, catalogue and errors
crates/cli/     `marquee` diagnostics over the same core
catalog/        system/emulator/port descriptors, source builds and streaming recipes
scripts/        setup.sh, run.sh, check.sh, make-icon.py
docs/           ROADMAP.md, STORE_INTEGRATION.md, PS2.md, PS1.md, UNIFIED_LIBRARY.md, and supporting notes
```

## Secrets

Keys (SteamGridDB, Steam Web API, SteamID, IGDB/Twitch, RAWG) are managed in **Settings → API keys**, in the native app and in the browser surface alike. A value is read from, in order: what you saved in Marquee, the process environment, then `MARQUEE_ENV_FILE` or a `.env` found while developing inside this checkout (see `.env.example`; git-ignored). A release build does not search parent directories for `.env`. Saved values live in `<config dir>/keys.json`, readable only by you, and the UI only ever sees where a key comes from and its last four characters, never the value. Adding a key to Marquee is one entry in `crates/core/src/keys.rs`. Never put a Steam password anywhere: Marquee launches through the Steam client, which keeps its own login. Cover refresh uses a SteamGridDB key when configured; IGDB and RAWG remain unused infrastructure for later artwork and Steam extras.

## License

[MIT](LICENSE).

## Unified library and correction pass

See [the unified-library model, Jak/OpenGOAL example, and next implementation milestone](docs/UNIFIED_LIBRARY.md) and [the correction report](docs/CORRECTIONS.md). The browser demo now includes a Jak edition/run selector; the real library includes installed native ports alongside discs.

## UI and navigation

See the [UI/UX implementation record and remaining visual acceptance](docs/UI_UX.md). Home contains personal library entries; catalogue records have their own discovery view. Installed port engines are labeled as needing unchecked game setup rather than automatically Ready to play. Settings groups everyday preferences separately from provider keys and library maintenance.

## Tools and launchers

The desktop defaults to **Balanced** visual effects to avoid large blur and grain passes. Settings → Look and feel offers Full effects and Reduce motion. See the [performance findings, fixes and remaining native profiling checks](docs/DESKTOP_RENDERING.md).

**Tools → Emulators → mGBA** now offers a pinned source-build pilot with progress, logs, cancellation/retry and previous-version rollback. Compiler and runtime dependencies stay in rootless Podman; GB/GBC/GBA library import remains follow-up work. See [source builds and verification](docs/EMULATORS.md#source-builds-mgba-pilot) and [game-only/headless modes](docs/EMULATORS.md#game-only-windows-and-headless-emulation).

The target normal flow detects and manages store helpers automatically. The current custom shortcut editor is an advanced feature, not the planned account-connection workflow. Use **Tools → Add launcher** to configure existing apps, AppImages, or native runtimes. Saved launchers support individual arguments, a working directory, readiness checks, and pinning. Steam/Lutris/Heroic command detection is included. See [launcher setup, supported behavior, and verification](docs/LAUNCHERS.md).

## Legacy Lutris bridge

The read-only Lutris bridge is explicitly optional. Tools → Legacy integrations reveals its connection settings; a fresh setup never reads its game database or imports cached store listings automatically. Existing explicitly saved connections remain enabled, and disconnecting removes only the projected view. Available database paths can be suggested without opening them. No Lutris files, prefixes or credentials are changed. No further Lutris setup/import work is required for the direct-store milestones. See [bridge behavior and its superseded priority](docs/LAUNCHERS.md#legacy-lutris-library-bridge).
