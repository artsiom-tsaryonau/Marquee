# Tools and launcher UI

Current shortcut features were implemented 2026-10-20. Direction updated 2026-10-21: [direct store integration](STORE_INTEGRATION.md) is the main workflow; Lutris/Heroic shortcuts are optional legacy tools. Opening their windows is not store-account integration.

The target normal flow detects and manages Steam/Legendary/gogdl/umu/Proton dependencies from Marquee. Users should not need this executable/argument editor to connect stores or play a supported game. The editor remains an advanced escape hatch. Open **Tools** from the sidebar or Library header. Store/launcher marks and source references are documented [below](#launcher-and-store-marks).

## Windows games without Lutris (2026-11-28)

Marquee runs Windows games itself: a pinned umu-launcher and its own copies of
Proton builds under `<data>/windows/`, one `games/<slug>.mqwin` file per game,
and the game's existing prefix (saves live there).

    marquee windows add <program.exe> --name "Name" [--prefix <dir>] [--proton <build>]
    marquee windows run <game.mqwin> winecfg        # or winetricks <verbs>, or an installer
    marquee windows import-lutris [--dry-run]       # one-time takeover; reads Lutris only

**New downloads are found automatically** in watched folders:

    marquee windows watch <download folder> [--off]
    marquee windows discover [--dry-run]

The app checks at startup and every two minutes, and so does every full rescan. A
Linux Ren'Py game stays native. Otherwise the program is the one executable left
after installers, crash reporters and 32-bit twins, or the one whose name matches
the engine's data (`<name>_Data`, `<name>.pck`). Unclear folders are only
reported. Downloads share one Wine prefix, so a newer version of a game finds its
saves. A folder changed in the last minute waits, and a game removed from the
library is not added again. Archives are not unpacked. Code:
`crates/core/src/downloads.rs`.

**On Windows** (2026-12-27) a watched folder holds installed games, one folder per game.
They are listed where they are and nothing is started, copied or changed. A game is named
after its folder; several games in one folder are listed separately. The program is the
one named like the folder, or the largest, leaving out patchers, settings, runtimes and
launchers. A folder with only a setup program is not listed. When the program is not
there, the game stays in the library with a note to connect its disk. **Play** starts the
program from its own folder. A game that asks for administrator rights is not started.
Checked with two folders on a USB disk (88 programs in 0.9 seconds) and with a small test
program for Play and End; the games themselves were not started.

**Add one game or installer** (2026-12-27, Windows) takes one folder outside the watched
ones. A game is added as above. When only an installer or a disc image is there, or the
folder is kept in one named `installers`, the game is listed as **Not installed** with the folder and the disk, and nothing is started or
unpacked. It has no Play button until the installed game is found, and then the same entry
becomes playable. An installer of a game that is installed already is not listed. Paired
computers are told that only the installer is there. Whether an archive is complete is not
checked. Code: `crates/core/src/game_folders.rs`.

**Before uninstalling Lutris:** keep `~/Games/` (the prefixes, including
`umu/umu-default`) and `~/.local/share/umu/` (umu's Steam runtime). Marquee does
not offer Lutris's online install scripts, a settings editor, or Epic/GOG sign-in;
Epic and EA run as their own launchers. Steam games stay in Steam. umu may
download or update its Steam runtime. Verified: Notepad through the whole chain in
a test library; one imported Unity game on the real desktop with `marquee launch`
(Direct3D 12 on the GPU, sound, existing save folder kept, no Lutris process,
nothing left after stop). A requested stop used to be recorded as a failure; the
launcher now exits 0 for it. The other imported games are untested.

**No console window:** Marquee starts games with no terminal, for Windows games
and for Ren'Py's `.sh` scripts alike (checked on the desktop with one of each).
What the last launch printed is kept in `<data>/logs/launch/<edition>.log`; a
failed start shows its last line and that path (2026-11-29).

**In the app (2026-11-29):** Settings → Library locations → Windows and Ren'Py
games watches download folders, checks them on demand, lists folders whose program
is unclear and adds one program with a chosen Proton build. Not in the app yet:
`winecfg` and installers.

**Proton is automatic (2026-11-29):**
- A PC with no Proton build gets the pinned GE-Proton11-7 (checksum verified,
  about 540 MB) when the first game is added; that add waits for the download.
  Checked with an empty home folder.
- A Windows game that **has never run** and fails within 60 seconds moves to the
  next untried build, in a Windows folder of its own; Play again tries it. Each
  build is tried once. A game with any playtime is never changed, and a shared
  folder is never opened with another Proton. Covered by tests, not yet seen
  with a real failing game. A game that dies while exiting successfully after 10
  seconds is not detected.
- The game page's **Proton** section overrides the choice.

**Boot checks:** `scripts/smoke-check.py` starts games hidden and silent and
records whether each stays running and draws a window. It sends no input and does
not show or open the picture for review; it protects no Windows or Ren'Py saves.

## What works

- Launcher cards show readiness, executable, configured argument count, and pin state.
- Steam, Lutris, and Heroic command presets are checked against the host's PATH. AppImages, Flatpak commands, native games, and other applications can be configured manually.
- **Add launcher → Save launcher** persists a shortcut. It does not execute anything. **Open** starts the saved command with an argument array and optional working directory.
- **Configure** edits an existing shortcut. Each argument has its own field, preserving spaces and shell-looking text literally. The desktop executable picker selects a file; the browser accepts a path on the machine running Marquee.
- **Pin** sorts launchers first. **Remove** forgets a custom configuration without touching its application files. **Reset** clears an override of a built-in preset, allowing default detection again.
- Missing/non-executable programs and unavailable working directories block Open. Readiness checks the executable and directory, not whether a launcher is authenticated or whether arbitrary arguments are meaningful to it.
- Launcher changes use the shared core API and `launchers_changed` event, so native and browser surfaces refresh together. An older refresh response cannot replace a newer saved configuration.
- Search and Ready-only filtering apply to the tool cards. Category visibility remains a local browser/window preference.
- PS1/PS2 default runners and setup, installed native ports, and the [seven managed emulator recipes and BIOS panel](EMULATORS.md) are available on this screen. Standalone emulator opening is distinguished from game-library launch support.
- The library has a collection header, relevant source chips, a clear-filters action, and explicit empty-filter states. It remembers the selected installation per canonical game in local preferences; the preferred installation is only used if it matches the current filters.
- Keyboard/controller focus skips disabled controls. Back closes the launcher editor before navigating away.

## Managed Purple for Aion 2

Tools now includes a dedicated **Purple for Aion 2** card. **Install Purple** creates an isolated umu/GE-Proton environment and applies the referenced dependency recipe, then opens the official installer. **Open Purple for Aion 2** opens that managed launcher. No Lutris or manual shortcut configuration is required. Setup progress, stop/retry, runtime/prefix/log details are shared with the browser surface. This is separate from generic shortcuts. Aion 2 Linux compatibility and live launcher setup remain unverified; see [the recipe and acceptance gate](PURPLE.md).

## Advanced shortcut setup (implemented)

1. Open **Tools** and find a detected launcher, or choose **Add launcher**.
2. Set its name and executable. A bare command uses PATH; a file path must be absolute. `~` and shell environment expansion are not performed.
3. Add any arguments individually. For a Flatpak installation, choose its Flatpak executable, then provide the required run arguments and application ID as separate values.
4. Supply an absolute working directory if the application requires one. Save, check its status, then choose **Open**.
5. Pin frequently used launchers. Use **Refresh launchers** after installing an executable or making it executable outside Marquee.

For an existing OpenGOAL installation, add its installed launcher or runtime with the working directory and arguments appropriate to that installation. This does not download game data or perform extraction.

## Storage and API

Configurations are saved in the existing SQLite `settings` table under `external_launchers.v1`. No database schema migration is needed. IDs remain stable during edits. Configuration validation limits names, executable paths, arguments, and entry counts before saving. Launcher processes are reaped after exit.

Shared commands: `list_launchers`, `save_launcher` (`launcher` object), `remove_launcher` (`id`), and `open_launcher` (`id`). Saving/removing emits `launchers_changed` after persistence. Arguments are passed directly through Rust's `Command`; there is no implicit shell.

The web surface uses the same backend commands as the desktop shell; there is no mock mode.

## Scope and verification

Opening a generic launcher shortcut does not import its games, discover accounts, install Windows compatibility environments, or track game processes started from its window. The [legacy Lutris bridge](#legacy-lutris-library-bridge) below reads existing installed games and cached store listings; it is not the direct Steam/Epic/GOG strategy and is not a required onboarding step. Native game shortcuts also use the launcher lifecycle, without library/session tracking. Managed OpenGOAL extraction and the normalized game/edition/installation backend remain separate milestones.

Checks passed: 59 Rust tests, 28 frontend tests, Svelte check with zero errors/warnings, desktop Rust check, production frontend build, and whitespace validation. Regression tests cover literal arguments and working directory, persistence/reopen, validation, API events, stale refresh ordering, edition preference filtering, and disabled navigation.

No browser or native-app surface is available to this tool session. Rendered layouts and actual Steam/Lutris/Heroic windows therefore remain unverified. Launcher execution was tested using a temporary local Python capture program, without opening the user's installed launchers.

## Legacy Lutris library bridge

**Priority superseded.** Marquee is meant to replace the separate library-manager role and does not need existing Lutris configurations imported. The direction is the hidden [manager foundation](MARQUEE_MANAGER.md), followed by [direct Steam → Epic/Legendary → GOG/gogdl](ROADMAP.md) with [managed compatibility](STORE_INTEGRATION.md). This bridge is optional legacy functionality from the earlier Lutris-first approach: do not expand it into a required source, installer, login flow or Wine-management dependency. The bridge is now disconnected by default and shown through Tools → Legacy integrations. Existing explicitly saved connections remain active.

**Implemented**

- On startup Marquee may suggest available native/Flatpak database paths, but a fresh setup does not open them or import games. Only an explicitly saved enabled connection reads the library. Existing saved connections/disconnections win over defaults. Connection settings allow another path, backend command and installed-only mode. One database is handled at a time (native preferred; prefixes are never mixed).
- Configured installations and cached GOG/Epic/Steam listings enter the unified library with their own store identity and Lutris launch provenance. Cached listings stay uninstalled with unknown platform unless verified. Matching uses **service plus product ID**, never title alone; database paths feed entry IDs so databases cannot collide. A cached entry becoming a configured installation changes its projection ID; durable provider-to-installation mapping is follow-up work.
- Lutris playtime is converted from hours to minutes; the launcher handoff is not credited as gameplay.
- Installed games hand off via `lutris:rungameid/<id>`; supported cached entries via Lutris's service-install URI (payload as one path segment). This opens Lutris's own flow; it does not guarantee an unattended install or bypass store authentication.
- Read-only: selected `games` and `service_games` fields only; no tokens, cookies, Wine YAML or `details` payloads; the source database is never written.
- Refreshes on focus and every minute while visible; this reads the local cache and starts no online sync. The library renders 48 cards at a time with Show more. Disconnect removes only the imported view.

Sources checked 2026-10-21: [Lutris](https://github.com/lutris/lutris), [FAQ](https://lutris.net/faq), [database schema](https://github.com/lutris/lutris/blob/master/lutris/database/schema.py), [GOG service](https://github.com/lutris/lutris/blob/master/lutris/services/gog.py), [Epic service](https://github.com/lutris/lutris/blob/master/lutris/services/egs.py), [CLI handling](https://github.com/lutris/lutris/blob/master/lutris/gui/application.py), [URI parsing](https://github.com/lutris/lutris/blob/master/lutris/api.py). Lutris's public catalogue is not a download entitlement, and store caches can be stale.

**Remaining legacy-only work:** keep regression coverage; defer account sync, new installer handoffs and migration features. The opt-in/default-onboarding change is implemented.

**Verification.** Seven adapter regression tests pass (native/Flatpak defaults, store-aware matching, installed-only/disconnect, nonmutating reads, encoded handoff URIs, schema/missing-file). On this machine the probe found 4 installed entries and 1,164 cached listings (651 Epic, 215 GOG, 298 Steam), 1,167 entries after matching, and the source database checksum was unchanged. No real game, installer or login was run.

## Launcher and store marks

Tools PNG marks live in `apps/desktop/public/brands/`; their [asset provenance](../apps/desktop/public/brands/README.md)
is maintained beside them. `brandIcons.ts` maps these to launcher presets and
Purple/Lutris cards. Library source chips use monochrome SVG paths in `brands.ts`
(CC0 Simple Icons path data, with trademarks retained by their owners) through
`Mark.svelte`. The earlier generic-monitor Tools gap has been implemented.

Reuse `brandIcon()` for store connection/job UI. Add SVG paths from Simple Icons
with existing source comments, or obtain project art from upstream with recorded
source/version/license. Actual bundled raster assets use `public/brands/`, not a
second `static/brands/` folder. Update the asset README when adding/replacing one.
Never use the Simple Icons `proton` mark for Valve Proton: it represents Proton AG.
Use a neutral glyph and text if suitable Valve artwork is unavailable. Label
GE-Proton distinctly; runtimes/helpers do not become store identities.

Marks identify the user's tools, not sponsorship. Check current source/branding
terms when changing assets; the table below is dated research, not current usage
permission. Steam/Epic marketing guidance and project-code licenses are separate
from trademark rights. Do not repurpose the PURPLE sphere for unrelated UI.

### Branding reference (researched 2026-10-21)

#### Store clients and library managers

| Entity | Recognisable mark | Official / canonical assets | Simple Icons slug | UI notes |
| --- | --- | --- | --- | --- |
| **Steam** | Black locomotive on white (or inverted) | [Steamworks branding](https://partner.steamgames.com/doc/marketing/branding) (partner PDFs; strict for commercial use) | `steam` | Already in `brands.ts`. Library chips OK; wire Tools preset `detected.steam`. |
| **Epic Games Store** | Shield + “Epic Games” wordmark (not the parent Epic Games logo alone) | [Epic Games Store logo guidelines](https://dev.epicgames.com/docs/epic-games-store/requirements-guidelines/store-assets/logo-guidelines) | `epicgames` (path already stored as `epic`) | Distinguish **store** from Epic corporate mark. |
| **GOG** | “GOG.com” logotype in frame | [GOG press room](https://www.gog.com/pressroom/press-kit) | `gogdotcom` (stored as `gog`) | Same mark for **gogdl** CLI — it is a GOG protocol tool, not a separate brand. |
| **Amazon Games** | Orange “smile” / Games branding | Amazon developer / Games press kits (no slug in Simple Icons) | — | Heroic integrates **Nile** for Amazon; use Amazon Games mark only where that store is shown, not for Heroic itself. |
| **Lutris** | Orange joystick / “Lutris” wordmark | Upstream icon: `lutris/lutris` → `share/icons/hicolor/scalable/apps/lutris.svg` | `lutris` | Flatpak app id `net.lutris.Lutris` uses the same artwork. Legacy bridge only; still worth a correct mark on Tools. |
| **Heroic Games Launcher** | Purple “H” / shield app icon | [HeroicGamesLauncher](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher) `public/icon.png`, Flathub `com.heroicgameslauncher.hgl` | `heroicgameslauncher` | Not the Epic shield — Heroic is a third-party launcher. |
| **Legendary** | Orange “legendary” wordmark / app icon | [legendary-gl/legendary](https://github.com/legendary-gl/legendary) README social image, `assets/windows_icon.ico` | — | CLI-only; tongue-in-cheek MMORPG rarity name. Use project art, not Epic’s store logo. |
| **NCSOFT PURPLE** | Iridescent sphere with vertical slits + “PURPLE” wordmark | [purple.plaync.com](https://purple.plaync.com/download) product pages; no public vector kit found | — | Managed recipe in [PURPLE.md](PURPLE.md). NC corporate logo is separate (yellow/blue). |

#### Compatibility and runtimes

| Entity | Recognisable mark | Official / canonical assets | Simple Icons slug | UI notes |
| --- | --- | --- | --- | --- |
| **Wine** | Wine glass + “Wine” | [winehq.org](https://www.winehq.org/) branding | `wine` | Execution component; optional badge on Windows titles. |
| **Valve Proton** | Purple/blue “Proton” wordmark (Steam compatibility tool, ~2024) | Shipped with Steam compatibility tools; **not** in the Proton GitHub tree as a standalone kit | — | **Do not** use Simple Icons `proton` — that is **Proton AG** (mail/VPN). |
| **GE-Proton** | Community “GE” / Proton-GE release art | [GloriousEggroll/proton-ge-custom](https://github.com/GloriousEggroll/proton-ge-custom) release notes / Heroic Wine Manager tiles | — | Not Valve’s mark; label as “GE-Proton” or “custom Proton” in UI copy. |
| **umu** | Project icon from umu-launcher packaging | [Open-Wine-Components/umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) (check `data/` / AppImage icon) | — | Marquee pins a portable umu zipapp for Purple; show umu mark only on runtime rows, not as a “store”. |
| **Flatpak** | Green “F” / Flatpak triangle | [flatpak.org](https://flatpak.org/press/) | `flatpak` | Useful for “Lutris (Flatpak)” and Heroic Flatpak hints, not as a game source. |

#### Games and ports

| Entity | Recognisable mark | Official / canonical assets | Simple Icons slug | UI notes |
| --- | --- | --- | --- | --- |
| **OpenGOAL** | Jak-inspired launcher artwork | [open-goal/launcher](https://github.com/open-goal/launcher) release assets | — | Port source in library, not a PC store. |
| **PCSX2 / DuckStation / …** | Upstream emulator icons | Catalogue + managed install copies | — | Already handled per emulator. |


### Branding follow-up

- Reuse existing marks in S1/E1/G1 connection and progress UI.
- Add runtime rows/badges only when the corresponding tool is shown.
- Replace `steam.png` if a suitable approved upstream in-app asset is obtained.
