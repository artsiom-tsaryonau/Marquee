# Archive preparation and intake

Updated 2026-10-22. The M1 manager service now provides **durable, reviewed local
archive preparation**. The legacy immediate importer remains available below.
M2 now runs it in a separate hidden `marquee-manager` process; the launcher owns
library registration. See the [manager lifecycle/delivery contract](MARQUEE_MANAGER.md#implemented-worker-lifecycle-m2).

## Adding games: one entry (2026-11-30)

`marquee add <paths>...` takes archives, game folders, disc images, cartridges,
packages, or a folder of them (looked through one level). It first says what each
one is, from its contents, then adds it and rescans.

```sh
marquee add ~/Downloads --dry-run   # only say what each one is
marquee add "Game.rar"              # add it
marquee add dlc.pkg --install       # allow a PS3 package to install
```

Core: `identify_add` and `add_path` (`crates/core/src/add.rs`), also backend
commands with `path`, `delete_source`, `allow_install` and `scan` (`false` when
a caller adds several and rescans once).

**In the app** (desktop and browser): Games → Add games → *Add files or folders*,
or the button above the library. The desktop picks files or a folder, or takes a
drop; the browser takes full paths on the Marquee computer. It lists what each
thing is before changing anything, with what can be added first. Installers
(PS3 packages) start unticked. Deleting archives is off and applies to one batch.
The import carries on with the window closed, a failure leaves the others, and
the library is rescanned once at the end. Code: `AddGames.svelte` and
`addGames.svelte.ts`. Checked 2026-11-30 in headless Chrome with sample files in
a temporary library (preview, add, library refresh, Escape, narrow window); the
desktop pickers and drop were not tried.

| Input | What happens |
| --- | --- |
| `.zip` / `.7z` / `.rar` with disc images or cartridges | Unpacked ([detection](#legacy-system-detection)); the console of an `.iso` or `.bin` is read from the disc (PS1, PS2, PSP, PS3, GameCube; also Saturn and Xbox), and a PS1/PS2 serial is reported |
| A PS3, PS4 or decrypted PS5 game folder, loose or in an archive | Every file under the game's own folder goes to that console; the title and ID come from `param.json` / `PARAM.SFO`. A title already in the library is not added again. A program file that starts with zeros is refused: in the preview for folders and ZIPs, otherwise before the rest is unpacked. Up to 600,000 files and 512 GiB |
| A loose `.iso`, `.cue` with its tracks, or cartridge | Copied into the library; a disc that names no console is refused |
| `.marquee` package, Xbox 360 Arcade package | Their existing importers |
| PS3 `.pkg` | Installed into RPCS3, only with `--install` |
| PS4 / PS5 / PSP / Vita `.pkg` (also inside archives), PS4 updates, Vita folders, Windows programs, Xbox 360 discs | Refused with the reason |
| Unfinished (`.part`, empty placeholder) or unreadable downloads | Refused with the reason |

After adding, Marquee shows what the game still needs and
[sets up](PORTABLE_PACKAGES.md#game-setup) its emulator or special build;
`--no-setup` skips that, and firmware or a BIOS stays yours to add.

Sources are never removed, except an archive with `--delete` after its files
verified. Something unrecognised is left out of a folder's list. A `.md` file
counts as a cartridge only with the Mega Drive header, and a `.sh` script as
Ren'Py only beside Ren'Py files (both once imported notes and tools as games).

Not covered: an archive's disc is identified only after unpacking, and an archive
of loose files already in the library is also only found then; BIOS and
firmware (`bios import`) and Windows games (`windows add`) keep their own
commands; the reviewed preparation below is still a second archive route; there
is no job progress, cancel or inbox folder.

## Saved preparation workflow (implemented)

Games → Downloads and archives → add paths → choose a supported platform →
**Inspect selected archives** → review files/destination/space → **Approve and
prepare**. Inspection saves a review only; dropping/selecting files never extracts.
Preparation history reloads from the backend when the panel is reopened.

- The platform is explicit; no PS1/PS2 ISO size guess is used. Unknown platforms,
  installers and unsupported package members fail inspection without installing.
- `ArchivePlan` in `crates/media/src/archive.rs` shares bounded inspection/extraction with the legacy
  importer. Outputs preserve relative paths; known arcade sets remain intact ZIPs.
  CUE quote normalization is followed by actual track-manifest validation.
- Sources are always retained. SHA-256 binds the reviewed archive and is checked
  before/after extraction. A local hash is integrity evidence, not verified game identity.
- Each job owns `<data dir>/manager/installations/<job-id>` and a sibling private
  staging directory. Validate sizes, regular-file paths, CUE dependencies and output
  hashes, sync staged files/directories, persist the receipt, then promote the
  whole directory. Existing installations are never overwritten by this recipe.
- `manager/jobs.db` schema 4 persists jobs, reviews, attempts, receipts/outbox
  and `browser_jobs`; M1 schema 1 is backed up and adopted under exclusive
  ownership; schemas 2–3 are backed up before the provenance and browser-job
  upgrades. Manager IPC v5 is required for provenance-aware receipts, torrent
  authority and isolated PS3 firmware setup.
  `library.db` schema 6 adds only `preparation_receipts`. Root registration, scan
  and the library receipt record commit in one transaction, then the worker is acknowledged; failed publication
  rolls back and stays retryable. No existing library reset is required.
- Restart marks abandoned active jobs interrupted. Retry reconciles partial staging
  or an already prepared receipt. Registration retry does not extract again and
  can succeed after the source archive has moved. Lost acknowledgements reuse the
  committed edition IDs. Changed output files block publication.
- Cancel is supported before preparation, not during active extraction. Inspecting
  a cancelled source again explicitly returns it to review. Work continues when
  the panel or launcher closes. Completed receipts wait for Marquee to reconnect;
  interrupted jobs require explicit retry. Byte progress and automatic resume remain open.

Browser completions in manager mode have their own platform selector and
**Inspect downloaded archive** action. This rechecks completion-time bytes and
atomically links one preparation review to the browser job, without manually
adding archive paths. Review/approval remains explicit. Repeated inspection and
receipt delivery reuse the same identities. Provider selection, source hash and
attribution persist in the job and library receipt even after source cleanup.
Source availability is displayed separately; updates/DLC need their own recipe.

CLI, over the same service:

```sh
marquee prepare inspect "/absolute/path/Game.zip" --system genesis
marquee prepare list                    # reconcile with the library
marquee prepare start JOB_ID --review-token TOKEN_FROM_INSPECTION  # accept and detach
marquee prepare run JOB_ID --review-token TOKEN_FROM_INSPECTION
marquee prepare cancel JOB_ID
```

`start`/`inspect` and `manager status|start|stop` work without taking the library
lease. `run` waits for completion and exits nonzero if preparation/publication fails;
`list` registers pending receipts. Close another library owner before those two
library-writing CLI commands. The UI reconciles automatically while active.
API: `preparation_systems`, `inspect_preparation` (`path`, `system`),
`preparation_jobs`, `start_preparation` (`id`, `review_token`), and
`cancel_preparation` (`id`). The start command returns after claiming a worker;
desktop and HTTP share the same dispatch. Concurrent preparation is refused;
status reads cannot rewrite a live worker's newer state.

### Verification and remaining limits

Synthetic ZIP/7z/RAR tests cover review boundaries, source preservation, v5→v6
migration with personal entries intact, interruptions around staging/promotion,
failed publication/rollback, lost acknowledgement, duplicate actions, corrupt
state, unsupported packages, changed source/output, unsafe paths and CUE failures.
Space-check tests refuse insufficient or unknown capacity before staging.

Production browser checks used the owner's Sonic Genesis ZIP with isolated
libraries: inspect → review → prepare → Library entry → reload history; M2 also
closed the launcher before registration, observed independent completion, then
reopened and registered once. Worker UI start/stop and M1 pilot adoption passed.
The original SHA-256 was unchanged and the same job had one attempt. The rendered
panel was inspected. This is preparation/registration evidence, not a game boot,
controller/save check or native Tauri picker/drop acceptance. Existing emulator
prerequisite and launch gates remain open. Five [added console platforms](CONSOLE_PREPARATION.md)
remain outside this recipe; do not use legacy ISO guessing for their packages.

## Legacy immediate importer

Turns a downloaded `.zip`, `.7z` or `.rar` into library files. `marquee intake <archive-or-folder>...` inspects each archive, picks the system from its contents, unpacks into that system's library folder and rescans. Core API: `Core::intake_archive`; JSON command `intake_archive` (`path`, `delete_source`). Code: `crates/core/src/intake.rs`.

```sh
marquee intake ~/Downloads                 # every .zip/.7z/.rar in the folder
marquee intake "Game (USA).7z" --delete    # remove the archive once verified
marquee intake x.zip --no-scan             # skip the rescan
```

### Legacy system detection

| Contents | Result |
| --- | --- |
| A game folder (see [one entry](#adding-games-one-entry-2026-11-30)) | Kept whole under its console |
| One cartridge image (`.nes`, `.sfc`, `.gb`, `.gbc`, `.pce`, `.z64`, `.nds`, ...) | File goes straight into that system's root |
| `.cue`/`.chd`/`.pbp`, or `.bin` with a `.cue` | PS1; several files get a folder named after the archive |
| `.iso` | Read from the disc; if it names no console, PS2 if at least 750 MiB, otherwise PS1 (a guess; check the result) |
| `.md`/`.gen`/`.smd` | Extracted into a registered Genesis root; launched through managed BlastEm |
| ZIP with `.rom` entries or `NNN-` MAME-style names | Arcade (Neo Geo) set copied **unchanged** next to the other sets |
| Only `.bin` (BIOS), or only text/images | Skipped with a hint; use `marquee bios import` for BIOS |
| Files for more than one system | Skipped; unpack by hand |

The CLI processes the whole archive batch and scans successful imports even if
another archive fails. If any archive import fails, it exits nonzero with an
`INTAKE_FAILED` summary; successful files are kept. `--no-scan` suppresses the
scan without hiding import failures.

The CLI rescans `AlreadyPresent` results too: files unpacked before their adapter existed can enter the library once support is added. `--no-scan` still suppresses this. The core/JSON intake call itself does not scan; API callers must request a scan.

CUE files with provider-style single-quoted `FILE` names are normalized to
standard double quotes in the imported copy, preserving names and line endings.
Re-import also repairs a same-size CUE extracted by the older importer. The
archive remains unchanged. Missing or mismatched BIN names are not guessed: all
referenced tracks must actually exist. In the current XS Moto archive, the CUE
and BIN filenames differ independently of the quoting problem, so quote repair
alone does not make that archive playable.

Documents and images in the archive (`.txt`, `.nfo`, `.jpg`, ...) are ignored. A system with no library folder gets one next to your existing roots and is registered.

### Legacy safety

- Entries must stay inside the destination: `..`, absolute paths and symlinks refuse the whole archive before anything is written.
- At most 20,000 entries and 128 GiB unpacked (game folders: 600,000 and 512 GiB); an entry may not write more bytes than it declares.
- Free disk space (plus 256 MiB) is checked first.
- Files are unpacked into a hidden staging folder and moved into place afterwards, so a failure leaves no partial game.
- Existing files with the same name and size are left alone (`AlreadyPresent`). A file of at least 64 MiB with the same size and extension as something already in the folder produces a **possible duplicate** warning, never a skip or delete.
- `--delete` removes the archive only after every unpacked file is verified by size.

### Legacy limits

- RAR4/RAR5 link and redirection entries (symlinks, hardlinks, junctions, file
  copies, and any redirection type not yet known) are rejected before staging.
  The reader only streams bytes into files Marquee creates, up to each declared
  size, and checks stored names itself rather than using cleaned ones.
- `.rar` is read with [unrar-rs](https://github.com/scryer-media/rarpar) 0.16.9,
  a decoder written in Rust (since 2026-11-29; before it, RARLAB's UnRAR C++
  through `unrar_sys`). Encrypted headers or files and multi-volume sets are
  refused; a dictionary over 1 GiB is refused. The format is detected by content,
  not file name. Checked before the switch: identical lists on six real archives,
  all 223,286 files of two of them (about 177 GB) identical to what UnRAR had
  unpacked, identical output on one compressed 6 GB and three smaller archives,
  two solid samples including a last-file-only read, and 6,000 corrupted inputs
  with no crash or hang (a quick test, not fuzzing). UnRAR cut names over 1,023
  characters without saying so; this reader returns them whole. Listing a
  223,257-file archive takes about 530 MB of memory (UnRAR about 115 MB).
- Watched inbox folders, byte progress, cancellation and restart-persistent import
  jobs remain open.
- Compressed disc formats (`.chd`, `.pbp`) are still filed by extension, and ROM hashes are not verified.
- Whether a Neo Geo set actually runs depends on its BIOS and parent sets (see `neogeo.rs`).

## PS4 and PS5 packages (2026-12-10)

`marquee add` and the Add games window take a PS4 or PS5 `.pkg`, or an archive
holding exactly one, and unpack it into that console's library as a game folder.
The package is told apart by its header, not its name; a preview reads the title
ID from the header and writes nothing.

| Package | Unpacked with | Not handled |
| --- | --- | --- |
| PS4 base game | [ShadPKG](https://github.com/seregonwar/ShadPKG) 2.1.0 | Updates and add-ons (ShadPKG crashes on updates) |
| PS5 debug package (unencrypted image) | `fpkg-cli` from [PSVIETHOA FPKG Builder](https://github.com/thanhsondev/PSVIETHOA-FPKG-Builder) 3.3.0 | Retail-encrypted packages |

Each tool is downloaded on first use into `<data>/tools/` from the pinned
release, checked against its SHA-256, and run in bubblewrap with no network and
no home folder, the package read-only and one new folder to write into. Of the
FPKG Builder download only the command-line program is kept; the project has no
licence, so Marquee never ships it. The result must be the game the package
named, with a real program file, or nothing is added.

PS3 packages are installed by RPCS3 as before; PSP and Vita packages are still
converted by hand.

Checked: TEKKEN 3 (PPSA31291, PS5) added in 5 seconds including the tool
download; Uncharted 4 (CUSA00917, PS4) from its 61 GB RAR in 3 minutes, its
program identical to the copy that plays.
