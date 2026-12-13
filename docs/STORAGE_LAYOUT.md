# Collection storage and retention

Storage design and first migration tooling, 2026-10-25. The offline relocation
tool preserves existing library and receipt paths with compatibility links.
The current manager, library and emulator paths remain authoritative; a unified
artifact registry and complete per-category relocation remain future work.
The [Storage settings screen](STORAGE_MANAGER.md) now provides locations, usage,
a future-intake collection folder, an additional BIOS input folder and reviewed
same-filesystem managed-installation moves with recovery/rollback.

Keep three independent lifecycles: original sources, playable installations,
and mutable user data. Firmware originals have their own versioned vault;
emulators use managed working copies. A title can have several source artifacts
and installations without duplicating its identity in Games.

## Project folder and source files (2026-11-28 cleanup)

The checkout holds no loose game downloads. Local-only (git-ignored) and links:

| Path | Holds |
| --- | --- |
| `sample_images` | A link the library's records may still use; keep it |
| `data/` | Earlier pilot data; a streaming setting points into `data/streaming-pilot`. `data/diag/` has a save backup and the cleanup log |

Under `~/Games/Marquee/sources/`: `not-yet-supported/{ps3,vita,neogeo}` (files
Marquee cannot package or run yet, and the PS3 packages `ps3-install` reads),
`extras/ps4` (The Last of Us add-on packages), `keys-and-firmware/` (private:
disc keys, licences, console keys, BIOS and firmware inputs) and `imported/`.

## Where everything is (audit, 2026-12-13)

No library entry pointed at a missing file (154 entries).

| What | Where |
| --- | --- |
| Console games | `~/Games/Marquee/library/<platform>/<Title [ID]>/game/` |
| PSN and Vita installs | the game folder; RPCS3 (`dev_hdd0/game`) and Vita3K (`ux0/app`) hold a link to it |
| Neo Geo BIOS | `~/Games/Marquee/system/neogeo/bios/`, hard linked beside each set |
| Windows games | `~/.local/share/marquee/windows/` |
| Ren'Py games | `~/MEGA downloads/` |
| Game packages (a second copy of installed games) | `~/Games/Marquee/packages/<system>/` |
| BIOS, firmware, keys, licences (originals) | `~/Games/Marquee/system/<platform>/` |
| Links to live saves | `~/Games/Marquee/saves/<platform>/` |
| Drop folder for new downloads | `~/Games/Marquee/inbox/` |
| Kept archives and other inputs | `~/Games/Marquee/sources/` |
| Saves backups | `~/Games/Marquee/save-backups/` |
| Emulators, builds, their saves and settings | `~/.local/share/marquee/` |

Every library game has a package (89 files; the discs of a set share one). All
passed `marquee package verify` on 2026-12-13.

Loose ends:

- `data/streaming-pilot` and `data/manager-pilot` in the checkout are still
  referenced by the library database; do not delete them.

## Target: one folder per game (owner, 2026-12-13)

One tree with the same shape for every platform, so nothing has to be searched
for:

```text
~/Games/Marquee/
  inbox/                      drop new downloads here
  library/<platform>/<Title [ID]>/
    marquee.json              the package manifest
    game/                     the files the emulator opens (plus update and add-ons)
    config/                   this title's settings and patches, written by Marquee
  system/<platform>/{bios,firmware,keys,licenses}/   the originals
  saves/<platform>/<Title [ID]>/                     links to the live saves
  packages/<platform>/        exported .marquee files
```

Emulators, builds and caches stay in `~/.local/share/marquee/`; nothing there
needs to be looked up by hand.

- A game folder has the shape of a `.marquee` package, so export is a zip of it
  and import is an unzip. Scans already recurse; the PS4 and PS5 rules need
  checking under `game/`.
- `config/` is an allowlisted copy of the per-title settings (`catalog/` stays
  the source). Saves, BIOS, firmware, keys and licences are never put in it, so
  a second PC needs its own.
- Marquee copies from `system/` into each emulator.
- PSN and Vita installs: the files live in the game folder and the emulator's
  own tree holds a link to them. Untested; try one game of each first.
- Ren'Py games stay where they are (`~/MEGA downloads/`). Windows games keep
  their Proton prefixes.
- The only links left are the ones an emulator needs for its installs. A scan
  does not add a game twice when it can reach it both ways.

Status, 2026-12-13: every console game is in
`library/<platform>/<Title [ID]>/game/`, launched from there on every platform
that has games. BIOS, firmware, keys and licences are in `system/<platform>/`,
and `saves/<platform>/` links to the emulators' save folders (several titles
share one memory card, so the links are per platform, not per title). Undo
journals and database backups are in `~/Games/Marquee/.storage/`. The `roms`
link and `library/imported-roms/` are gone (their notes are in
`sources/imported-roms-notes/`), so the migration record further down is history
for them.

Every way of adding a game uses the layout: archives, folders and loose files,
`.pkg` unpacking, Arcade packages and `.marquee` import. PSN installs and Vita
imports move into the library and leave the emulator a link. Each game folder
holds `marquee.json` (the package manifest without hashes) and, where the title
has its own RPCS3, shadPS4, Eden or Azahar settings, a copy in `config/`. A scan
describes new games; `marquee package describe` refreshes all. A package carries
`config/`, and import writes those settings only where the emulator has none.
Not covered: discs the manager installs (the layout script moves them
afterwards), and Windows and Ren'Py games. Nothing watches `inbox/`.

Order:

1. Preview: `scripts/library-layout.py` lists every move and moves nothing
   (done 2026-12-13: 88 games, 184 files and folders, 8 installs to link).
2. The move itself: same filesystem, rewriting `library.db`, with a database
   backup, a journal and rollback (done; apply and rollback rehearsed on a copy
   of the library).
3. Move one small platform and launch a game from it; try the PSN and Vita link
   (done).
4. Move the rest, then `system/`, `saves/` and `inbox/`; drop the `roms` link and
   `library/imported-roms/` (done).
5. Write `marquee.json` and `config/` into each folder; make `export` use them,
   and point `add` at the same layout (done).

Run it only while nothing else is using the library.

## Recommended eventual layout

```text
Marquee/
  sources/
    games/<platform>/<title and verified ID>/
      base/
      updates/<version>/
      dlc/<content ID>/
      provenance/
    firmware/<platform>/<version or model>/
    licenses/<platform>/<verified title ID>/
    native-data/<project>/<input revision>/
  library/<platform>/<title and verified ID>/
  user-data/<emulator>/<profile>/
  programs/<emulator>/<build>/
  music/
  backups/
```

The readable library/programs/user-data split above is the desired product
layout. Marquee currently keeps
programs under `<data>/runners`, emulator profiles under `<data>/<emulator>`, and
prepared game payloads under `<data>/manager/installations/<receipt ID>`. Its
receipts refer to those paths. `--data-dir` selects an instance's whole data root;
it does not yet configure every storage class separately. Keep opaque receipt
paths intact. The first relocation tool deliberately preserves them through
parent-directory compatibility links instead of rewriting immutable receipts.
`storage.collection_root` configures the base for new-platform immediate archive
intake; existing platform roots take precedence and manager destinations do not
change. Its sources directory also appears in the storage inventory.
The UI can provide readable platform/title organization independently of them.

The source repository should hold code, recipes, tests and documentation.
The first migration relocates ignored `sample_images` and ROMs onto a dedicated
collection root, preserving their old paths as links. Pilot data still needs a
separate ownership-aware move. Do not remove collection files or compatibility
links as part of code cleanup.

## What belongs where

- Sources: original RAR/ZIP/7z, torrent metadata and its exact payload, original
  discs/cartridges, manifests and download provenance. Preserve base/update/DLC
  roles. A filename is a hint until format/title metadata verifies it.
- Library: verified extracted ISOs, game folders and installed package outputs.
  Only supported adapters become launchable. A validated ISO can be the runtime
  payload directly; avoid a redundant second copy when a receipt can reference
  an immutable artifact safely. Sharing/reference-counting is future work.
- Native data: compatible original inputs and generated O2R/assets, associated
  with the exact port recipe. A Shipwright input is not interchangeable with an
  arbitrary Ocarina build. Keep generated data outside replaceable engine files.
- Firmware vault: original PS3 PUP, console/model-specific BIOS and MCPX files,
  plus a clean xemu HDD template. Record version/model, size and SHA-256. Never
  overwrite one version with another just because both files have the same name.
- Working profiles: installed firmware, xemu's *mutable* HDD, memory cards,
  battery saves, emulator-version-specific states, settings and user mods.
  Updates replace the program, not these files. Keep states separate between
  engines; do not imply that changing an emulator migrates saves.
- Licenses: existing per-title license material stays distinct from firmware,
  associated with its title/content identity. This layout adds no license import
  or key-validation capability.
- Music/media: original audio/video sources and their playable copies retain
  separate provenance. Game links can be removed without deleting global albums.

## Registry and deletion policy

The proposed artifact registry should retain SHA-256, size, platform, verified
identity/role, source location, source/version provenance, retention status and
all installation dependencies. Installation records should retain recipe/build,
inputs, output hashes, path, readiness evidence and save/profile ownership.
Missing and deliberately deleted sources remain records rather than disappearing.
Manager receipts already cover part of this relationship; a unified registry,
relocation and dependency-aware cleanup are still planned.

Keep the source until preparation verifies its outputs and the game has passed
launch, native-save persistence, clean exit and relaunch. Afterward, redundant
archives can be eligible for removal if policy permits, no dependent job needs
them, and recovery remains possible. Do not delete unique original inputs,
firmware versions, licenses, native-port prerequisites or active torrent payloads
as if they were temporary extraction files.

A torrent seeds the exact files and paths described by its metadata. An installed
or transformed game normally cannot substitute for that payload. Keep active
seeds in an unchanged source location; stop the transfer before relocation or
removal. Torrents are transport metadata, not game installations or proof of
source authenticity.

Back up the library/manager registry together with saves, mutable HDDs, licenses,
settings and essential originals. Redownloadable program builds and reproducible
caches are lower priority. Use consistent database backups; copying a live SQLite
DB alone can miss its WAL. A working restore test matters more than another
unverified copy.

## Migration order

1. Inventory paths and hashes, classify roles, and identify active jobs, torrents
   and sessions. Preserve the current receipt/library relationships.
2. Add configurable storage roots and a receipt-aware move operation with free
   space checks, hash verification, interruption recovery and atomic path updates.
3. Move one verified source/installation cohort. Relaunch it and confirm its
   existing saves before expanding the move.
4. Offer cleanup based on retained-source policy and dependencies, with a
   reviewable deletion plan. Keep removed-source history.

## Offline relocation tool

`scripts/storage-migrate.py` requires Python 3 and Linux `renameat2`. It accepts
explicit directory mappings into a chosen collection root. It hashes regular
files, records links without following them, and writes a private inventory and
recovery journal to `<collection>/.storage/migration.json`. The journal records
the original directory identity and per-file SHA-256, size and mode. It is a
relocation inventory, not verified game metadata or a global dependency registry.

```bash
python3 scripts/storage-migrate.py plan --root "$HOME/Games/Marquee" \
  --mapping "$PWD/sample_images=sources/imported" \
  --mapping "$PWD/roms=library/imported-roms"
python3 scripts/storage-migrate.py apply "$HOME/Games/Marquee/.storage/migration.json" \
  --only-source "$PWD/roms"
# Validate a game before applying the remaining cohort.
python3 scripts/storage-migrate.py apply "$HOME/Games/Marquee/.storage/migration.json"
```

Use quiescent input trees: no downloads, extraction, scans or game sessions writing
inside them. The tool takes a migration lock, refuses changed inputs or occupied
destinations, and only supports moves on the same filesystem. No second payload
copy or extra payload-sized free space is required. After the atomic rename it
creates an old-path compatibility link and verifies the destination hashes.
There is a short rename/link interval: run this as offline maintenance.

Rerun `apply` with the same journal after an interruption. Recovery recognizes
the directory's device/inode even if the rename completed before the journal
update. `rollback JOURNAL` restores verified, unchanged trees and removes only
the exact compatibility links created for them. It refuses to overwrite files
or roll back changed contents. Keep the journal outside version control; it can
contain filenames for private firmware/license material. Do not remove the
compatibility links while any database, receipt, wrapper or saved manifest still
uses an old path.

Library root registration recognizes an existing root's resolved destination.
Selecting the relocated platform folder again returns the original root and
retains its old media paths, game IDs, favorites and history. A different platform
assignment still reports a conflict. Avoid registering overlapping parent/child
folders as separate roots.

This first pass targets the repository's `sample_images` and `roms` trees.
Mixed original inputs remain under `sources/imported/<existing platform>`;
their names alone are insufficient to split firmware, licenses and games safely.
Receipt-owned installations, emulator working profiles and active streaming or
torrent data require their own coordinated migration. Do not apply this tool
blindly to a whole application data root: canonical roots also determine instance
and streaming ownership.

## Completed local migration — 2026-10-25

The owner's collection now uses `~/Games/Marquee` for these two physical trees:

| Existing compatibility path | Physical destination | Regular files | Bytes |
| --- | --- | ---: | ---: |
| `<checkout>/sample_images` | `~/Games/Marquee/sources/imported` | 22 | 174,298,281,751 |
| `<checkout>/roms` | `~/Games/Marquee/library/imported-roms` | 1,686 | 11,591,239,678 |

Both cohorts passed SHA-256 comparison after relocation. The 858 registered media
files remain available; editions (including favorites and play history), roots,
media records, preparation receipts and settings match the pre-migration snapshot.
Sonic 2 launched from its preserved ROM path into BlastEm on the private display,
with a running stream session confirmed and then stopped. This automated smoke
test does not constitute a new gameplay or save-state acceptance test.

The private recovery journal is `~/Games/Marquee/.storage/migration.json`.
The source checkout retains ignored compatibility links, not second copies.
Nothing was deleted. Keep those links for existing references. Program binaries,
working firmware, saves and torrent/streaming pilot
data retain their existing paths. Their next migration needs category settings
and coordinated owner shutdown/restart; portable package export is still separate.

The subsequent manager-owned move relocated Vanquish's single 7,838,695,424-byte
installation to `~/Games/Marquee/library/managed-installations`. The former
`<data>/manager/installations` is retained as a journal-owned compatibility link.
Receipt payloads, manager job IDs and all 858 library identities/paths were kept.
The manager now resolves this physical root for new preparations. See
[review, recovery and rollback](STORAGE_MANAGER.md#managed-installations);
do not use the generic source relocation script to bypass manager ownership.

See [manager ownership](MARQUEE_MANAGER.md),
[torrent storage](TORRENTS.md), [console preparation](CONSOLE_PREPARATION.md) and
[portable package proposal](PORTABLE_PACKAGES.md) for their separate boundaries.
