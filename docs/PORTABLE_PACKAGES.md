# Portable Marquee installations

Updated 2026-11-29. **Game packages work** (MP1): export, verify and import of
`.marquee` files from the CLI, and export, check and import in the app. Runtime
(emulator) packages and network transfer are not built. See [Using game packages](#using-game-packages).

A prepared game can be reusable across Marquee instances without converting it
into a native executable. For PS3, retain the verified disc ISO that RPCS3 already
boots directly. Repacking or extracting that ISO again is unnecessary. RPCS3
still runs the PS3 executable; its CPU/GPU-specific caches are not a portable
replacement for the game and emulator.

The portable unit should contain a versioned manifest, immutable payload file
manifest and a reviewed runtime-recipe reference. A self-contained export adds
the payload; a manifest-only export must explicitly require an existing matching
artifact at the destination. Neither form may claim to contain missing data.

The manifest should record:

- Platform, title ID, edition/version where established, base/update/DLC role and
  relationships. A title ID alone is not a complete payload identity.
- Relative payload paths, sizes and SHA-256 values; original artifact provenance,
  preparation recipe/version and output receipt identity. File hashes establish
  byte identity, not publisher authenticity or game compatibility.
- Runtime ID/version/OS/CPU and reviewed launch recipe ID. The importer resolves
  that recipe locally; manifests cannot supply shell scripts or arbitrary argv.
- Portable title-specific settings with an explicit allowlist. Display, audio
  devices, GPU choice, driver paths, absolute paths and credentials stay local.
- Optional metadata and locally owned artwork/media with their source labels.
  Saves are separate, opt-in transfers with conflict review, not default payload.

Runtime installation, PS3 firmware and local account/license/key material remain
separate requirements. Do not silently bundle a user's entire RPCS3 profile or
copy its `dev_hdd0` across libraries: that mixes installed data, saves, users and
other games. Runtime program files may be shared read-only; each instance retains
its own mutable configuration, firmware/user storage and caches. A transferred
PS3 game can still need title-specific settings or updates on the receiving host.

This extends the artifact/installation registry described in
[MARQUEE_MANAGER.md](MARQUEE_MANAGER.md), rather than adding another installation
authority. An output manifest remains useful after an optional source archive is
removed. Torrent seeding still depends on the exact original torrent payload,
not the prepared installation; package exports cannot replace that dependency.

## Using game packages

In the app (desktop or browser): **Export package** on a game's page writes it to
a folder you choose. **Settings → Storage → Game packages** reads a package,
shows where it would go, then imports it; choose a destination folder when there
are several for the system, and for Windows games. One package job runs at a
time and keeps running if you leave the page (`crates/core/src/package_jobs.rs`).
It has no progress bar or cancel. `verify`, `export-all` and `covers` are CLI only.
An export and import between two test libraries passed in headless Chrome on
2026-11-29 (synthetic file, byte-identical; MP2's launch is still open).

    marquee package export <edition-id> --out <folder>
    marquee package export-all --out <folder> [--system <id>]...
    marquee package verify <file>...                    # reads every file back, checks SHA-256
    marquee package inspect <file>                      # manifest and destinations; changes nothing
    marquee package import <file> [--into <folder>]
    marquee package covers <archive>... --in <folder>   # is everything in an old archive packaged?

`marquee list` shows edition IDs. `export-all` writes `<folder>/<system>/` and
leaves existing packages alone, so it is also how new games get packaged. It
skips Windows and Ren'Py games unless `--system` names them. It does
not refresh a package after its game changed: delete that file first. This PC's
packages are in `~/Games/Marquee/packages/`.

A package is a ZIP64 with stored (uncompressed) members: `marquee.json`
(schema 2, `crates/manager/src/portable.rs`), then the files. It is named
`Title [ID].<system>.marquee`. Code: `crates/core/src/packages.rs`.

| Game | What is packaged |
| --- | --- |
| Single file (ISO, ROM, XCI/NSP, XISO) | The file |
| PS1 and Saturn CD | The `.cue` and the tracks it lists; every disc of a multi-disc PS1 game |
| PS4 | Game folder, its `-UPDATE` or `-patch` folder, shadPS4 add-ons |
| PS5 | The decrypted game folder. TMNT: exported and verified 2026-11-29 (3,528 files); not imported elsewhere. A title with its own runner records that runner |
| PS3 disc image | The image, plus an update installed in RPCS3 (`update/`) |
| PS3 installed game | Its `dev_hdd0/game/<ID>` folder; imports back into RPCS3 |
| PS3 dumped disc folder (`PS3_DISC.SFB` and `PS3_GAME/`) | The disc folder without `PS3_UPDATE` (firmware) and `PS3_GAME/LICDIR` (licence), plus an update installed in RPCS3 (`update/`) |
| Vita game installed in Vita3K | Its `ux0/app/<ID>` folder without `sce_sys/package` (the licence); imports back into Vita3K. Not yet checked: whether an imported copy starts elsewhere |
| Wii U folder | `code/`, `content/`, `meta/` |
| Switch | The game file, plus Eden add-on files with a matching title ID (`extra/`) |
| Ren'Py | The game folder with its mods and execute bits, without saves and logs |
| Windows | The program's folder; importing needs `--into` and creates a new prefix |

**Setup travels as names.** A game that needs a build of Marquee's own lists its
ID in the manifest's `needs`; the receiving Marquee looks it up in its own
catalogue ([game setup](#game-setup)).

**Never packaged:** saves, BIOS, firmware, keys (`.dkey`, `prod.keys`), `.rap`
licences, emulators, build recipes, per-title fixes and key bindings (the
receiving Marquee seeds those from its catalogue). Windows programs installed inside a Wine prefix
(store launchers) are refused, because the prefix holds accounts. Ren'Py saves
under `~/.renpy` and Windows saves in the prefix stay where they are; copy them
yourself when moving to another PC. `.gdi`, `.m3u`, `.ccd` and `.mds` sets and
Wii U add-ons are not supported yet.

**Disk space.** Games still run from the unpacked files. On Btrfs (and XFS),
files of 64 KiB or more are block-aligned in the package and then shared with the
playable copy (`FIDEDUPERANGE`; the kernel compares the bytes first), so a package
costs little extra while that copy exists. Tools such as `du` count both. Copying
a package to another disk, or deleting the playable copy, takes full size. Other
filesystems keep two full copies.

**Old archives.** `covers` matches each archive member against packaged files by
size and CRC-32. "Covered" means the archive holds nothing the packages lack
(download-site notes ignored). It is not proof for converted games, such as a
trimmed Xbox disc or an unpacked PS4 `.pkg`: those never match, and the package
holds the converted form.

Import needs a library folder for the system (not for an installed PS3 game),
checks free space, extracts into hidden staging folders, verifies every SHA-256,
and only then moves the game into place. It never replaces an existing file; a
damaged or altered package changes nothing. Nothing in a package is executed
during import. Hashes prove the files match the manifest, not who made the
package: import only packages you made or trust.

Real-game check (2026-11-28): all 33 packages of this library's emulator games
(359 GB) passed `verify`. The Last of Us Remastered with update 1.11 and 7
add-ons, a DS ROM, a PS1 CD, a Wii U folder game and an installed PS3 game were
imported into separate empty libraries and matched the originals byte for byte.
None was launched there (no emulator installed in them), which is MP2.

On this PC the old download archives that `covers` proved packaged, three PS3 and
PS4 installer archives whose installed form is packaged, and two CD archives that
differ only in the `.cue` were then moved to the Trash. Archives for games not in
the library, firmware, BIOS, keys and licences stay in
`~/Games/Marquee/sources/`.

Emulator packages are worth adding only for a locally modified emulator or an
offline second PC; no emulator has been modified so far.

## Game setup

Added 2026-11-30. For a title, Marquee works out from its own catalogue what
playing it takes:

| Need | Source | Who provides it |
| --- | --- | --- |
| The emulator (the title's own runner, else the system's) | `catalog/emulators` | Marquee downloads it, when the catalogue has a download |
| A build of Marquee's own | [`catalog/setup.json`](../catalog/setup.json) | Marquee builds it from the recipe in `catalog/source-builds/` |
| Required firmware; a PS1 or PS2 BIOS | emulator status, BIOS list | You |

Builds listed now: the PRAGMATA RE Engine build (required), the Demon's Souls
keyboard and shader build (optional) and The Last Guardian's shadPS4 audio build
(required). Recipes are compiled into Marquee, so an imported package or another
PC needs no checkout. A build needs `podman` and `git`, downloads source, uses
half the cores at low priority and can take 10 minutes or more. Its log is
`<data>/recipes/<id>.log`.

- `marquee add` and the app's Add games window list what each game still lacks,
  and set up the automatic ones after adding (CLI: `--no-setup` to skip).
- A game's page shows what is missing, with **Set up now**.
- `marquee setup <edition-id>` or `marquee setup <system> <title-id>` does the
  same; `--check` only reports.
- Importing a package warns about what is still needed, and about a build ID
  this Marquee does not know (it is older than the exporter's). A package import
  alone does not start a build.

One setup runs at a time. It has no cancel, and the app forgets a queued setup
if it is closed. A new fix needs its recipe, a `setup.json` entry and the recipe
files listed in `crates/core/src/setup.rs`. Title settings and key bindings are
still seeded by the catalogue as before. Code: `setup.rs`, `setup.svelte.ts`,
`SetupNeeds.svelte`.

Checked 2026-11-30: tests cover export and import of a stand-in RE Engine game
(the package holds the build's ID and no script or program), and the app's
queue and error handling. On this PC `setup --check` reports PRAGMATA, Demon's
Souls, The Last Guardian and Gran Turismo 4 ready. The app's setup panel was not
tried with a real build.

## Implementation sequence

1. **MP0 — Manifest/receipt contract.** *(Done; schema 2 dropped the required receipt.)* Specify a versioned JSON schema and create
   a small synthetic fixture. Keep local instance IDs out of portable identity;
   define input/output artifact references and runtime requirements.
2. **MP1 — Reviewed local export/import.** *(Done in the CLI and app. Not yet: manager jobs, receipts, save conflict review, restart recovery: an interrupted import can leave a hidden `.marquee-import-*` folder to delete.)* Begin with a small already supported
   emulator game. Preview contents, space, dependencies and save conflicts. Use
   manager jobs, bounded extraction, no-replace publication, immutable receipts,
   idempotent registration and failure/restart recovery. Verify paths, hashes,
   duplicate members and resource limits before any library changes.
3. **MP2 — Cross-instance acceptance.** Export from isolated instance A, import
   into B with separate user data, launch/exit/relaunch and verify that A and B's
   saves/settings remain independent. Test incomplete/modified packages and
   unavailable runtimes. Only then add the larger PS3 direct-ISO path.
4. **MP3 — Optional private transfer.** Stream immutable payloads between paired
   instances with authentication, resumption and content verification. Reuse the
   registry and manager; network transfer does not imply installation or play.

A directory-based manifest plus payload is a suitable first internal form. An
archive extension/container can follow the local acceptance test; inventing a
custom compression or executable format is unnecessary. Self-contained exports
may temporarily require another full payload copy, so space checks and an
explicit destination are essential for a 38 GB disc.
