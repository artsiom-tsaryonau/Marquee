# One library across computers: build plan

Written 2026-12-27. **Phases 1 to 3 are built; the rest is not.** This is the plan for
running Marquee on Windows and making the owner's computers (Windows, Linux, Mac) share
one view of their games.

## Goal

From any of the computers:

- see every game on every computer, and where each copy is;
- start a game on this Windows PC and play it on another computer;
- send a game to another computer over the private network, so it runs there
  (better hardware, or to free space here).

The browser version is enough on Windows. A native Windows window is not planned.

## Starting point (checked 2026-12-27)

| Area | State |
| --- | --- |
| Windows build | UI builds. `cargo check` fails in `marquee-media` on Unix-only code; later crates were not reached. About 50 Rust files use Unix APIs |
| Sharing between computers | [LAN torrents](TORRENTS.md), one item at a time, by copying a link. No common view |
| Paired devices | TVs and phones only, read-only media commands (`crates/core/src/devices.rs`) |
| Streaming | [Wolf on Linux](HEADLESS_STREAMING.md). Nothing for a Windows host |
| Game packages | [Export and import](PORTABLE_PACKAGES.md) work; network transfer is open |
| macOS | Compiler-checked only, not yet run |

## Design

- **No central server and no shared database.** Each computer keeps its own
  library. Paired computers read each other's catalogue and cache it, so an
  offline computer still shows, marked as offline.
- **One entry per game.** Copies are matched by system and title ID, or content
  hash. Uncertain matches stay separate until the owner links them.
- **Computers pair like TVs do** (code, pinned certificate), with their own set of
  allowed commands. TVs and phones gain nothing from this.
- **Transfers use the existing LAN torrent engine.** The share link travels over
  the paired connection instead of being copied by hand.
- **Files are sent as they are**, not packed into `.marquee` first, which would
  need the space twice. The package manifest describes them.
- **Each entry offers only what can work:**

| Game | Windows | Linux | Mac |
| --- | --- | --- | --- |
| Windows game | Run | Run through Proton (per title) | Stream |
| Console game | Stream from Linux until phase 7 | Run | Stream |

## One computer, two systems

The RTX 5090 PC also has a Windows installation with its own games. Its Linux
and Windows are never running together, so:

- each is its own peer with its own library, and the merged view shows both as
  one computer, with the system each copy is on. The owner says which two belong
  together (Settings → Local sharing → Your computers → Same computer as);
- a copy on the system that is not booted shows as offline there;
- files cannot go between them over the network. Linux can read the Windows
  NTFS drives, so reconciling (finding duplicates, moving, adopting a game in
  place) starts from Linux. Windows cannot read ext4 or Btrfs without extra
  software.

Still to decide: which games stay on NTFS, and whether a game usable from both
systems is kept once or twice. Running games under Proton straight from NTFS is
unreliable, so test before relying on it. This work belongs with phases 4 and 5.

## Later: saves and emulators

Wanted long term, not part of phases 1 to 7:

- **Saves** managed by Marquee and transferred between computers. Needs to know
  where each game and emulator keeps them, keep earlier versions, and ask when
  two computers both changed one. Never overwrite silently.
- **Emulators** managed the same way on every computer: versions, settings, and
  moving them alongside games. BIOS, firmware and keys stay under the rules
  above.

## Phases

Each phase is finished only when its check has been run on real computers.

| # | Work | Done when |
| --- | --- | --- |
| 1 | **Compile on Windows.** A platform layer for the manager's local connection, the paired-device listener, private files, locks, disk space, process control and the computer name. Linux-only features (managed emulators, private screen, Proton, Purple, source builds) say they are unavailable | `marquee-cli` and `marquee-manager` build and their tests pass or are skipped with a reason |
| 2 | **Browser version on Windows.** Data folders, drive-letter paths, FFmpeg, a start script | `marquee run web` opens; a folder on an NTFS drive is added; a film plays |
| 3 | **Shared library.** Pair computers, exchange catalogues, merged view with a "where it is" line | All three computers list each other's games; one turned off shows as offline |
| 4 | **Send, copy, move.** Pick a destination computer; check free space and that it can run the game; resume after a restart. Move deletes the source only after the other side has verified every file and registered the game, and after a second confirmation | A game goes Windows to Linux and back, byte for byte; an interrupted transfer resumes |
| 5 | **Windows games on Windows.** Add installed folders, launch the `.exe`, identify external drives by volume ID rather than letter, show unplugged ones as "drive not connected" | A game on an external drive starts, also after its letter changes |
| 6 | **Play elsewhere.** A streaming host on Windows, with Moonlight on the other computers. Start, reconnect and end from any paired computer | A game on this PC is played from the Mac and from Linux |
| 7 | **Emulators on Windows** (optional). Windows builds in the emulator catalogue, one console at a time | Decided per console |

Phase 1 is done on Windows 11 (2026-12-27): the programs build and their tests
pass. What Windows offers instead of the Unix parts is in `crates/platform`; other
crates call that and do not ask which system they run on. Tests of Linux-only features
are left out there, each with its reason beside it. Tests of links to files are skipped
unless Windows' Developer Mode is on. Linux and macOS are compiler-checked with these
changes; `scripts/check.sh` passed on Linux on 2026-12-28, and the work is on `main`.

Phase 2 is done on the same PC: [how to start it](../README.md#on-windows). In a browser, a
game folder on an NTFS drive was added and scanned, and a HEVC film played. HDR films and
Enhance work on the Radeon RX 9060 XT; there ffmpeg's `hwupload` fails, so libplacebo moves
the frames itself. Films are converted by the card's own encoder, NVIDIA or AMD; if it
cannot do one, the next card and then the processor does. The pages say that emulators and
native ports need Linux. Not done: writing subtitles from speech, which downloads a Linux
program.

Phase 3 is built (2026-12-27): [how it works](MEDIA_LIBRARY.md#your-other-computers).
Tested with three copies of Marquee on one Windows PC, each with its own library: they
pair, list each other's games, show one that is turned off as offline, and drop the
games when a pairing ends. **Still to try: three real computers**, with a Linux and a Mac
among them, and the Windows firewall's question on first use.

Part of phase 5 is done (2026-12-27): installed Windows games and music folders are listed
where they are, and Play starts a game ([details](LAUNCHERS.md)). Paired
computers also tell each other the names of their films and albums, and on which disk each
game, film and album is, by the disk's own name, also while that disk is not connected
(`crates/core/src/drives.rs`, `computers/media.rs`). File paths are not sent. Still open:
finding a disk by its volume ID when its letter changes, running one game in Japanese, and
playing films and music from another computer; phones and TVs already do.

Phase 4 does not depend on Windows code and can be built and tested between
Linux and Mac if phase 1 runs long. Phase 6 does not depend on 3 or 4.

## To settle before the phase that needs it

- **Streaming host (before 6).** [Sunshine or Apollo](STREAMING.md#project-roles-and-backend-choice).
  Apollo adds a virtual display on Windows, so the game need not take over the
  real screen. Try both on this PC's Radeon RX 9060 XT: encoding, launching one
  game by command, ending it, and the licence terms. Both are GPL-3.0: run them
  as separate programs, never link them.
- **Installed Windows folders (before 4).** Whether a copied folder starts on
  another computer depends on the game. Registry entries, launchers and DRM do
  not travel with it.
- **Torrents for large folders (before 4).** Measure hashing time on a game with
  many files.
- **Sleeping computers.** Wake-on-LAN is not in this plan.

## Safety rules

- Private network only. The Windows firewall rule covers private networks only.
- Only a paired computer may list, send, start or delete. Revoking it stops all
  four.
- Nothing is deleted as a side effect of a transfer.
- Never sent: saves, BIOS, firmware, keys, licences, account data (the
  [package rules](PORTABLE_PACKAGES.md#using-game-packages)).

## Not included

- **Save sync.** Until it is built (see Later), a moved game starts without its
  saves.
- Access from outside the home network.
- A native Windows window.

## Working rules

- Work on `main`; the `windows-port` branch was merged on 2026-12-28. Linux and macOS
  behaviour stays the same.
- `scripts/check.sh` must pass on Linux after changes made on the Windows PC, where it cannot
  run.
