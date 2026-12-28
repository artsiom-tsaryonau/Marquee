# Marquee roadmap

Updated 2026-12-24. This document owns product priority and open work.
Per-game results live only in the compatibility registry,
[`catalog/compat.json`](../catalog/compat.json) (`marquee compat` joins it with
the library). Task-level status lives in the [feature plan](FEATURE_PLAN.md#tracker).
Finished work and superseded priorities are in git history and the owning guides.

## Where to continue (2026-12-24)

The TV and phone app (`marquee-tv`) plays films,
series, music and pictures, and games of every console but PS4, PS5, PS Vita and 3DS, all
checked in the Android emulator only. Next, in this order:

1. **"Watch next"** on Android TV's own home screen: carry on with a film or the next
   episode without opening Marquee first.
2. **Loose ends of games in the app:** PS Vita and 3DS from a device; a whole race or level
   on the consoles added last. State per console:
   [private screen](HEADLESS_STREAMING.md#consoles-on-a-tv-or-phone).
3. **Loose ends of films in the app,** built but not tried: picture subtitles (Blu-ray,
   DVD), subtitles written by AI, and finding the intro in a real series (so far only
   generated episodes).
4. **Extras:** trailers, a slideshow and videos in Pictures, lyrics, wide pictures for games.
5. **Music** ([what is there](SOUNDTRACKS.md)): on the computer, folders in place, own albums,
   repeat, shuffle and instrumentals attached to their songs are done (2026-12-28), also
   playing on with the window closed and media keys (2026-12-29). Next:
   the same in the TV and phone apps, a large "Now playing" page, opening a song from the
   file manager.
   **Own videos** ([what is there](MEDIA_LIBRARY.md#own-videos--2026-12-29)) work the same
   way since 2026-12-29: folders in place, own albums, repeat, shuffle and versions.
   Next: the TV and phone apps.
6. **Later:** translated subtitles from a local model,
   correcting a wrong film match (ML7), one page per story (ML8).
7. **Dubbing by AI** (owner's idea, 2026-12-24): a film, series or other recording in
   another language, spoken by a local model. It builds on what is there or planned:
   subtitles written from speech, then their translation, then a voice over the original
   music and noises. First as an extra sound track made beforehand; then while watching,
   a few minutes ahead of the player. To find out: which local models speak well enough,
   one voice per person, and whether the graphics card keeps up.

**Beside it, on the owner's Intel MacBook** (2026-12-24): an iPhone app in its own
repository, `marquee-ios` ([roadmap and progress](IPHONE_CLIENT.md)), from moonlight-ios, with the same
[connection](MEDIA_LIBRARY.md#other-devices-in-the-home-network) as the Android app; Xcode
26 is the last for Intel. The MacBook has none of this PC's games, so it can also test
[local transfers](TORRENTS.md) and films between two computers. The code is prepared for
macOS but was never built there: [steps](../README.md#on-a-mac).

**PlayStation 4 and 5: paused** until the owner says so. `kytyps5-fixed` revision 8
(ASTRO BOT past its opening) is in the working tree, not committed. Before committing: run
PRAGMATA again and measure Demon's Souls. Then: The Order: 1886 without its own emulator, a
newer shadPS4, Ghost of Tsushima, Gran Turismo Sport.

## Product decision

**Marquee is the library and launcher. `marquee-manager` is its hidden local
acquisition/preparation worker.** One normal user interface (desktop app, with
the same UI in an authenticated browser); a second full app is not required.
Closing the launcher should not stop accepted manager jobs; an offline manager
should not break Play for already ready installations.
[Marquee manager](MARQUEE_MANAGER.md) owns the acquisition architecture.

The owner plays alone and wants games to start ready: fullscreen with no emulator
menus, profiles and first-run prompts handled by Marquee, and personal patches to
emulators where settings cannot do it (nothing is distributed).

## Current priority (owner, 2026-11-29)

Work in this order. Anything not listed here waits.

### 1. Emulators that already work

Make the games on working emulators play properly from Library Play. A play
check goes past the menus with input; `gameplay` in the registry means controlled
for a while, not completed, and play checks do not judge sound by themselves.

- **Multi-disc PS1** games are one entry; F8 changes discs, and there is no
  automatic change ([PS1](PS1.md#multi-disc-games)). In the app, "Change disc" in the
  game's menu presses it. Open: a game's own disc
  prompt reached; other disc systems.
- **The Last Guardian** plays with sound through the
  [audio-patched build](../catalog/source-builds/shadps4/README.md). Open: the
  owner hearing it; offering the submixer patch upstream is not planned.
- **Demon's Souls (PS5)** is in the library with the runner `kyty-demons-souls`
  ([console preparation](CONSOLE_PREPARATION.md#demons-souls-ps5-kytyps5-fork-2026-11-29)).
  The owner is playing it through Marquee (2026-11-29): saves written, about
  60 fps by the window title. The keyboard-layout patch is installed. Open: a
  controller, a save and reload past the first save point,
  the remaining drops (owner: much better with the precompiled shaders) ([performance](CONSOLE_PREPARATION.md#performance-measured-2026-11-29-rtx-5090-9950x3d-unpatched-fork);
  parallel mode untried), its package and source archive.
- **Gran Turismo (owner, 2026-11-30).** The PAL PS1 game (`SCES_009.84`, added
  with `marquee add`) and PAL Gran Turismo 4 (`SCES_517.19` 1.00) both reached a
  race in hidden checks ([registry](../catalog/compat.json)); open: sound heard,
  saves across a restart.
  Neither GT4 project below takes that
  disc. Owner's links, read from their READMEs, none tried:
  [GTStaticRecomp](https://github.com/LorenzoAlfaro/GTStaticRecomp) (PS1, MIT,
  Windows, built from the **USA** `SCUS-94194` disc, so not this dump);
  [GT4Recomp](https://github.com/moesuito/gt4-staticrecomp) (PS2, MIT, Windows
  releases, needs USA v2.00 `SCUS-97328` or Spec II 1.10, 60 fps and ultrawide,
  Linux planned after 2.0; would go through the Wine/Proton path with a USA disc,
  third-party binaries); [gt4-decomp](https://github.com/gustavocanepa/gt4-decomp)
  (research, MIT, v1.01, not a playable game). DuckStation and PCSX2 stay the
  default routes.
- **Gran Turismo Sport (PS4, owner goal, 2026-11-30).** Base 1.00 is in the
  library and drivable in Arcade on the patched shadPS4 build, which setup
  builds ([investigation](CONSOLE_PREPARATION.md#gran-turismo-sport-ps4-2026-11-30)).
  Red tint, card faults and the showroom car are fixed (shadPS4 revision 6).
  **Status 2026-12-09**: races start. Revision 7 fixed a boot stall (SDL audio
  list corrupted when the default output changes); revision 8 fixes the
  pre-race freeze: Marquee's NGS2 never reported a stopped voice as no longer
  in use, so the game waited forever for the menu music to stop
  ([shadPS4 notes](../catalog/source-builds/shadps4/README.md#races-hung-at-the-start-stopped-voices-stayed-in-use-marquee-ngs2patch-revisions-8-and-9-2026-12-09));
  revision 9 also releases voices that played to their end (240 of 256 voice
  slots were held in a race on revision 8, about 110 now).
  Revision 11 fixes the video-player stall on `/movie/m040.mp4` (seen twice;
  the clip never ended once its file did); it could not be forced in tests, so
  watch for a dark screen at the intro.
  Tools: `~/.cache/marquee-builds/perf/gt-race.sh NAME BIN SECONDS` drives to
  a race and holds the throttle; gdb helpers
  `perf/findbank.py`, `perf/hostview.py`, `perf/wrun2.sh`.
  Update 1.69 is unpacked in `~/Games/Marquee/.staging/gtsport/update-1.69-unpacked`
  (outside the library). **Revision 13 (2026-12-10) gets it racing**: a timing
  bug in the game's boot script and a thumbnail size check
  ([notes](CONSOLE_PREPARATION.md#gran-turismo-sport-ps4-2026-11-30)). Open:
  green wash in the outdoor colour preview, a longer race, Campaign. The 1.69
  race looked slow on revision 14 (about a third of real time, Northern Isle);
  not yet compared with `readback_linear_images_enabled` off (1.00 on Dragon
  Trail runs at full speed with it on). Script: `perf/gt169speed.sh NAME true|false`. Both versions are installed;
  the game's page picks one, each with its own saves.
  Revision 10 applies the texture-layer speedup (`marquee-barrier-runs.patch`):
  races about 29% faster (35 fps mean against 27). Later: a controller, a
  finished race. The DLC archive
  is damaged (a second download is the same; a zeroed file header and no end
  record).
- **inFAMOUS 2 (PS3) and inFAMOUS Second Son (PS4)** (owner, 2026-12-05).
  inFAMOUS 2 reaches walking at the docks on
  [rpcs3-fixed](../catalog/source-builds/rpcs3/README.md), which fixes a Vulkan
  crash in the first cutscene. Second Son plays through the spray tutorial on the
  patched shadPS4 (revision 5,
  [keyboard and mouse motion](../catalog/source-builds/shadps4/README.md)).
  Open: sound heard, later chapters, other PS3 games on rpcs3-fixed.
- **Journey (PS3): white cloth banners** (2026-12-13). Plays on the Vulkan
  renderer, but the banners on ruins draw as flat white; the graphics and CPU
  accuracy settings tried do not change it (list in the compatibility note).
  OpenGL draws them correctly, but its picture froze twice on the hidden
  play-check display while sound continued. Next: try OpenGL on a real screen;
  if it freezes there too, fix the Vulkan path in rpcs3-fixed.
- **TMNT: Shredder's Revenge (PS5)** reaches fighting in the first level on
  [kytyps5-fixed](../catalog/source-builds/kytyps5-fixed/README.md) (2026-12-03;
  the release now ignores its keys at the title). Saves work across a restart
  (2026-12-10). Skipping the intro video no longer closes the emulator
  (kytyps5-fixed revision 5). Open: sound heard.
- **ASTRO BOT (PS5)** (2026-12-13, kytyps5-fixed revision 7 with upstream PRs
  #2172 and #2141): title, save slots and the start of a new game, then the
  game's assert "There are too many objects/batches in this scene".
  Official d3e3251 with Marquee's patches gets further: 1 of 3 hidden runs
  reached the desert planet's first prompt. Corrected 2026-12-23: the "null
  write" at guest pc `0x9004a020e` in the other two is this same assert (its
  thread is `Draw Shadow`; the game's command buffer for shadows is full). With
  upstream PRs #2740, #2802, #2822 and #2931 added, 2 of 4 runs reached the
  prompt ("shake the controller") at about 45 fps and stayed there, 2 stopped on
  the assert after 82 and 116 s. `--occlusion-queries` makes no difference (1 of
  2). Next: why that buffer fills up; then re-check PRAGMATA, Guilty Gear and
  TMNT before moving the pinned commit.
- **Guilty Gear -Strive- (PS5)** reached the tutorial fight on `kytyps5` in a
  hidden check. Open: a Versus or Arcade match, saves, stutter, sound heard.
- **PRAGMATA (PS5)** plays from Play on official KytyPS5 with Marquee's fix
  ([kytyps5-fixed](../catalog/source-builds/kytyps5-fixed/README.md),
  2026-12-03): title, intro, walking in the first corridor and the lobby. The
  hang was official skipping one of the game's compute clears
  ([cause](CONSOLE_PREPARATION.md#the-cause-a-swallowed-clear-2026-12-03)).
  Open:
  - frame rate, 12–15 fps after `thread-dispatch-on-gpu.patch` (10–12 before).
    Left: the costs of page-protection write tracking (faults, read-backs,
    `mprotect`), spread over several paths of about 5–10% each; read-back
    queues were tried and do not help ([profile](../catalog/source-builds/kytyps5-fixed/README.md#pragmata-indirect-dispatches-converted-on-the-gpu))
  - saves, sound heard, later areas
- **One emulator per console, fixes in one place (owner goal, 2026-11-30).**
  Every PS5 game should run on the same KytyPS5, with the PRAGMATA fix and any
  later fix kept together: one build, official source plus one shared, ordered
  set of Marquee's patches in a single recipe. A patch goes in only after the
  other PS5 games still work with it, and is dropped once official has it.
  A title-only build is a stopgap that records why it exists and is retested
  when official moves (with a copy of the saves).
  **Done for the `kytyps5` runner, 2026-12-03:**
  [kytyps5-fixed](../catalog/source-builds/kytyps5-fixed/README.md) is the
  pinned official commit plus Marquee's patch, used for every title of that
  runner once built. On it, PRAGMATA plays, Guilty Gear holds 59–60 fps as on
  the release, and TMNT plays again (second patch, below). The RE Engine
  build is now only a fallback when the fixed build is missing. Left: Demon's
  Souls still runs on its own fork. Tried on this build 2026-12-03: title and
  character creation, then exited on official's texture checks. One check is
  fixed (`depth-dcc-bits.patch`); the other did not recur in the next run, which
  reached gameplay in the tutorial at 10 fps against 60 on the fork. Moving it
  means porting the fork's performance work, and its saves need converting
  between the two layouts
  ([state](../catalog/source-builds/kytyps5-fixed/README.md#demons-souls-not-yet)).
  History: before that there were three: official (the default), the RE Engine
  build for PRAGMATA and the Demon's Souls fork. Steps (paused 2026-11-30; the
  separate build stays): find what PRAGMATA needs
  (switch tests did not repeat and a port left official's hang unchanged; the
  open lead is bisecting official's own history;
  [state](CONSOLE_PREPARATION.md#pragmata-loading-hang-solved-2026-12-03)); port them to current official; check Guilty Gear and TMNT; then try
  Demon's Souls on that build and port what its fork has that it needs.
  Bisecting official did not give a fix (2026-11-30): the hang looks timing
  dependent ([findings](CONSOLE_PREPARATION.md#pragmata-loading-hang-solved-2026-12-03)).
  **Tried 2026-12-02: the RE Engine build does not become the one KytyPS5.**
  Guilty Gear reaches its tutorial fight on it with keys and a right picture,
  but at about 34 fps against 60 on official at the same point (both measured
  that day, the RE Engine run repeated without logging). By the rule agreed on
  2026-11-30 that ends it: official stays the `ps5` default, the RE Engine
  build stays a PRAGMATA-only build, and Demon's Souls keeps its fork (not
  tried, so its save was not put at risk). `MARQUEE_PRAGMATA_BUILD` now picks
  that build for any title of this runner, for later tests.
  Why (KytyPS5's F2/Shift+F2 overlay, same fight, 2026-12-02): CPU bound on
  write tracking, not the card. Write-tracking faults per second: official
  1,375 (60 fps); RE Engine build 80,825 (32 fps; the game's render thread at
  92%); the pull request's base `6aaa533296` 56,645 (25 fps). Turning off the
  pull request's memory changes (`KYTY_X_NO_RESIDENT`, `KYTY_X_NO_WHOLE_FAULT`)
  changed nothing. So the cost comes from the old base: official cut it in
  its 609 later commits (several rework write tracking and BDA uploads, for
  example `704357ab`, `79a04b9a`, `e5c35553`), which the RE Engine build
  lacks. This supports porting PRAGMATA's fix to current official over
  widening the RE Engine build. The recipe also builds without the official
  release's link-time optimisation (`CMAKE_INTERPROCEDURAL_OPTIMIZATION`), a
  smaller difference.
  **Solved 2026-12-03: TMNT ignored every key at its title screen**, on the
  release and the RE Engine build. The game polls the user service before
  initialising it. Official answered that first poll with the user's login, so
  the game tried to seat the user before its player slots existed ("Couldn't
  assign user 1000 to player slot!") and never opened a pad. Patch
  `user-service-init.patch` in
  [kytyps5-fixed](../catalog/source-builds/kytyps5-fixed/README.md) answers "not
  initialised" until then, as the console does. On it TMNT reaches fighting in
  the first level at 60 fps, and Guilty Gear and PRAGMATA are unchanged.

  PRAGMATA itself is checked to the lobby after the first corridor (about
  10–12 fps); its saves and sound are unchecked.
  Gran Turismo Sport is a **PS4** game, so its fix belongs to shadPS4, not
  KytyPS5. The same rule applies there: its fixes and The Last Guardian's are
  now one build (`shadps4-ngs2`, 2026-11-30); official and `order1886` remain.
  **Moved to it, 2026-12-03:** Bloodborne, The Last of Us, Red Dead Redemption
  and KOF XV (each played to gameplay on it), besides The Last Guardian and
  GT Sport. **Stray moved too (2026-12-05, revision 6):** its first-load hang
  came from Marquee's GT patch (fixed in revision 3); its opening stall was a
  lost wake-up in shadPS4's `SxLock` under Fedora 44's libstdc++, fixed by
  polling ([notes](../catalog/source-builds/shadps4/README.md#strays-freeze-a-lost-wake-up-marquee-sxlockpatch-revision-6-2026-12-05)).
  Revision 6 also gives GT Sport's races their right colours and fixes the
  texture cache bugs that froze the PC.
  **How versions move (owner agreed, 2026-11-30):**
  - One fixed upstream commit per emulator plus small, separate patches. Not a
    permanent split: moving means applying them to newer code and testing it. A
    patch is dropped once upstream fixes the same problem.
  - Update when a game needs it, and look at upstream about once a month so the
    gap stays small. A look need not end in an update.
  - A new build is built beside the one in use and replaces it only if every
    game on that emulator starts, reaches gameplay with a right picture and no
    card faults, and is no worse than before. A flaky result is repeated. Saves
    are backed up first, and the previous build is kept for going back.
  - A title-only build is a temporary exception that records why it exists and
    what would end it. Keeping several builds is allowed, but each one is
    updated and tested separately; a game is not forced onto a shared build
    that runs it worse.
  - Kept builds are not frozen. Podman only builds the PS4/PS5 emulators
    (mGBA, FBNeo, melonDS and BlastEm do run in their image); the built
    programs run on the host, against the NVIDIA driver and Fedora libraries,
    so a driver or Fedora upgrade can break any of them. Recipes pin the
    emulator commit and patches, not every package in the build image, and a
    rebuild needs the source still online: keep working builds rather than
    counting on rebuilding them. Separate builds can share saves (the patched
    shadPS4 builds share with official; the KytyPS5 builds share one state
    folder).
  - Missing: saved per-game tests (reach a known screen, compare the picture,
    record faults and frame rate). Today play checks are driven and judged by
    hand. Tests will not cover later levels or how things sound.
  - Order (owner, 2026-11-30): PRAGMATA on one KytyPS5 first; then shadPS4
    (write its tests, record the released build, move its games to the patched
    build if they pass; done 2026-12-03, Stray 2026-12-05); then The Order: 1886.
  - The Order's runner is not a shadPS4 install or a plain fork: its
    [README](https://github.com/JulioCacko/The-Order-1886_pc) describes the
    game's own code on the PC's processor, the PS4 system interfaces rewritten
    for this title and a video core derived from shadPS4 (source published,
    GPL-2.0-or-later). Tried on the patched shadPS4 (2026-12-13): it stops
    about 31 s in. Compute shader `0x804aeead` takes a texture descriptor's
    offset from a branch (`Phi`), which the SRT walker
    (`flatten_extended_userdata_pass.cpp`) cannot follow, so the descriptors read
    are garbage: first an impossible tile mode (rejecting it gets past that),
    then a failed image allocation. The port does not follow that branch either
    (its `docs/order1886-runtime-status.md` lists it as unresolved); it copes
    with descriptor checks, guards and FMask work spread over its graphics code
    (about +17,700 lines in `video_core` against this source). That is not a
    small move, so The Order stays on the port.
- **TEKKEN 8 (PS5)** cannot run: both downloads have zeroed program files.
- **Controllers (owner asked, 2026-11-30).** None is connected or tested. The
  KytyPS5 and The Order sandboxes pass `/dev/input` but not `/dev/hidraw`, so
  DualSense features that SDL reaches over HIDAPI are likely missing there; check
  with a real pad.
- **Xbox 360:** the only entry still stopping before gameplay is the Dreamcast
  Collection disc menu: it receives A and Start (logging build, 2026-11-29) and
  ignores them; upstream `1650ca7` behaves the same. Its games are separate
  library entries. Arcade packages run as trials under Xenia's default
  `license_mask = 0`; for the four from that disc the owner turned full mode on
  in per-game files ([console preparation](CONSOLE_PREPARATION.md#xbox-360-arcade-full-mode-and-pop-ups-2026-11-29)).
  Packages with separate data files are not supported.
- **Packages that carry their setup (owner goal, 2026-11-30).** Done: packages
  name the builds a title needs, and Add games, the game page, package import and
  `marquee setup` report or set up the emulator and build
  ([game setup](PORTABLE_PACKAGES.md#game-setup)). Open: a setup run from the
  app with a real build, starting setup from a package import, progress and
  cancel; title settings and key bindings inside the package.
- **One folder per game (owner, 2026-12-13):** every console game under
  `library/<platform>/`, shaped like a package, with no leftover links.
  Done 2026-12-13, including descriptions and settings in each game folder ([layout](STORAGE_LAYOUT.md#target-one-folder-per-game-owner-2026-12-13)).
- **One way to add games:** `marquee add` and the app's Add games window
  (desktop and browser) identify and add files, game folders and download folders
  ([intake](INTAKE.md#adding-games-one-entry-2026-11-30)). Open, in order: the
  desktop's pickers and drop tried by hand; BIOS and Windows routes; merging the
  reviewed preparation route (still under Downloads); manager jobs with progress,
  cancel and history; an inbox folder; naming an archived disc before unpacking.
  PS4 base games and PS5 debug packages unpack through Add since 2026-12-10
  ([packages](INTAKE.md#ps4-and-ps5-packages-2026-12-10)); PS4 updates and
  add-ons do not.
- **Setup still done by hand:** PSN `.pkg` conversion (PSP1), Switch update/DLC
  filing (NSW1), PS4 updates and add-ons, Wii U archives (WIIU1), Vita dump or
  `.pkg` installs (VITA1).
- **Game packages:** export and import work from the CLI and the app
  ([packages](PORTABLE_PACKAGES.md)). Open: launching an imported game in a second
  library (MP2), job progress and cancel.

### 2. Windows games through Wine/Proton

Marquee already runs Windows games with a pinned umu-launcher and its own Proton
copies, without Lutris ([Windows runner](LAUNCHERS.md#windows-games-without-lutris-2026-11-28)).
On 2026-11-29 all 8 Windows games checked and all Ren'Py games booted
([boot checks](LAUNCHERS.md)); EA App, Epic and Purple open to their sign-in
pages (2026-12-10), which are left to the owner. Next: play past the menus, then `winecfg` and installers in the app. Proton selection is
automatic ([Windows runner](LAUNCHERS.md)). This work is the base for C1 in the
feature plan. Windows and Ren'Py games are not packaged (owner, 2026-11-28).

### 3. Stores, later

Steam first, then Epic, then GOG ([store milestones](#store-milestones-retained)).

### Work that needs no owner (order, 2026-11-29)

Checked with hidden play checks, tests and builds. Finished items leave this list;
their result goes to the registry or the owning guide.

1. **Keyboard under a Russian layout.** Checked 2026-12-10 (`us,ru` with Russian
   active; `headless-drive.py` step `layout us,ru:1`). Keys work in shadPS4,
   KytyPS5, DuckStation, Vita3K, Ymir and the Demon's Souls build; they are
   ignored by RPCS3, PCSX2, PPSSPP, RMG, Azahar and melonDS. Dolphin, Eden,
   Xenia, BlastEm, Flycast unclear. A preload library that pins the first layout
   fixed RPCS3 (prototype `~/.cache/marquee-builds/perf/libmarquee-uslayout.so`);
   Azahar, RMG, melonDS, PCSX2 not retested with its fix, PPSSPP (SDL) needs
   another way. Not wired into Marquee yet.
2. **Windows games past the menus**, leaving sign-ins alone.
3. **App during a command-line launch:** no library error while `marquee launch`
   runs.

### Waits for the owner

- **Play and judgement:** Demon's Souls played to a point where it saves, then
  reloaded; sound in
  The Order, The Last Guardian, Demon's Souls, TMNT and Guilty Gear.
- **Hands or hardware:** Stop on a frozen game (STOP1), a finished DriveClub
  race through Install and Play (DC1; the owner has driven in it), Shipwright's
  first launch (PATCH3), Pacific Rift add-on licences, any controller check.
- **Licence screens:** accepted for the owner during checks (owner,
  2026-11-29); sign-ins and purchases are not.
- **Decisions:** the Trash (72 GB, including the owner's own files and the old
  game archives moved there); a second copy of Demon's Souls (87 GB) as a
  package; accounts and purchases.

### Parked

- **PS5, AnyPS5.** Not wired. AnyPS5 (a relinker, not an emulator: it turns a
  decrypted PS5 program into a Linux program) was read, not run (2026-11-29,
  commit `06f1bef`). The owner's Demon's Souls (PPSA01342 1.005) has a
  decrypted program and modules, and this PC meets the stated requirements.
  The project's own thread (discussion 1283) does not report it playable. On
  the same CPU and GPU as this PC and the same version, a Windows report with
  its author's fork (2026-10-11) had about 38 fps in the opening video and 37
  fps in the menu at 4K, then hung at New Game, Continue Offline. For the same
  version, a Windows RTX 3080 user needed `ANYPS5_PRESENT_MODE=immediate` to
  get past two frames, then saw 9-14 fps in menus and under 1 fps in character
  creation; other versions and unmerged builds report about 1 fps in play. A
  converted game runs unsandboxed with the user's permissions (their
  documentation), so any runner here would need a sandbox like `order1886.sh`
  with no network. Speed leads, unmeasured here: thread priority (about 15% in
  one Linux test), lower render resolution, background shader compilation, and
  a patch making the game's own busy-waiting job threads sleep (one tester on
  a 6-core CPU, another version and unmerged changes: about 1.1 to 2.4 fps).
  Trying any of it needs the owner's go-ahead to run AnyPS5.
- **PS5 in general.** Besides the Demon's Souls fork, the official KytyPS5 is
  the default PS5 runner (2026-11-29); TMNT: Shredder's Revenge reached gameplay
  on it ([console preparation](CONSOLE_PREPARATION.md#ps5-games-kytyps5-2026-11-29)).
  Games need a decrypted folder. KytyPS5's own list on
  2026-11-29: 550 reports of 528 titles, about 62% "in game" on Windows (488) and
  on Linux (59); testers' reports, mostly not saying how well it plays. The
  Demon's Souls fork is tuned for that game alone. Each other game needs its own
  test.
- **Streaming and phone play** (HL1, HL2, ST5, ST6). What works today is in
  [headless streaming](HEADLESS_STREAMING.md) and [streaming](STREAMING.md);
  controller acceptance also waits for hardware.
- **Films, and one TV app for games, films and music** (owner, 2026-12-23):
  films play on this PC, with posters, popular titles and subtitles. The app for
  TVs and phones shows films, series, music and pictures and plays console
  games up to Xbox 360 and PS3 with touch buttons (2026-12-24, Android emulator); a game moves from one
  screen to the other. Next steps: [where to continue](#where-to-continue-2026-12-24).
- **Everything else not listed above:** soundtrack downloads and hosted media,
  metadata enrichment, Quiver catalogue search, remaining ports, the normalized
  identity model, and the manager's live-provider and packaging gates.

## Current implementation versus target

| Area | What exists and what is missing |
| --- | --- |
| Shared application | Rust core/CLI, Tauri/Svelte desktop, authenticated loopback browser surface, separate `marquee-manager` process |
| Emulator Library Play | Adapters for the systems in `catalog/systems/`, including PS3, PS4, Vita, Switch, Wii U, Xbox, Xbox 360 (disc and Arcade packages); results in the registry, details in [emulators](EMULATORS.md) |
| Windows and Ren'Py | Marquee-run through umu/Proton with automatic discovery in download folders; most imported games are untested; no general installer |
| Native ports | Managed recipes and durable installs; Shipwright accepted live; game-data setup is incomplete for several ports |
| Archive preparation and transfers | Durable reviewed jobs and receipts; local-network torrent transfers only; browser-job bridge with live-provider and packaged delivery open |
| Game packages | `.marquee` export and import from the CLI and the app; bulk export and verify are CLI only |
| Stores | Read-only installed Steam detection; no persistent Steam library or launch; no Epic/GOG |
| Streaming | Native Wolf host and reference viewer; Library Stream for BlastEm and Xenia |
| Legacy bridges | Opt-in read-only Lutris cache bridge and external shortcuts; not store integration |

## Architecture and ownership

```mermaid
flowchart TB
  UI[Marquee desktop / browser / CLI] --> Core[Library / profiles / sessions]
  Core --> Client[Manager client]
  Client --> Manager[Hidden marquee-manager]
  Manager --> State[Jobs / artifacts / receipts / durable outbox]
  Manager --> Workers[Torrent / browser / HTTP / preparation workers]
  Manager --> Setup[Runtime / emulator / port setup recipes]
  Core --> Stores[Store adapters]
  Stores --> Steam[Official Steam client]
  Stores --> Backends[Legendary / GOG adapter and gogdl]
  Manager --> Backends
  State --> Receipts[Idempotent library publication]
  Receipts --> Core
  Core --> Launch[Existing installation launch adapters]
```

The library remains sole writer of `library.db`; the manager owns separate state.
Manager receipts wait durably while the launcher is closed. Adapters declare real
capabilities: a delegated client handoff is not measured download completion,
browser completion is not a torrent event, and a package is not an installation.
See [manager contracts](MARQUEE_MANAGER.md) rather than duplicating schemas here.

## Store milestones retained

[Store implementation handoff](STORE_INTEGRATION.md) owns detailed checklists.
Steam keeps its official client for login/install/update/launch. Epic uses a
Legendary-backed adapter and GOG a direct adapter plus gogdl. Lutris and Heroic
stay optional, never required onboarding.

- **S1:** persist native/Flatpak Steam inventory without damaging existing entries;
  show installed games and launch through the selected client; reconcile install
  handoffs; add authorized owned-library access with honest offline/credential
  states. Do not count a URI helper's lifetime as playtime.
- **C1/E1:** pin helpers/runtime, isolate prefixes, preserve saves, apply tested
  dependency recipes and support direct Epic connection/library/install/update/
  launch. Unsupported pause/resume or authentication operations stay explicit.
- **G1:** verify gogdl capabilities, implement account/library gaps, native/Windows
  selection and the same job/receipt/readiness contract. No Lutris prerequisite.
- **U1:** persist game/edition/product/install/profile relationships incrementally;
  retain favorites, titles, preferred profiles, entitlements and independent saves.
  Never merge editions or store products by title alone.

## Open acceptance gates

Keep these open until observed; fixture or demo success does not close them. A
registry entry covers only the title and behaviour it records.

- PS1/PS2 native saves, relaunch and session accounting; [PS1](PS1.md),
  [PS2](PS2.md), [correction history](CORRECTIONS.md).
- Emulator controller and native-save behaviour, complete Neo Geo set validation
  and runner-specific isolation; [emulators](EMULATORS.md),
  [controllers](CONTROLLERS.md), [console preparation](CONSOLE_PREPARATION.md).
- Purple sign-in and gameplay; [Purple](PURPLE.md).
- Native picker/drop, controller focus, real-collection performance and game
  return; [UI](UI_UX.md), [rendering](DESKTOP_RENDERING.md).
- Torrent interoperability and large-transfer interruption; [torrents](TORRENTS.md).
- Browser restart/attribution and native-host packaging;
  [scraper integration](https://github.com/artsiom-tsaryonau/fmhy-marquee-scrapers/blob/main/docs/MARQUEE_INTEGRATION.md).

## Verification and handoff

For implementation, record exact build/helper/recipe, environment, tests and live
scenarios. Inspect actual schema versions before migration; v4–v7 are allocated.
Preserve current IDs, data paths, firmware, sources, saves and user edits. Never
reset another contributor's changes. Follow the manager cutover/rollback plan.

Run `scripts/check.sh` for broad implementation work, plus process/packaging
acceptance when changing the worker. Documentation-only changes need local link,
consistency and whitespace checks.
