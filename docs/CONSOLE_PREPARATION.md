# Console collection: inventory and preparation plan

Updated 2026-10-25. The owner reports adding **Switch, PS3, PS4, original Xbox and
Xbox 360 games**. The source tree has now been inventoried read-only using filesystem metadata and
ZIP headers, followed by the explicitly authorized preparation pilots below.
The initial inventory was read-only; later installation and launch evidence is
recorded per platform.

[Marquee manager](MARQUEE_MANAGER.md) owns preparation jobs; Marquee owns library
and launch. This document owns the platform backlog. [Emulators](EMULATORS.md)
records current tool behavior. Do not equate catalogue entries with game adapters.

## Current repository evidence

Updated 2026-12-13. Play results live in
[`catalog/compat.json`](../catalog/compat.json). That registry is the record
for this machine. An upstream compatibility list can still say a title does
not start after a Marquee patch has it in gameplay. Gran Turismo Sport update
1.69 is the clear case: shadPS4's Linux report says it does not start, and it
races on `shadps4-ngs2` (revision 13, installed 2026-12-10). See
[Gran Turismo Sport](#gran-turismo-sport-ps4-2026-11-30).

Library Play with at least one gameplay check now exists for PS3 (RPCS3 and
`rpcs3-fixed`), PS4 (`shadps4-ngs2`), PS5 (KytyPS5; Demon's Souls on its own
fork), Xbox, Xbox 360, Switch, Wii U, and the earlier cartridge and disc
systems. ASTRO BOT reaches its opening scene, then stops at a scene-object
assertion. Dreamcast Collection reaches menus only.
Streaming acceptance is a separate gate and is still limited to BlastEm and
Xenia.

The table below is the backlog as it stood in October 2026. Later sections of
this file record the pilots. `metadata.rs` can retain provider platform
identifiers without providing import or launch support.

### October 2026 gap list

| Platform / proposed ID | Tool entry then | Missing before library Play, as of October 2026 |
| --- | --- | --- |
| Nintendo Switch / `switch` | No managed emulator entry found | Select and validate a runner; content inventory, prerequisites, installation/launch adapter and live evidence |
| PlayStation 3 / `ps3` | RPCS3 managed install/open, read-only discovery, reviewed manager-owned firmware setup | Verified ISO registration and direct launch implemented; live acceptance, broader package preparation and edition relationships remain |
| PlayStation 4 / `ps4` | shadPS4 managed install/open and `-g` Library Play runner (experimental) | Package extraction job, `ps4` system descriptor, title/version relationships and live launch/validation |
| PlayStation 5 / `ps5` | KytyPS5 managed install/open, experimental Linux research build | Actual input inspection, pinned runtime/CLI contract, reviewed preparation, library launch and title-specific live acceptance |
| Original Xbox / `xbox` | xemu managed install/open; BIOS/MCPX/HDD requirements recorded | Firmware/HDD configuration, input format inspection, tested conversion only when needed, library/launch/save adapter |
| Xbox 360 / `xbox360` | Pinned Linux Xenia Canary; verified ISO preparation, registration and launch | Vanquish menu, audio, focused keyboard input and clean exit confirmed; gameplay and native save/relaunch remain unverified |

This is local code evidence, not a claim about current upstream emulator support.
Runner selection, package handling and exact supported formats must be verified
against pinned upstream documentation/builds during implementation. Do not add
system descriptors with a generic `{rom}` command merely to populate the shelf.

## Observed source inventory

Root: local `sample_images/` in this checkout (ignored by git in full, including
key files). Observed 21 files, 120,861,997,153 bytes total across existing and new
platforms. Full paths/sizes and ZIP-header summaries are in ignored
`data/manager-pilot/source-inventory.json`; no key contents were read.

| Platform | Observed source shape | Preparation status |
| --- | --- | --- |
| PS3 | God of War III `.7z`, 35,786,199,527 bytes; headers contain a 38,169,870,336-byte `.dec.iso` plus text | Explicitly unpacked; verified BCUS98111 ISO registered and launched directly through RPCS3; gameplay acceptance pending |
| PS4 | The Last of Us Remastered `.pkg.rar`, about 47.2 GB; separate Shadow of the Colossus `.torrent` metadata | Filename is only a format hint; RAR payload/torrent files not installed or fetched |
| Switch | Firmware ZIP containing `.nca`; Nightshade ZIP containing `.nsp`; Zelda base ZIP containing `.xci` plus `.url`; separate DLC ZIP containing `.nsp`; two `.keys` files | Containers recorded separately; no base/update/DLC identity or key validity inferred |
| Xbox | Splinter Cell `.iso.rar`, about 6.3 GB | Inner layout not inspected; requires xemu-specific format/configuration work |
| Xbox 360 | Vanquish `.iso.rar`, about 6.2 GB | Retained source; verified XDVDFS ISO prepared and registered in the main library; live menu/input acceptance below |

The small Sonic Genesis ZIP was the M1 real preparation pilot in an isolated
database. Its source hash was unchanged, and no other collection files were
extracted. The existing user library remained at schema 5 with 856 editions and
29 sessions during inspection; it was not reset. The new build migrates libraries
additively to schema 6 on opening.

PS3-specific progress: [PS3 discovery](PS3.md) now provides native/browser/CLI
read-only archive and folder inspection. It does not close the broader inventory,
preparation or launch gates below. Reviewed firmware setup is implemented with
isolated staging and output receipts; see the same PS3 page for live evidence. The supplied archive contains an ISO,
so its next recipe needs image/filesystem inspection rather than assuming a loose
PS3_GAME folder. The owner later authorized unpacking; its verified BCUS98111 ISO now uses the direct launch adapter.

## P0 — Read-only inventory (in progress)

- [x] Establish supplied source root: checkout `sample_images/`; inspect only that
  tree and existing library configuration. Additional roots are not assumed.
- [ ] Complete inventory beyond supplied archives: torrent records, unpacked folders and existing emulator installs
  without changing them. Record path/volume, size, platform hint and attribution.
  Enumerate archive headers with existing safety limits; defer full hashing of
  large payloads until selected work requires it.
- [ ] Classify outer container separately from inner content: archive, disc image,
  game folder, installable package, firmware, update, DLC, key/license material or
  unknown. An extension such as `.iso` or `.pkg` is ambiguous across platforms.
- [ ] Record base title/version relationships only with reliable metadata. Preserve
  region/revision variants and all source files. Handle encrypted, split,
  password-protected or incomplete inputs as explicit blocked cases.
- [ ] Produce a reviewable inventory and choose one representative base game/input
  per platform for later acceptance. Do not install the entire collection as a batch.

Inventory output should include `source_ref`, outer/inner kind, platform evidence,
size, known title/version/content role, current preparation state, missing
prerequisites, proposed recipe and next action. Exclude secrets and key contents.
Retain uncertain items in a source/preparation view; do not fabricate playable
library installations to make them visible.

## P1 — Common requirements before platform recipes

Use manager M1/M2 contracts: stable artifact/receipt IDs, reviewed destination,
space estimate, restart recovery, user-action states and idempotent library
publication. Distinguish base games from updates/DLC and firmware at the model
level before importing any package-based collection. Never feed all `.iso` files
through the existing PS1/PS2 size heuristic; explicit platform evidence/review is
required. Never extract a known Xbox/Switch archive through the legacy intake
path just because its contents include a familiar extension.

An archive is a source container, not an installation recipe. Unknown or
unsupported formats remain retained sources with a useful reason and next action.
Existing emulator installations can be inventoried/adopted without taking over
their configuration, accounts or saves automatically.

## P2 — Per-platform recipe spikes

The order of spikes is chosen from the actual inventory and a usable runner on
this host, not console generation. Tool availability alone does not close a gate.

| Platform | Spike deliverable and acceptance |
| --- | --- |
| PS3 | Pin RPCS3 build; distinguish prepared disc folders, packages and installed titles using validated metadata; support one chosen input; install firmware through a tested method, preserve keys/licenses privately; select the real boot target and map saves; reject update-only inputs as base installs |
| PS4 | Pin shadPS4 build; inspect one actual input; verify the supported package/prepared-directory workflow and base/update requirements; installation creates a receipt only after outputs validate; a title that cannot launch stays explicitly blocked/untested |
| PS5 | Pin the modern KytyPS5 Linux build, inspect an actual supported input and CLI contract, isolate saves/settings, implement reviewed base-game preparation and observe title-specific gameplay/exit/save acceptance |
| Original Xbox | Pin xemu build; validate BIOS/MCPX/HDD and write only managed configuration with receipts; determine whether the supplied image is accepted or needs an explicit reviewed conversion; retain original media and user HDD/saves |
| Switch | Select an available runner after checking target-host and distribution requirements; inspect actual content/title relationships; verify firmware/key configuration without logging secrets; implement one supported base-game path before updates/DLC; no assumed universal package support |
| Xbox 360 | Select a usable runner/build and target-host execution method; inspect actual disc/folder/package layout; implement one supported base-game path with clear host/runtime limits; define profile/save locations before updates or extra content |

For every spike, record exact build, input kind, identity evidence, dependencies,
storage behavior, install/repair procedure, executable/argv, settings/saves and
known limitations. Use upstream sources at implementation time; no runner choice
is approved merely by appearing in an older expansion list.

## P3 — Library and live acceptance per platform

- [ ] Add validated system descriptors, scanner/installed-title inventory and
  runner capabilities together; avoid hard-coded package handling in Svelte.
- [ ] Register each verified base installation once; attach updates/DLC to that
  installation and retain independent editions, sources and saves.
- [ ] Exercise interrupted preparation, offline volume, missing firmware/key,
  unsupported/encrypted input and failed launch with useful recovery actions.
- [ ] Observe a selected real game's boot, input, save/load, exit/return and restart
  on the target host. Record a title-specific result; do not infer all games work.
- [ ] Verify update/repair rollback and uninstall preserve selected save/HDD/source
  retention rules. An opened emulator window is not a game session.

PS3 menu/video/audio/navigation and clean exit passed; its gameplay/native-save gates remain open. The broader gates remain open for the other systems. Existing PS1/PS2 and other platform
acceptance requirements remain independent. Downloading more games does not
close any preparation or compatibility gate.


## Next PS4 input after the decomp pilot (2026-10-25)

The retained Shadow of the Colossus torrent payload is already present under the
ignored `data/manager-pilot/shadow-torrent-20261022/payload/` tree. A read-only
check found three regular `.pkg` candidates with `7f434e54` package magic:

| Filename role hint (not yet parsed identity) | Bytes |
| --- | --- |
| CUSA08809 full/base | 13,567,262,720 |
| CUSA08809 patch v1.01 | 16,842,752 |
| CUSA08809 DLC | 131,072 |

No new torrent download is required to start this spike. Header magic and
filenames do not establish package validity, content IDs, decryption readiness,
base/update compatibility or emulator support. Next inspect bounded package
metadata with the pinned shadPS4 core/installer contract; review base and additions
separately before any extraction or installation. None of these packages was
installed or launched in this pass. The larger Last of Us RAR remains another
source candidate. No PS5 game input has been identified in this checked pilot
collection; KytyPS5 acceptance needs an actual supported input independently.


## Bounded PS4/PS5 inspection (2026-10-25)

CLI `marquee console-inspect --system ps4 /absolute/input.pkg` and
`--system ps5 /absolute/input.rar` run without opening the library, starting a
manager or executing content. The same API is available from shadPS4/KytyPS5's
Tools dialog under **content inspection**. No inspection confers playability.

The original PS4 reader checks CNT magic, declared size when present, bounded
metadata tables, duplicate entry IDs, file ranges, a readable PARAM.SFO and
agreement between header/SFO title IDs. Content roles come from SFO category,
never filenames. Metadata-only packages can omit the outer size; all table ranges
remain bounded, and absence is reported. No keys, license data or decryption are
read by this inspector. Format layout references: LibOrbisPkg revision
`643477263b2644e0803e0f58b8726ea4e3f3b7d4` PkgReader.cs and ShadPKG revision
`7a02c1e56b40477b26a660884deda1f3ca8d2eab` PKGHeader. No upstream code copied.

Actual retained PS4 metadata identifies CUSA08809 base 01.00 (`gd`), update 01.01
(`gp`), and additional content (`ac`, LIFESWORD content ID). The DLC omits the
outer package-size field; this is reported separately rather than treating it
as a full game. These are inspected inputs, not installed titles.

The owner's new **Demon's Souls [PPSA01342]** RAR is 53,436,284,598 bytes.
Its complete header inventory contains 242,951 entries / 223,257 files, declaring
87,221,552,511 unpacked bytes, with `sce_sys/param.json` (4,103 bytes) and
`eboot.bin` (46,574,897 bytes) candidates. The PPSA identity is still a filename
hint until internal JSON is parsed. No full extraction or PS5 launch was performed
by inventory. Ordinary imports keep their 20,000-entry limit. The new console-only
RAR inventory streams headers with 500,000-entry, 30-second, 128-GiB declared-size
and 256-candidate bounds; partial results are explicit and never an install plan.
Traversal and RAR redirections remain refused.

Runtime source review: shadPS4 v.0.20.0 revision
`529ceb32f5546b820588f194b903cc39d08015fe`; modern KytyPS5 release
`KytyPS5-2026-10-25-83f8bfd`, revision
`83f8bfd3c9c35fcb135ef6c33dfd88bbfe066ee2`. shadPS4's core accepts prepared
game/ELF paths; it is not a universal package installer. Kyty's CLI accepts
`--game <directory|elf|zar>` and must have its actual profile/save contract checked
before a library adapter. Do not pass the RAR directly to that CLI.

### Isolated PS4 preparation spike (2026-10-25)

After metadata inspection, the retained CUSA08809 **base only** was prepared in
an ignored pilot folder with official ShadPKG v2.1.0 `shadpkg-debian`, 3,257,280
bytes, SHA-256
`8fb98f60a2bf0d3995b5635c1cb5f92964ceeb25bb0202822fa63ca7aa1cd8ee`.
The operator test ran it inside bubblewrap with network/PID namespaces, read-only
system/tool/source mounts and a single writable new output tree. No license
creation or PSN-bypass action was invoked. Private logs may contain tool internals
and are not product output or git artifacts.

Extraction exited 0 with 43 regular files, a base-game `eboot.bin` SELF candidate
and the original package retained. Updates and DLC were not overlaid. Exact tool
and output records live under ignored `data/manager-pilot/ps4-preparation/`.
The official verified shadPS4 v.0.20.0 runtime was installed in the separate
`console-runtime` library; its first boot uses dedicated XDG config/data/cache and
working directories. A window observation is pending. Neither successful
extraction nor a running emulator process establishes game compatibility.

This is a preparation/host-contract spike, not yet a durable console installer or
library Play adapter. Before publication, define stable installation manifests,
validate prepared metadata/executables, bind updates/DLC explicitly, isolate
profiles/saves and record actual boot/gameplay/exit results. The KytyPS5 Linux
runtime is also installed only in this isolated pilot; PS5 payload extraction and
launch have not been attempted.

### KytyPS5 pin (PS5-1, 2026-11-26)

Catalogue pin: GitHub asset
`KytyPS5-2026-10-25-83f8bfd-Linux-x86_64.tar.gz`, SHA-256
`737ea99ea0022adae2b63f07b5bd1e708c8aa2acdd1a77f83531494b48b6d7e9`
(digest published on the release). The 2026-10-25 source review still holds:
`--game <directory|elf|zar>`. Profile and save directories were not confirmed
against a live Linux process, so there is no library runner. Do not pass a RAR
to this CLI. Demon's Souls on Linux remains Logo-only in the later compatibility
notes; PS5-2 Library Play is not realistic on that title yet.

Primary tool: [ShadPKG v2.1.0](https://github.com/seregonwar/ShadPKG/releases/tag/v2.1.0).

**DriveClub (2026-11-27).** The owner's CUSA00093 RARs each hold one stored PKG,
unpacked with `marquee_media::archive` (Fedora's 7-Zip has no RAR codec). The
inspector reads base 01.00 (`gd`) and update 01.28 (`gp`, delta/cumulative patch).
ShadPKG in the same bubblewrap sandbox extracted the base (85 files, 16 GB,
`game000.dat` present) but segfaults on the update after writing only `sce_sys`,
with a disk-backed `/tmp` and an unlimited stack too: its known heap corruption on
updates ([issue 3](https://github.com/seregonwar/ShadPKG/issues/3)). Candidates:
LibOrbisPkg `PkgTool pkg_extract` (LGPL-3.0, .NET) or a Rust extractor in Marquee
(PS4-2). Staging: `~/Games/Marquee/.staging/driveclub/`.
LibOrbisPkg revision `92a4e7f8` extracts the update (57 PFS files, 20 GB, no
`game.chc`: the package has none) once patched
([`catalog/source-builds/liborbispkg/`](../catalog/source-builds/liborbispkg/README.md)).
Unpatched on .NET 6+ it zero-fills compressed blocks, which made the recomp fault
at guest offset 0x738a61 every boot; patched, it matches ShadPKG on all 58 base files. Its
`param.sfo` and the other PKG entries outside the PFS came from ShadPKG, which
writes them before it crashes. ShadPKG for bases, LibOrbisPkg for updates.

### shadPS4 launch contract (PS4-1, 2026-11-26)

The managed Linux SDL build keeps Tools/open on `-b`/`--big-picture`. Library Play
uses the documented SDL/Qt CLI: `-g <eboot.bin|elf|game-folder>` and
`-f true|false` for the window vs fullscreen setting. Isolation is the shared
`env XDG_CONFIG_HOME/XDG_DATA_HOME/XDG_CACHE_HOME` prefix under
`<data>/shadps4/xdg-*`; no extra `--user-path` flag is passed. A PS4 game is not
importable until the PS4-2 package job and PS4-3 system descriptor exist. Live
boot of a prepared title was not performed.


## Xbox-family inspection and Xenia runtime (2026-10-25)

The shared read-only console inspector now accepts explicit `xbox` and `xbox360`
RAR inputs. Tools → xemu / Xenia Canary → Content inspection uses the same API;
CLI: `marquee console-inspect --system xbox360 /absolute/game.iso.rar`.
ISO members are labelled disc candidates, not validated Xbox images. `default.xbe`
and `default.xex` are boot candidates when present. Nothing is extracted or added
to Games by inspection.

Actual header inventories found one 7,825,162,240-byte ISO in the supplied
Splinter Cell archive and one 7,838,695,424-byte ISO in the Vanquish archive.
Both inventories completed without extraction. Their inner disc filesystem,
executable identity and compatibility remain unverified.

Xenia Canary's official native Linux AppImage is pinned at revision
`451f915566d57436555c6eb4ee77bb4717eb01de`, 18,868,728 bytes, SHA-256
`b96b2723b0af55b5c4d837916e12035f172fe9ebbab2e90ba6c64f2f21fd5d8b`.
(Since 2026-11-28 the library pin is newer; `catalog/emulators/xenia.json` is
current. The private-display streaming image still uses this one.)
The catalogue installs this exact artifact. Launch explicitly sets storage,
content, cache and config paths under Marquee's Xenia tree; custom arguments
cannot replace those paths or request portable mode. Upstream XDG defaults alone
would not isolate these files. Updates replace only the program.

This is a managed runtime, not an Xbox 360 library adapter. The next step is a
reviewed preparation plan for the chosen ISO, bounded XDVDFS/XEX inspection,
per-title launch/input/save ownership and real Vanquish acceptance. xemu still
needs MCPX, BIOS and HDD configuration before its Splinter Cell pilot. The current
Xenia Linux release supersedes older Windows/Wine-only assumptions; upstream
compatibility must still be checked for the exact game and build.

References: [official pinned release](https://github.com/xenia-canary/xenia-canary/releases/tag/451f915),
[pinned storage and target contract](https://github.com/xenia-canary/xenia-canary/blob/451f915566d57436555c6eb4ee77bb4717eb01de/src/xenia/app/xenia_main.cc).


## Xbox 360 verified ISO adapter (2026-10-25)

The prior runtime-only slice is superseded for verified XDVDFS ISOs. The shared
reader checks known partition offsets, both volume markers, bounded root-directory
links/file ranges, root `default.xex`, XEX2 optional-header bounds and one execution
identity. Cycles, duplicate execution metadata, non-XEX2 boot files, symlinks and
invalid title IDs are refused. It reads metadata only; no executable decryption,
license processing or game execution occurs during inspection.

Manager preparation now accepts an explicitly reviewed Xbox 360 archive. It
validates the extracted ISO before promotion; receipt verification rechecks the
format as well as output hashes. Library scanning uses a dedicated `xbox360_iso`
kind and the verified title ID. Launch and readiness recheck the current identity.
Legacy PlayStation intake/scanning refuses Xbox-family volume markers instead of
turning a large Xbox ISO into a PS2 entry. Loose XEX, packages, updates and DLC
remain outside this adapter.

Library Play selects the managed Xenia runner and passes a literal `--target=`
argument plus explicit fullscreen/windowed mode. The dropdown beside Play uses
the existing compatible-runner/override mechanism. Storage, content, config,
cache and logs stay under the instance's Xenia tree, with path overrides refused.
First-run defaults select Vulkan and keyboard controller emulation; existing
configuration is preserved. Enter is Start; WASD moves, arrows look, J/K/U/I are
A/B/X/Y, Q/E are triggers and 1/3 are bumpers. Native saves are Xenia-owned under
its title/content hierarchy; state portability is not implied.

Actual retained Vanquish ISO metadata: title `53450841`, media `58359DF4`, version
field 1, disc 1/1, partition offset 265,879,552, boot XEX 5,230,592 bytes. The
7,838,695,424-byte ISO was prepared in the isolated pilot through the manager;
the original RAR is retained. Metadata verification is not gameplay acceptance.
Live video/audio/input, native save/relaunch and clean-exit evidence remain
separate gates until observed. Original Xbox/xemu still needs its own firmware,
HDD and disc adapter; Xbox 360 support does not supply those prerequisites.

Read-only CLI inspection now also accepts
`marquee console-inspect --system xbox360 /absolute/game.iso`. The inspector never
labels a game playable by itself. UI content inspection displays title/media IDs
and disc number, while Add games includes Xbox 360 folders and Downloads and
archives includes explicit Xbox 360 preparation.


Live pilot follow-up: the first native-Wayland attempt produced a white window
with music. Pinned Xenia GTK source only creates an XCB surface, so its catalogue
now sets `GDK_BACKEND=x11` to use XWayland on Fedora. The owner then confirmed a
visible menu with audio and functioning keyboard controls after clicking the game
to focus it. That is menu/input acceptance, not yet gameplay/save acceptance.
First-run mappings also move right-stick click to H and reduce triggers to Q/E,
so they cannot consume the K/I face-button bindings. Existing user configurations
remain untouched; this fixes new managed profiles, not arbitrary personal setups.


The owner closed both isolated attempts normally; each session recorded exit 0.
The corrected XWayland session ran for 175 seconds. No gameplay or native-save
acceptance was reported before closing. The normal game page, compatible Xenia
selector and title/media/disc inspection passed browser checks, including 390 px
with no overflow or JS errors. Xbox 360 now maps to TheGamesDB platform 15 for
reviewed facts search and the Microsoft Xbox 360 thumbnail namespace for artwork.
The provider platform mapping is documented by [TheGamesDB](https://thegamesdb.net/list_games.php?platform_id=15).


Main-library rollout completed through the same reviewed manager workflow.
Vanquish is registered with title ID `53450841`; the library now has 858 editions,
with the previous 857 entries preserved. Its display title was cleaned and artwork
refresh completed. Facts search returned two same-title Xbox 360 candidates, so no
ambiguous provider match was applied. Full checks and the production desktop build
passed. The next live gate is gameplay, followed by native save and relaunch.

## Xbox 360 Arcade: full mode and pop-ups (2026-11-29)

- **Full mode** is a per-owner choice, not a Marquee default. Xenia reads
  `<data>/xenia/xdg-data/config/<TitleID>.config.toml`; `[Content] license_mask = 1`
  there changes only that title. Xenia does not check ownership.
- **Pop-ups.** In full mode, Crazy Taxi and SEGA Bass Fishing ask to create save
  data in a Xenia pop-up, and the game gets no input while it is open. Controller
  buttons from the keyboard do nothing there: `ImGuiDrawer::UpdateGamepads`
  skips the keyboard's emulated pad (source, `e6c8c7f`). By hand: **Left, then
  Enter**, or click. `[UI] headless = true` in the same file makes Xenia take each
  pop-up's default button.
- **Bass Fishing** had been recorded as ignoring input. With full mode it reaches
  this pop-up when Start is held about 0.5 s (earlier checks used shorter
  presses). Whether trial mode would also pass with the longer press was not
  tested.

## Shader caches across emulators (reviewed 2026-11-29)

- **Already on:** RPCS3 (async recompiler with shader interpreter, PPU
  precompilation; all eight PS3 games have caches), Xenia (stored shaders, async
  compile), Eden (disk shader cache). NVIDIA's per-emulator disk caches were at
  most 171 MB, so no size limit was raised.
- **Dolphin, changed:** Marquee now sets `ShaderCompilationMode = 2` (hybrid
  ubershaders) and `WaitForShadersBeforeStarting = True` in `GFX.ini`. Checked
  with Metroid Prime: an uber-shader pipeline cache of 10 MB appeared and the
  title and intro drew correctly. Stutter was not measured.
- **KytyPS5 official:** `--shader-cache` is reloaded on a second launch (Guilty
  Gear 39 pipelines, TMNT 12). Its download has no precompile program.
- **shadPS4, not changed:** `Vulkan.pipeline_cache_enabled` is off by default
  and on for The Last of Us only. Measured on Gran Turismo Sport (2026-12-10,
  revision 11, 4-minute races with fps logging): cache off 45.4 fps and 88
  seconds with a frame over 50 ms; on, first launch 41.6 fps and 86; on, second
  launch with 2378 pipelines preloaded at boot (295 MB) 38.0 fps and 124. No
  gain: its hitches are not first-time shader compiles. It stays off; turning it
  on for other titles would need a measured benefit, which idle boots cannot
  show.

## PS5 games: KytyPS5 (2026-11-29)

- **Runner.** `kytyps5`, the PS5 default, pins the official `KytyPS5/KytyPS5`
  build `2026-11-26-61db2f8` by SHA-256 and uses the same sandboxed launcher as
  the Demon's Souls fork, with `--shader-cache` (off by default upstream). State
  is in `<data>/kytyps5/user/`. Demon's Souls keeps its title runner.
- **Input needed.** A decrypted game folder (`eboot.bin` beside
  `sce_sys/param.json`). Debug `.pkg` files unpack through Add
  ([packages](INTAKE.md#ps4-and-ps5-packages-2026-12-10)).
- **Debug packages.** The owner's TMNT package is a `FIH Debug` package with an
  unencrypted image (its high entropy is compression, not encryption). It was unpacked once with the third-party
  [PSVIETHOA FPKG Builder](https://github.com/thanhsondev/PSVIETHOA-FPKG-Builder)
  3.3.0 (`fpkg-cli pkg-info`, `pkg-extract`; SHA-256 checked), run with no network
  or home folder, the package read-only. It needs the standard all-zero passcode
  and no console keys. The tool has no repository licence and its release bundles
  Sony publishing tools, so Marquee never ships it. Since 2026-12-10 Add
  downloads its command-line program for this computer and runs it sandboxed
  (owner's request). Retail-encrypted
  packages are a different thing and are not handled.
- **Guilty Gear -Strive-** (PPSA02257 1.030): a zip holding a game folder,
  CRC-checked while unpacking (66,972,345,782 bytes). It reached the tutorial
  fight on the first try with the general runner ([result](../catalog/compat.json)).
  Its program files carry the `4F153D1D` signature, which the loader accepts.
- **PRAGMATA** (PPSA02530 1.200, required system software 12.70): unpacked from
  RAR (29 files, 89,928,438,571 bytes). Setup screens work; loading hangs, 4 of
  4 tries ([result](../catalog/compat.json)).
- The hang, its evidence and the next steps are in
  [PRAGMATA loading hang](#pragmata-loading-hang-solved-2026-12-03).
- **Check a dump before unpacking.** An owner's TEKKEN 8 zip (326 GB unpacked)
  had program files and data indexes behind long runs of zeros, with matching
  zip checksums on the files read in full, so it was made that way. Reading the
  first bytes of `eboot.bin` shows it. A second download of that zip
  (2026-11-30) was the same: `unzip` extracts `eboot.bin` and `libc.prx` as
  starting with zeros and its checksum test passes, so they were zeros when the
  zip was made (379 of 445 files begin with at least 4 KiB of zeros). The
  official emulator stops on the extracted copy with `elf is not valid:
  /game/eboot.bin`.
- **TMNT: Shredder's Revenge** (PPSA06732): gameplay in the first level, 60 fps by
  the window title ([result](../catalog/compat.json)). Its title screen drops back
  to the intro if nothing is pressed.

### PRAGMATA loading hang (solved 2026-12-03)

State: **solved 2026-12-03.** Official skips one of PRAGMATA's compute clears.
It takes the clear for a render-target metadata clear, because a stale metadata
registration sits on memory the game reuses. A one-hunk patch on official
`61db2f8` fixes it ([recipe](../catalog/source-builds/kytyps5-fixed/README.md)).
The way there is below, ending at
[the cause](#the-cause-a-swallowed-clear-2026-12-03). Until then, Marquee used
the whole [RE Engine pull request](#re-engine-pull-request-audit-2026-11-30) for
this title ([recipe](../catalog/source-builds/kyty-re-engine/README.md)). What
follows is about official source `61db2f8` (RTX 5090, 32-lane subgroups).

**Symptom.** Loading never finishes. The kernel logs `Xid 109 CTX SWITCH
TIMEOUT`: the card stops on submitted work. A guest thread then waits for memory
the card should have written (fault handler -> `BufferCache::ReadMemory` ->
`GuestGpu::SendCommandSync` -> command thread in `MasterSemaphore::Wait`), and
the audio thread spins.

**Established**

- Vulkan validation reports no error before the hang, and both stuck shaders
  pass `spirv-val`. Neither proves the translation right.
- One submission never finishes. With each task submitted alone it is compute
  shader `0x8556beb2a0abb67a` (576 x 1 x 1 groups of 64 guest threads; also with
  an empty cache). With that one skipped, `0xc9216bf2a1a89c28` hangs instead.
- Both are wave64, run here as 32 invocations with two guest lanes each. Each has
  one large outer loop (733 and 818 blocks) with 18 atomic
  compare-and-swaps, a nested loop of 323 and 408 blocks, 54 atomic adds, one
  control barrier and many subgroup `any`, ballot and shuffle operations. It
  looks like a work queue shared between groups (inference).
- With `KYTY_LOOP_GUARD=65536` there is no hang. Loops cut in the logged run,
  numbered as the guard prints them: `0x8556beb2a0abb67a` 0, 1;
  `0xc9216bf2a1a89c28` 1, 2; `0x8d78120c96c415f5` 1, 2; `0x44cfed09af6cedc2`
  9, 10. These loops run past the limit; whether they would end much later is not
  shown, and one invocation over the limit is enough to print a line.
- The guarded run without validation reached the first corridor; walking and the
  camera worked at about 10 fps. Walls had black patches. Neither the patches nor
  the frame rate has a known cause.
- A guard is not neutral: a queue worker that leaves early can leave other
  groups waiting for work it owned.

**Ruled out as the sole cause:** missing `Coherent` / `Volatile` on buffer access
(forced on; 48 volatile loads in the rebuilt shader), and zeros read from
unbacked pages (forced to all ones).

**Related work upstream** (read 2026-11-30, none tried here)

| Reference | What it says | Relation to this hang |
| --- | --- | --- |
| [PR 1495, RE Engine bringup](https://github.com/KytyPS5/KytyPS5/pull/1495) | Open, conflicts with `main`; 138 commits ahead of its base and 609 behind `main`; head `989c5dcf2e`. Names PRAGMATA as a target; its games not called fully playable are said to "get in game and run stably". PRAGMATA is not in its re-test list after rebasing. Windows build verified; Linux not mentioned | The first thing to try |
| [`9abcd7d8d6`](https://github.com/shadowbeat070/KytyPS5/commit/9abcd7d8d6) in it | A `glc` DWORDX2 store must be one 64-bit write: split writes tore a published {flag, value} pair and RE3 hung the card at boot | `61db2f8` has the one-piece load but not the store. Neither stuck shader uses the one-piece load (no `OpAtomicLoad`), so check their guest code for such stores before expecting much. Ported and built ([below](#re-engine-pull-request-audit-2026-11-30)), not run |
| [`5f1bf28551`](https://github.com/shadowbeat070/KytyPS5/commit/5f1bf28551) | Leaves compute loops after an unbacked-page read, except possible work queues; leaving a queue early strands idle groups | Explains why a guard can cause new trouble. Does not apply without rework |
| [`cf6e2e45c6`](https://github.com/shadowbeat070/KytyPS5/commit/cf6e2e45c6), [`d20d3cfb45`](https://github.com/shadowbeat070/KytyPS5/commit/d20d3cfb45) | An optional per-loop budget; whole guest mappings faulted in behind a missed pointer read | The first is the same workaround as ours; the second is untested here |
| [Issue 1072, Wukong](https://github.com/KytyPS5/KytyPS5/issues/1072) | Persistent-culling shaders never leave their loops. Suspects: queue counters or empty-slot markers not reset in order, how an atomic's returned value reaches the other lanes, progress between groups | Similar shape (shared queue, atomic claims). Same cause not shown |
| [PR 1918](https://github.com/KytyPS5/KytyPS5/pull/1918) | `EXEC` keeps bits for lanes the host never runs, so a loop waiting for `EXEC` to empty spins (Gran Turismo 7 vertex shaders) | Applies cleanly to `61db2f8`. Our groups are full 64-lane waves, so less likely |
| [PR 2567](https://github.com/KytyPS5/KytyPS5/pull/2567), [PR 1503](https://github.com/KytyPS5/KytyPS5/pull/1503), [PR 1570](https://github.com/KytyPS5/KytyPS5/pull/1570), [issue 1944](https://github.com/KytyPS5/KytyPS5/issues/1944) | Other wave64 on 32-lane faults | Shows this area is still incomplete |

**Could it affect other games?** Possibly: upstream has reports of loops or card
hangs in other titles (RE Engine, Wukong, Gran Turismo 7). None is shown to
share this cause. Guilty Gear and TMNT reached gameplay on the same build.

**Run results (2026-11-30, no guard, shader cache empty, saves backed up)**

| Build | Result |
| --- | --- |
| Official + the 64-bit store fix (`9abcd7d8d6`, ported) | Hung at the same point, `Xid 109`. That change alone is not the fix |
| Whole pull request + Linux fix | Title at 60 fps, intro, first corridor: walking and camera, about 13 fps there, no `Xid`; the screenshots show no black wall patches. `KYTY_CS_LOOP_BUDGET` (its optional guard) was unset. It logged two skipped draws |
| The installed recipe build through normal Play | Title screen, 55 fps, no `Xid` |

**Narrowing the fix (2026-11-30, second session)**

- The pull request's starting point `6aaa533296` also hangs (`Xid 109`), so the
  fix is among its 138 commits.
- **Its history cannot be bisected.** None of the 135 intermediate commits tried
  built; even the first one alone fails in `spirvEmitterImage.cpp`, as does the
  one before last. Only the head builds.
- The two stuck shaders' guest code is the same in both builds (the pull
  request's dumps carry an extra trailer after it, hence other hashes:
  `06f62a1e…` is `0x8556…`, `1bb11e8f…` is `0xc921…`). Their SPIR-V, old against
  head, both valid: the same 209 and 228 guest blocks and loop counts, and by
  per-block counts the same stores, atomics and barriers, with the same barrier
  scopes and semantics. Head is about 15% smaller: fewer conversions, 52 / 48
  fewer bit counts, 35 / 36 fewer `OpArrayLength` range checks (`89259875`).
- In `0xc921…` only, head adds one exit at guest offset `0x78`: if any lane has
  read an unbacked pointer page (`bda_miss`), leave (`5f1bf285`). `0x8556…`, the
  first to hang on the old build, gets no such exit.
- **Range checks ruled out:** head with its own checks restored
  (`robust_buffer_access2` forced off in `ShaderRecompiler.cpp`) still reached
  the title.

Since stores, atomics and barriers are unchanged in the first stuck shader, the
next suspects are what the renderer gives it (inference; counts do not prove the
data paths equal).

**Switch tests (2026-11-30): inconclusive.** Head was built with three
off-by-default switches
([patch](../catalog/source-builds/kyty-re-engine/narrowing-switches.patch)):
A = no buffer for memory behind a shader's pointers before it runs
(`875f4c84`, `54c7976b`), B = no whole-mapping load after a missed pointer read
(part of `d20d3cfb`), C = no `bda_miss` loop exit (`5f1bf285`). Single runs at
first suggested A was needed. **That was withdrawn:** repeats did not agree.

| Off | Runs |
| --- | --- |
| nothing | passed |
| A | 1 hung (`Xid 109`), 3 passed: with dispatches submitted one by one, with hang reporting added, and the same build as the hang again |
| A, B, C together | 1 hung |
| B and C | 1 hung |
| C | 1 passed |

So no switch is shown to be needed, or not needed. In the passing repeat with A
off, the title background had no Earth or Moon (one run): A may affect what is
drawn. **Any switch result needs several runs before it counts.**

**What has repeated**

- Plain official hangs every time it has been run, and with dispatches submitted
  one by one the hung one is `0x8556beb2a0abb67a` (576 x 1 x 1), alone.
- Official with a port of A and B
  ([patch](../catalog/source-builds/kyty-re-engine/official-port-attempt.patch):
  official's own 3-page version of A from `3acafb35` widened to 256 KiB and the
  committed run, pinning, whole-mapping loads) hung in 3 of 3 runs, and the
  third named the same lone `0x8556…`. The port does not touch that hang. It
  leaves out head's marking of card-written pages.
- Head with everything on reached the title in every run that reached loading.
- The pull request's base hung in both runs. Which dispatch it hung on is **not
  known**; it got further (full loading bar) than official does (a third).

**A lead not yet tested:** official's translation of `0x8556…` and head's have
the same atomics, barriers and pointer conversions, but official has 124 subgroup
ballots against 146, placed in different blocks. The pull request's base matched
head there. Official's history, unlike the pull request's, should build commit by
commit (not tried).

**Official history bisected (2026-11-30, evening).** Every compute dispatch
submitted alone, so a hang names one shader. "The job" is `0x8556beb2a0abb67a`.

| Step | Result |
| --- | --- |
| Pull request base `6aaa533296` | Hangs later, on `0xff6e1d1201612a7f` |
| First bisect, to `61db2f8` (609 commits) | First hang on the job: `6030fde67f` (6 November; memory with nothing behind it reads as all ones in shaders that intersect BVHs). Its parent `b6cc1fff27` ran the job 151 times, all finished, then hung on the first dispatch of `0x6746317e10b68fd1`; `c9216bf2…` had run 63 times |
| `61db2f8` with that line back to zero | Still hangs on the job |
| `61db2f8` with native ray tracing on | On (`ray_query_enabled=1`), 207 compute shaders checked, no loop converted; hangs on the job |
| Second bisect, the line undone at each step (323 commits) | `182161eb3e` good (job ran 158 times, hung on `0x6746…`), next commit `b9cb08d3` bad: it only adds an inner read-wait loop to `TrackingSpinLock` |
| `61db2f8` with both undone | Hung on the job in 3 of 3 runs that named a shader, after it had run 90, 112 and 115 times. A fourth run died in 12 s before the job ran and is not counted |

What this shows, and what it does not:

- The job is not broken from its first dispatch: with both undone it finished
  about 90 to 115 times before one dispatch hung.
- The second "culprit" changes only how a thread waits for a lock, and undoing
  it does not help on current code. Inference: the hang depends on timing or on
  what the card is given, so one run per commit can point at the wrong commit,
  as the earlier switch tests did. A third cause is not ruled out.
- Each bisect verdict was a single run.
- Undoing changes does not give a shared build. **More bisecting is not the
  recommended next step.**

**Next, if taken up again** (2026-11-30)

1. See whether the other PS5 games run on the working RE Engine build. If they
   do, it can be the one fixed base, at the price of official's newer commits.
   **Done 2026-12-02: no.** Guilty Gear runs at about 34 fps on it against 60
   on official (write tracking from its old base; see the
   [roadmap](ROADMAP.md)).
2. Otherwise find what the hanging dispatch waits for: compare its input buffers
   and queue counters between a dispatch that finishes and the one that hangs.

**Experiments on official `61db2f8` (2026-12-03).** One run each; each hung
with a graphics card timeout unless noted. Patches and official's SPIR-V of
both stuck shaders are in `<data>/research/pragmata/experiments-2026-12-03/`.

| Experiment | Idea | Result |
| --- | --- | --- |
| `KYTY_X_MARK_BDA`: before every pointer-using dispatch, every buffer is synced and marked GPU-written | Official marks memory GPU-written only for descriptor buffers, never for stores through pointers (head does, `MarkBdaStores`, from `875f4c84` / `076d7d22`), so a CPU write could re-upload a stale page over the queue's counters | Hung on `0x8556…`. Not the fix |
| `KYTY_X_SPV_DIR`: official's renderer with head's SPIR-V for `0x8556…` and `0xc921…` (same bindings, push constants and layouts; checked) | The translations differ (subgroup ballots: official 124 and 114, head 146 and 130) | Hung (shader not named). Translating these two shaders the way head does is not the fix |
| Pull request base `6aaa533296` with head's whole `src/graphics/shader/` (two small stubs) | Split the pull request by subsystem, since its commits do not build one by one | Crashed early in host code (null pointer); mixing the two halves does not run. Not answered |
| `KYTY_X_BACK_ALL`: every mapped range gets buffers before the next pointer dispatch, kept from garbage collection | A queue counter on a page with no buffer reads stale and loses its stores until the next fault pass, which cannot run while the card is stuck | Stalled at the first pointer dispatch (gigabytes at once); not answered |
| `KYTY_X_LOG_JOB`: before each run of the job, its pointer bases and how many of the 64 pages after each are mapped and have buffers | Is the job's memory backed? | One base (`0x233d800000`, later `0x233dc00000`, `0x233c400000`); only 4 pages mapped after it; official keeps 3 of 4 backed on every run, the 4th never faults in, so the job does not touch it |
| The [port](../catalog/source-builds/kyty-re-engine/official-port-attempt.patch) (A, B, pinning, committed run) **and** `KYTY_X_MARK_BDA` together, as head does | Residency and store marking may each be needed | 4 of 4 backed; hung on `0x8556…` alone after 79 good runs. Not the fix |
| `KYTY_X_CP_WRITE`: command-processor `WRITE_DATA` through a buffer-cache write in queue order (`08b4d552`) | A counter reset by the command processor could miss the GPU copy | Hung after 92 runs. Not the fix alone |
| `KYTY_X_NO_DRAIN`: a guest-thread fault on GPU-written memory releases the page at once instead of waiting for the card | At the hang a guest thread waits in `ReadMemory` for the card: a CPU/GPU deadlock if the job waits for that thread | Path used (39 reads, 1 write logged); hung after 109 runs. Not the cause |
| `KYTY_X_NO_FILL`: no buffer-fill shortcut; the game's own clear shaders run (`5155c3ee` fixed partial clears in head) | Counters not fully reset between runs | Hung after 112 runs. Not the cause |
| Head (`builds/switches`, nothing set), same day | Is the reference still good on the new driver? | Passed |

What this leaves: the fix sits in the pull request's renderer or memory code,
but none of the obvious single mechanisms explains it: not the translation of
the two shaders, not residency or store marking (alone or together), not
command-processor write order, not a CPU wait on the card, not the fill
shortcut. The pull request's base never hung on this job (it hangs later on
`0xff6e…`), and the official bisect pointed at unrelated commits: official's
own changes make a rare race likely. Adding pull-request pieces to official one
at a time does not converge. **Recommended next:** take pieces away from head,
which passes: revert one pull-request renderer commit at a time on head
(`076d7d22`, `3d93aea0`, `875f4c84`, `64bf0fa3`, `9a7d856d`, `256042b0`, ...),
build, run `test2.sh` two or three times, and stop at the first revert that
makes head hang. About 20 minutes per run; suited to an unattended script like
`bisect-step.sh`. Logs (`MARQUEE_KYTY_PRINTF=Console`): official logged 795
pointer reads of pages without a buffer in one run.

**Revert survey on head (2026-12-03).** `revert-survey.sh` and
`patch-survey.sh` (in `~/.cache/marquee-builds/pragmata-bisect/`): for each
commit, build head with that one commit undone and run PRAGMATA to the title up
to four times. A graphics card timeout would mark the commit as needed. Several
of the pull request's commits do not compile on their own (the parent of
`0dbc2e8a` is one), so a plain `git revert` of a later commit can leave broken
code. Those were undone by hand (`rv-<commit>-manual.diff`).

| Commit undone on head | How | Result |
| --- | --- | --- |
| `54c7976b` keep the mapping behind a pointer store resident | `git revert` | Title 2 of 2. Not needed |
| `df43b38d` run GPU and present threads ahead of guest threads | `git revert` | Title 2 of 2. Not needed |
| `c9172b8c` spin short guest sleeps | `git revert` | Title 2 of 2. Not needed |
| `36a931d8` umtx, stop aborting on guest misuse | `git revert` | Title 2 of 2. Not needed |
| `88473ef6` serve a guest fault from an in-flight write-back | by hand: `PendingHotWriteBackTick` returns 0 | Title 2 of 2. Not needed |
| `0dbc2e8a` age cached buffers by presented frames | by hand: back to the old cleanup timing, which counted cleanup runs | Title 2 of 2. Not needed |
| `64bf0fa3` merge queued submissions into one Vulkan submit | by hand: flush every finished submission | Title 2 of 2. Not needed |

None of the seven is needed on its own. The remaining candidates are the big
commits that do not revert at all (`076d7d22`, `3d93aea0`, `875f4c84`,
`9a7d856d`, `256042b0`, ...). Undoing those needs an on/off switch inside head
for each mechanism, then the same survey.

**What the job is (guest code read, 2026-12-03).** `0x8556…` disassembles
cleanly as `gfx1013` (`llvm-mc` in the build image). It is a persistent-thread
work queue:

- **Claim buffer** (V# at user data `0x40`+`0x10`): offset 4 holds the item
  count, read once; offset 8 is a claim counter, advanced by atomic add.
- **Queue buffer** (V# at `0x40`):
  - a ring of 512 four-byte slots at 0–2047, where 0 means empty
  - item count at 2048, active workers at 2052, pop index at 2056 and push
    index at 2060
- **Push:** compare-swap a slot from 0 to the item, then add to the count.
- **Termination:** a wave leaves when the count and the active workers are both
  0.

The ring and the counters fit in one page, so unbacked pages after the base
cannot touch the queue. The queue is self-cleaning: a finished run leaves the
ring and the counters at zero. All counters are reached only through atomics.
The translation keeps those atomics, at device scope, in official and head
alike. Inference: a run can only hang if it is given memory it did not write
itself, either corrupt queue bytes or stale input items that make the traversal
loop or explode. It hangs at random, about once in a hundred runs. That points
at a timing race in how guest memory reaches the card, not at the shader. Two
pull-request commits fix such races and are **not in official**:

- `5c5beb37` holds staging-ring reservations until their consumer is
  recorded. Official charges a reservation to the command buffer open when the
  CPU wrote it. If that buffer is submitted before the consumer is recorded,
  the ring can reuse the space before the card reads it. Official's
  `b264ef67` sends more CPU-written data through the ring.
- `59003fa9` re-applies the write watch after a guest `mprotect`. Without it,
  the host stops seeing CPU writes to those pages. Its message says RE Engine
  games protect GPU ranges hundreds of times a run.

**Both were tested 2026-12-03, and neither is the fix.** The ports are
`port-stream-hold.diff` and `port-reprotect.diff` in the working folder. The
pull request's versions do not compile on their own, so `RestrictToWatch` was
completed by hand. The re-protect also runs after the memory-state lock is
released, because inside it it would deadlock. Each fix has a run-time off
switch (`KYTY_X_NO_HOLD`, `KYTY_X_NO_REPROTECT`).

| Build | Runs |
| --- | --- |
| Official + `5c5beb37` | 3 of 3 hung (`Xid`) |
| Official + `5c5beb37` + `59003fa9` | 3 of 3 hung (`Xid`) |

Also checked in official's code, and found sound:
- Buffer merges unregister the old buffers (zeroing their page-table entries)
  before they register the new one.
- `CopyFrom` waits on all earlier commands.
- Pointer stores count as storage writes, so the post-dispatch barrier is
  recorded.

**Next: job snapshot** (`snap.py`, build `snap`, switch `KYTY_X_SNAP`). Before
every run of the job, the card copies the four pages behind its base and their
pointer page-table entries into host memory. When a tick hangs, the last six
copies are printed, each with the device address the CPU expected. It answers
two questions. Did the hung run start from a clean queue (counters 0, ring
empty)? And did its page table point at the buffer the cache thinks owns the
page?

**Snapshot result (2026-12-03): the hung run starts on a dirty queue.**
- The four pages behind the pointer base hold the job's input. In the hung run
  they are byte-identical to the 99 good runs before it, and the page table is
  right.
- The queue is the 0x810-byte descriptor buffer (512 slots and 4 counters).

| Run | Queue address | Queue at dispatch |
| --- | --- | --- |
| 81–85 (good) | `0x2000990000` | all zero |
| 86 (hung) | `0x20008c0000` | 516 nonzero words; counters `6d9aad64 6da6b366 6d9aa960 6d96a55e` |

The game takes the queue from a transient allocator and clears it just before
the job. In the hung run the allocator had moved it onto memory that held other
data; the values look like packed colour, so probably a render target. The
clear never reached the bytes the job read, and the active-worker count of
about 1.8 billion never drains.

First suspect, wrong: `SynchronizeBufferFromImage` copying stale image bytes
over the buffer (fixed in the pull request by `8e04ef50`). The traces showed no
image→buffer copy on the queue.

#### The cause: a swallowed clear (2026-12-03)

Traced builds (`snap.py` to `snap5.py`, `metarun.py` in the working folder)
logged every write path that touches the queue's placements for a whole run.
These paths were dispatch writes, image GPU writes, image→buffer copies, buffer
creation, uploads, fills, command-processor writes, DMA copies and image
write-backs.

- The queue lives inside render-target memory. A 32 MB colour target at
  `0x2000800000` covers every placement seen, and the queue's host buffer is one
  large buffer from `0x2000800000`. Other compute work (`873701a7…`, 2 MB at
  `0x2000800000`) writes that memory legitimately between frames.
- Before every good run, the clear shader `db8fe7867eaef1bc` writes the queue's
  0x810 bytes, then the job runs. Before the hung run, no clear of the new
  placement reached any write path.
- `RenderExecutor::TryConsumeComputeMetaClear` swallowed it. If a written
  buffer of a dispatch starts at an address in the texture cache's metadata
  registry (`m_surface_metas`), official records a metadata clear and skips the
  dispatch. Registry entries leave only when memory is unmapped, so a stale one
  stays on memory the game later reuses. Logged just before a hang:
  `meta-clear consumed cs=db8fe7867eaef1bc base 20008c0000`, the queue's
  placement in that run.

| Build | Runs |
| --- | --- |
| Official + trace, metadata shortcut as is | hung |
| Same build, `KYTY_X_META_RUN` (record the clear, still run the shader) | 3 of 3 reached the title; the shortcut matched 10–20 times per run |

**Fix:** [`kytyps5-fixed`](../catalog/source-builds/kytyps5-fixed/README.md).
It keeps the bookkeeping and always runs the shader, as the console does. The
pull request's `8cacf9e9` narrows the same shortcut (one store, no images,
inside the metadata range). That is why the pull request's head never hung, and
why no single revert or port found it: the earlier surveys never touched this
function. It can still skip a clear that covers a whole metadata slice, so the
fix does not consume the dispatch at all.

Why the earlier leads misled:
- Official's bisect landed on `6030fde67f`, which changes timing.
- Head's other memory changes are real but unrelated.
- The rare hang comes from where the game's allocator puts the queue, not from
  a race between threads.

Hang reporting for either source: `hangNotes.h` and `masterSemaphore.cpp` from
the [hang-hunting patch](../catalog/source-builds/kytyps5-debug/README.md), plus
a note and an optional `Flush()` at both dispatch sites (`report.py` among the
test tools; the shader's hash field is `stage.module->info.shader_hash` in
official and `stage.program->shader_hash` in the pull request).

**Test tools** (copies in `<data>/research/pragmata/bisect-tools/`, working
folder `~/.cache/marquee-builds/pragmata-bisect/` with a full clone):
`test.sh <build>` runs a build in `builds/<name>/` through setup with an empty
PRAGMATA shader cache and prints PASS (title matched a reference image), FAIL
(`Xid`, or no title in time) or UNSURE (stuck in setup); about 4 to 8 minutes. The
setup keys are timed: shader dumping slows the game too much for them, so dump
runs were driven by hand. The launcher's `MARQUEE_PRAGMATA_BUILD` picks the
build for one run and leaves the installed one alone. The compared shaders are
in `<data>/research/pragmata/compare/` (game data: do not commit).

**Reproduce.** Build as in the
[debug patch notes](../catalog/source-builds/kytyps5-debug/README.md), then
`DEBUG_ENV=KYTY_LOOP_GUARD=65536 catalog/source-builds/kytyps5-debug/swap-runner.sh on`,
run `scripts/play-check.sh <PRAGMATA edition> --drive`, and
`swap-runner.sh off` afterwards. Before a run that must compile shaders again,
move `PPSA02530*` out of `<data>/kytyps5/user/_PipelineCache`; delete what the
experiment wrote and put them back.

**Evidence kept on the owner's PC** in `<data>/research/pragmata/`: both stuck
shaders (guest code `a.gcn` = `0x8556...`, `c.gcn` = `0xc921...`, with SPIR-V and
disassembly), `loops.py`, game and check logs, thread stacks, two gameplay
screenshots, the run scripts (they contain old temporary paths) and the upstream
patches. The shaders are game data: do not commit or attach them.

**Reporting upstream.** Worth doing, preferably after step 1 so the report says
whether PR 1495 helps. KytyPS5's README requires that issue and pull request text
come **from a person, not an AI agent**, with AI help in submitted code
disclosed: the owner writes it. It asks to search first (issue 292 is
PRAGMATA's, an older Windows result) and to use the Game Emulation Status Report
template with the complete log. Take the log from the official build, and read it
for personal paths first (the hang log checked here had none). Facts for the
report: the build, GPU, `Xid 109`, the two shader hashes, the ruled-out causes
and what the loop guard showed. For PR 1495's author, a comment there is the
shortest route.

### RE Engine pull request audit (2026-11-30)

[PR 1495](https://github.com/KytyPS5/KytyPS5/pull/1495), head `989c5dcf2e`, base
`6aaa533296`, against official `61db2f8`. Read and built; the runs are in the
[investigation](#pragmata-loading-hang-solved-2026-12-03).

| Measure | Result |
| --- | --- |
| Size | 138 commits, about 48,500 added lines in 190 files; 609 official commits since its base |
| Merging it into `61db2f8` | Conflicts (about 100 files reported) |
| Each commit cherry-picked alone | 13 merge without a text conflict, 125 conflict (some only because they build on earlier ones) |
| Already official | No commit subject appears in `main`; whether `main` fixed the same things another way was not checked per change |
| Safety | A pattern search of added non-test lines found no network or process-launch calls; the build script adds shader compilation and tests; no new libraries. Not a security review |
| Linux build, whole PR | Builds with a [two-line fix](../catalog/source-builds/kyty-re-engine/linux.patch): a missing `<mutex>` include and two library names |
| Linux build, official + `9abcd7d8d6` | Git merged it without conflict but the result **did not compile** (three lines of the old loop left behind). Built after porting by hand; PRAGMATA still hung (the patch is in history, commit `abd7cba`) |

So "merges cleanly" means only that the text does; of the 13, only
`9abcd7d8d6` was compiled.

**What this PC could gain** (from commit messages; none measured here)

| Group | Changes | For whom | How to get it |
| --- | --- | --- | --- |
| The PRAGMATA hang | The whole PR names the game; `9abcd7d8`, `5f1bf285`, `d20d3cfb`, `cf6e2e45` (`KYTY_CS_LOOP_BUDGET`) | PRAGMATA, perhaps other RE Engine games | The two local builds |
| Small, merge alone | `c05b5d3b` ATRAC9 S32 output at full scale; `267b7fc6` null buffer zeroed; `16d8d312` float stores to 10/11-bit buffers; `86805f37` mesh shader clip/cull/viewport; `b37f735e` an operand modifier check; `14f74204` `--render-width` / `--render-height` | Any title that hits that fault. The render size might raise frame rates if a game honours it (untested) | Port one when a symptom matches |
| Stutter and speed | `5c2b4a67` pipeline libraries, `33c62a7e` simpler SPIR-V (Onimusha's worst driver stall of up to 15 s halved), `b975d26a` structurizer cache, `f22433bd` fewer barriers, `64bf0fa3` merged submits, several memo caches | Possibly every PS5 title | Conflict: in practice only with the whole PR |
| Sound and saves | `3ec3f8ea`, `8356c7af` audio pacing (crackle in RE9 and Until Dawn); ambisonic and surround folding; `a352eeab`, `86078984` save search and picking (RE7, RE4) | Those games and others using the same calls | Conflict: whole PR |
| Stability | Skips an unusable shader or an oversized dispatch instead of stopping; fatal errors force an exit; `umtx` | General | Conflict: whole PR |

**Not covered by this:** Demon's Souls runs on another fork, so none of this
reaches it without porting. TEKKEN 8 and the PS4 Gran Turismo Sport are not
targets.

**Outcome.** The general runner stays official: the PR lacks 609 newer official
commits, is unmerged, and its author reports a Windows build with Intel and
NVIDIA hardware. It is installed for `PPSA02530` only, picked by the launcher.
Watch for upstream merging it in parts.

## Gran Turismo Sport (PS4, 2026-11-30)

**Speed, 2026-12-13 (revision 15).** Update 1.69 races at full speed. It had
started 63 job threads and raced at about 40% of real time, which replaces the
slow-race note of 2026-12-10. Cause, the car thumbnail that needed a pause and
the measurements: [recipe notes](../catalog/source-builds/shadps4/README.md).

**Installation (2026-12-10).** Base 1.00 and update 1.69 both reach an Arcade race
on `shadps4-ngs2`. 1.69 is installed at `imported-roms/ps4/CUSA02168-UPDATE`
and is chosen from the game's page. shadPS4's Linux report still says the game
does not start. The race-speed fix is recorded above. Still open: a green
wash in the outdoor colour preview, Campaign, a controller, and sound the
owner has heard.

CUSA02168 (Europe). The owner's base and update RARs each hold one fake-signed
PKG. Base 1.00: ShadPKG. Update 1.69: the patched LibOrbisPkg for its files,
ShadPKG (which then crashes) for its `sce_sys`. Both ran in a sandbox without
network. Use the real `sce_sys/param.sfo`: `app_param.sfo` has `SYSTEM_VER=0`,
which hangs a save search (the fork's notes).

**Files kept (cleanup 2026-12-03, owner's choice):**
- The base 1.00 game in the library: `imported-roms/ps4/CUSA02168`. The
  staging link `.staging/gtsport/game-base/CUSA02168` points to it.
- Update 1.69 only as its PKG in the downloads folder (deleted again by
  2026-12-06; the owner re-downloads it). To test it: unpack the update PKG with
  the patched LibOrbisPkg into
  `~/Games/Marquee/library/imported-roms/ps4/CUSA02168-UPDATE`, take its
  `sce_sys` (real `param.sfo`) from ShadPKG, and leave the base folder
  `CUSA02168` as it is. shadPS4 overlays the `-UPDATE` sibling on the base at
  run time (`src/core/file_sys/fs.cpp`), and the library scan skips it. Boot
  check: 1.69 stopped 8 s in on a null `__not__` in `ProductBootScreen.ad:99`.

  **Done 2026-12-06:** RAR to PKG with `marquee_media::archive` (57.6 GB PKG, a
  few seconds), `pkg_extract` in bubblewrap with the patched LibOrbisPkg (5 min,
  55 GB under `uroot`), `sce_sys` from ShadPKG (it segfaults after writing it).
  The result sits in `~/Games/Marquee/.staging/gtsport/update-1.69-unpacked`,
  outside the library, because with a `CUSA02168-UPDATE` folder next to the base
  every launch runs 1.69. On revision 6 the log says `App Version: 01.69`; the
  boot gets to `onBootSequenceDone`, then the same script error, then a null
  read at `0x5e21d7`. 1.69 adds a profanity filter whose dictionary
  (`/app0/DefaultDictionaries/ProfanityDictionary_en-GB.bin`) is in neither
  package, a `grim3` cache and an `eos.dat`; the game's scripts sit inside the
  `.vol` files, so the nil value could not be read.

  **Solved 2026-12-10 (shadPS4 revision 13).** The compiled boot script
  (`PROJECTS/GT7SP/BOOT/BOOT.ADC`, unpacked with
  [GTToolsSharp](https://github.com/Nenkai/GTToolsSharp) and disassembled with the
  `GTAdhocToolchain.Disasm` library) shows a timing bug in the game:
  `ProductBootScreen.onInitialize` registers for `BootSequenceDone` three lines
  before it sets `sMoveOn`, which the handler waits on; if loading has finished,
  the handler runs at once and reads nil. [`marquee-gt169.patch`](../catalog/source-builds/shadps4/marquee-gt169.patch)
  holds loading back 10 s. Car thumbnails and previews came out blank (and the
  game asserts the thumbnail's PNG is over 10 KB) until
  `readback_linear_images_enabled` was turned on for the title (revision 14;
  an existing `custom_configs/CUSA02168.json` needs the line added). With both, in a throwaway profile: first-time setup,
  the first car, the main menu with Campaign, an Arcade single race at Northern
  Isle driven. The outdoor colour preview in the dealership washes out green. Pop-ups of the emulator itself
  need a mouse click. Installed 2026-12-10 as
  `imported-roms/ps4/CUSA02168-UPDATE`.

  **Choosing a version.** A PS4 game with an update folder has a version menu on
  its page (`marquee runners version <edition> update|base`); the original starts
  with shadPS4's `--ignore-game-patch`. Each version keeps its own saves
  (`shadps4/versions/<title>/` in Marquee's data folder holds the one not in
  use). The update's first start copies the original's saves; the original never
  gets the update's.

The RARs, the base PKG, and the staging copies of the base and the unpacked
update were deleted. All of them were re-downloadable or duplicates.

Test runs used their own profile (`HOME` and XDG folders), a hidden gamescope
display and silent audio, on an RTX 5090.

| Build | Result |
| --- | --- |
| Released pre-release `8317cf4`, update 1.69 | Crash 8 s in: the game's boot script reports `invalid operand ((nil)) to unary operator __not__` (`ProductBootScreen.ad:99`), then a null read. It had already written a save, which 1.00 refuses as newer. Not investigated further |
| Same, base 1.00 | Notice, display setup at 60 fps; assert `data_format=53` (FMask) when leaving it |
| + shader permutation fix | Intro and main menu in full 3D; assert `data_format=57 and num_format=12` in the menu |
| + blank texture for formats without a Vulkan format | Arcade, Single Race, track, car and a race: driven to 77 mph, HUD, timer, mirror, 22–34 fps in the race, 60 in menus |

- **Offline:** the game says that only Arcade Mode can be played without its
  servers, which are shut down, and that it does not progress. Display and
  control settings were remembered between runs.
- **Confirm is Cross** (`N` with shadPS4's keys). R2 accelerates (`O`), L2
  brakes (`E`), the left stick steers (`A`, `D`).
- **Precise readbacks** (`readbacks_mode` 2) fixed wrong letters in menu text
  ("Kfoto" for "Kyoto"); some can still appear. Rechecked on revision 11
  (2026-12-10): with mode 1 the game closed itself before a race, with mode 0
  cars drew with black patches, so mode 2 stays.
- **What limits race speed (2026-12-10, revision 11):** no thread is saturated
  (`GpuComm` 47% of a core, the game's six job threads about 25% each). Of 40
  gdb samples of `GpuComm`, 12 were in `BufferCache::SynchronizeMemory`: 8
  waiting for the memory tracker's region lock (which the page-fault handler
  takes when game threads write watched memory) and 4 in `mprotect` re-arming
  page watches; 10 waited in `poll` on the driver. The shader pipeline cache does
  not help ([shader caches](#shader-caches-across-emulators-reviewed-2026-11-29)).
  Faster races would need shadPS4's memory tracking reworked (upstream).
- **Races are in right colours since revision 6 (2026-12-05)**; the faults
  that kept the fix back were two texture cache bugs (see below and the
  [recipe notes](../catalog/source-builds/shadps4/README.md#red-races-fixed-and-why-the-card-faulted-revision-6-2026-12-05)).
- **Open:** the green wash in the outdoor colour preview; Campaign; sound
  the owner has heard; a controller; a finished race. Revision 14 renders the showroom, dealership
  and car previews. The earlier "3D car is missing" note applied before that.

### The red tint (RenderDoc, 2026-11-30)

A frame captured on the starting grid shows the 3D scene in right colours. The
composite draw then adds a glare texture that is red only (R 5 to 5.75, G 0).
Its blur chain starts at a 480 x 270 texture that is one flat value, every word
`0x3C003C00`: two half-float 1.0s. Read as R11G11B10 that is (2.0, 0, 0.006).

The game draws into a 960 x 540 target with 8 mip levels at one address and reads
its top-left corner back as 480 x 270, 240 x 135 and smaller. shadPS4 can serve
such a read as a crop of the larger image
([PR 4953](https://github.com/shadps4-emu/shadPS4/pull/4953)), but only when
that image has one level, so each read became a new image filled from stale guest
memory.

[`glare-attempt.patch`](../catalog/source-builds/shadps4/glare-attempt.patch)
(not applied) lets a mipmapped image be the source, gives each crop one level and
does not refresh such a source from guest memory. With it, races have right
colours: one run drove to 84 mph at 31 to 49 fps.

It is not shipped because the card then often faults: `Xid 31`, `FAULT_PDE`,
copy engine, virtual read, then `Device lost`, in the menus 2 to 7 minutes in.

| Run | Source refresh | `readbacks_mode` | Result |
| --- | --- | --- | --- |
| Two runs, one with validation | yes | 2 | `Xid 31` both |
| With crop logging | yes | 2 | `Xid 31` |
| | no | 2 | `Xid 31` |
| | no | 0 | Raced, no fault |
| From Play (profile without the setting) | no | 0 | `Xid 31` |
| | yes | 1, then 0 | No fault; stalled on the starting grid both times |

- The faults name `0x3_2B440000` or nearby. It is not in shadPS4's 4 GB guest
  memory buffer (device address `0xDD_FDEE0000` in a logged run, which stayed
  black, probably from a test save damaged by killing hung runs, and did not
  fault).
- Validation reports nothing about the crops, and no image with crops was freed.
- No `Xid` was seen in the day's earlier runs without the change.
- **Found 2026-12-05:** `0x3_2B400000` is the end of a 4 GiB staging buffer
  made for a texture descriptor read from garbage (3.7 GB at `0x28600`); the
  upload's copy read past it. A second bug, a size wrapping to 0 for the 16384²
  shadow map, leaked 512 MiB images until the PC froze. Both are fixed in
  `marquee-memory-safety.patch` (revision 6), which also ships the glare fix.

To capture again: Fedora's `renderdoc` package unpacked without installing, its
implicit layer through `VK_ADD_IMPLICIT_LAYER_PATH` and
`ENABLE_VULKAN_RENDERDOC_CAPTURE=1`, `ENABLE_GAMESCOPE_WSI=0`,
`renderdoc_enabled` in the profile, then F12. `qrenderdoc --python` replays it
with `QT_QPA_PLATFORM=offscreen`; turn analytics and update checks off in its
`UI.config` first, or it waits on a dialog nobody sees.

## Demon's Souls (PS5): KytyPS5 fork (2026-11-29)

- **Game.** `sce_sys/param.json` beside `eboot.bin` makes a folder a `ps5` library
  game; the scanner does not walk inside it (223,257 files). The owner's copy is
  PPSA01342 1.005, unpacked to `~/Games/Marquee/library/ps5/` (87,221,552,511
  bytes, matching the archive listing).
- **Runner.** `catalog/emulators/kyty-demons-souls.json` pins
  `chenxiao07/KytyPS5` v20261121 by SHA-256. It is a third-party fork tuned for
  this game (it names PPSA01341). The launcher
  (`catalog/launchers/kyty-demons-souls.sh`) uses the package's own `run_ds.sh`
  settings inside the same sandbox as The Order: no network or home folder, game
  read-only, one-way sound. Saves, shader cache and logs are in
  `<data>/kyty-demons-souls/user/`. Game controllers are passed in through
  `/dev/input` (untested). Tested with a stand-in program: isolation, saves,
  private audio. With the emulator through Marquee Play: 60 fps at the menus,
  through setup into the opening movie, sound recorded.
- **Keyboard.** J Cross, L Circle, K Square, I Triangle, WASD move, T F G H
  camera, Q/E L1/R1, Enter Options, arrows D-pad, F7 mouse camera, F8 frame rate,
  F11 fullscreen. Space pauses the emulator. No L2/R2 on the keyboard.
- **Keyboard layout.** The fork matches SDL key codes (the letter typed), not key
  positions (`hostInput.cpp`, `DefaultKeyboardButton`), so under a Russian layout
  only arrows and Enter worked (reproduced 2026-11-29). Marquee's
  [patched build](../catalog/source-builds/kyty-demons-souls/README.md) binds such
  keys by their place. Installed after a hidden check: physical J opens and L
  closes Settings under `ru`, and J opens it under `us`.
- **Known upstream limits** (its README): occasional crashes, graphics card hangs
  on some PCs, no reverb or direction for 3D sound, stutter while new shaders
  compile (`kyty_shader_precompile` can do them ahead, hours the first time).
  DLSS needs a bridge built on this PC (`get-dlss-linux.sh`), not done.

### Performance (measured 2026-11-29, RTX 5090, 9950X3D, unpatched fork)

- Steady scenes sit at the 60 fps cap (median 61, graphics card about 50% busy,
  about 40 C). Stutter is short dips, about 1 second in 8 below 45 fps. In one
  minute's slow seconds there was almost no shader cache growth, disk reading or
  page faulting; in some the graphics card was nearly idle, so it was waiting on
  the processor side. A 10 s stretch with no frames was also seen (cause unknown;
  it may have been a pause).
- **Render priority never worked here:** the fork raises its render thread with
  `setpriority(-10)` against its own 35-50 ms area-loading frames, which Linux
  refuses at `RLIMIT_NICE` 0. The launcher lowers the game's `BPE JobWorker`
  threads to nice 5 instead. Done by hand mid-session: 2 slow seconds of 60,
  against 7 and 6 of about 50 before. One short run, scene not controlled: not
  proof.
- **Launcher copies.** Marquee wrote a bundled launcher only at install, so the
  priority change, `options.env`, frame recording and the patched build never
  reached the installed copy: the owner's later sessions ran without them. Found
  and fixed 2026-11-29: runner sync now rewrites an installed launcher that
  differs from the running build's. A hidden run then showed 13 job threads at
  nice 5 and recorded frame times.
- **Shader precompile.** The owner still saw drops from 60 to 29 fps with the
  "compiling shaders" message. The full precompile runs in a sandbox
  ([precompile.sh](../catalog/source-builds/kyty-demons-souls/README.md#shader-precompile)),
  18 minutes and 3.6 GB on this PC. **The first run was unusable:** that sandbox
  had no display, NVIDIA's driver then reports another `pipelineCacheUUID`, and
  the game silently ignored the cache (no `Static pipeline binaries:` line in its
  log). With the display and its login file passed in, the cache header matches
  the one the game writes. The second run logs `Static pipeline binaries: 44479
  pipelines, 69923 binaries, 3565 MiB`, and the shader prefetch finds its inputs.
- **After it** (hidden run from the owner's save, one short walk in the Outpost
  Passage): in the 50 s windows covering the walk, 99% of frames within 17.1 ms,
  5 to 13 frames over 25 ms, 3 to 6 over 50 ms, worst about 100 ms. There is no
  frame-time record of the same route before, and the owner's stuttering spots
  were not visited. Check the log line after a driver or program change.
- **Owner session after it** (about 3 minutes, 11,345 frames): "100% better",
  some drops left. Median 16.7 ms, 99% within 17.1 ms, 24 frames over 50 ms, 8
  over 100 ms (several in the first 10 s). The two long freezes later on, 2.1 s
  and 1.0 s, are logged as `compile=2082` and `compile=1002` of the frame. The
  waited-for `CreateComputePipeline` lines before them add up to 2011 and 979 ms:
  compute pipelines missing from the store, built while the frame waited. (The
  run also logs 367 pipelines not in the store beside 3,308 taken from it.) The
  precompile covers specializations from the release's hints, recorded play on
  this PC and the game's files; this session's recordings are newer than the
  run, so running it again should cover what was met (not tried). An earlier
  note here blamed table-mode pipelines as never precompiled, from one source
  comment; the code does precompile them for recorded specializations. Open
  hypothesis: the background `table` compiles slow the waited ones, as the fork
  says NVIDIA compiles big compute shaders nearly one at a time per process.
  Also logged: new played pipelines are no longer kept as binaries ("the driver
  compresses binaries with its dictionary"). Whether the same places stay smooth is
  not checked. A second precompile, with this session's recordings, took 2.5
  minutes and raised the store from 44,479 to 44,533 pipelines (the first copy
  of the cache is kept beside the session records). `KYTY_HITCH_LOG_MS=40` is set
  in the owner's `options.env` from 2026-11-29. Neither effect is measured yet.
  Most other 50-80 ms drops have no logged cause. Session records
  are kept in `<data>/kyty-demons-souls/records/`.
- **Saving, not yet checked:** USR-DATA files are still from 17:19 on
  2026-11-29. The owner had not reached a point where the game saves, found no
  way to quit from inside the game, and closed the window (Super/Alt+F4). No save
  error is logged, so this is not evidence of a fault; a later save and reload
  is still unchecked.
- **Not yet tried:** `KYTY_SPECULATE=4` (parallel command translation, the fork's
  experimental option); `KYTY_UFFD_WP=1`.
- **Tools:** `<state>/options.env` takes `KYTY_NAME=value` lines. While
  `<state>/record-frames` exists, frame times go to `<state>/flips/` (on for the
  owner from 2026-11-29). PS5 launch output is kept in `<data>/logs/launch/`.

