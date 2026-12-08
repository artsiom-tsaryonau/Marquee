# shadPS4 with Marquee's patches

Marquee's one shadPS4 build (runner `shadps4-ngs2`, revision 7,
`catalog/emulators/shadps4-ngs2.json`): The Last Guardian and Gran Turismo Sport
need its patches, and Bloodborne, The Last of Us, Red Dead Redemption and
KOF XV moved to it on 2026-12-03 after each was played to gameplay on it, and
inFAMOUS Second Son and Stray joined on 2026-12-05.
The Order: 1886 still has its own.
The runner has the released shadPS4's per-game settings as seeds; its launcher
copies any the shared folder lacks.
Build with `marquee setup ps4 <title-id>`, the game's page, or `./build.sh` on
Fedora 44 x86_64. `build.sh` holds the upstream commit (`8317cf4` since
2026-11-30) and a revision number; raise it, also in `catalog/setup.json`, when
the commit or a patch changes, so an older build counts as missing.

## Audio froze when the default output changed (`marquee-sdl-default-device.patch`, revision 7, 2026-12-08)

Gran Turismo Sport stalled at boot (black screen, no sound) in 5 of 5 scripted
runs on 2026-12-08. A thread dump each time: the game's thread reopening its
main audio port spun at 100% CPU inside `SDL_OpenAudioDevice`, holding the SDL
device lock, while shadPS4's audio output threads and SDL's playback thread
waited for that lock. A breakpoint in the loop showed it walking the same three
streams forever: a circular list. Cause: when the default output device
changes, SDL3 moves its logical devices to the new device but did not update
the old list head's back pointer, so closing a stream later left a freed device
in the list. Upstream SDL fixed it in commit `5ff9c11` (2026-07-19); shadPS4's
bundled SDL is from 2026-05-14. The patch is that three-line fix. `build.sh`
now force-resets submodules so it applies on every rebuild.

With it, 6 of 6 scripted runs reached the menus (the boot stall is gone); the
race-start freeze below is unchanged. Stray boots to its menu with sound.
Any game can hit this when the default output changes mid-game (headphones,
PipeWire picking a new default), not only Gran Turismo Sport.

## Motion from the keyboard and mouse (`marquee-motion.patch`, revision 5, 2026-12-05)

inFAMOUS Second Son asks you to hold the controller sideways, shake it and aim
a spray can with it. Upstream's mouse-to-gyro (F6) turns the pad but always
reports gravity straight down, so "sideways" can never be seen.

| Upstream | Patch |
| --- | --- |
| Mouse-to-gyro reports constant gravity | Gravity turns with the pad's orientation, as on a real one |
| No way to hold or shake the pad from the keyboard | `motion_sideways` (default T): a quarter turn to the left while held. `motion_shake` (default G): about 7 shakes a second, 2 g each way |

Both bindings are added to `global.ini` like upstream's hotkeys, so they exist
without hand editing. Real controllers are untouched.

Playing the graffiti in Second Son: F6 (mouse to gyro), hold T; T+G when it
asks to rattle the can; T+O (R2) or T+E (L2) to spray, moving the mouse to aim.
The game ignores slow turns (below about 3 rad/s, presumably to cancel drift),
so aim with quick mouse movements; an analogue stick mapped to gyro could not
aim for that reason. F6 again afterwards. Precise readbacks are also needed
(seeded): without them the camera sticks above Delsin after the shake
([shadPS4 #3274](https://github.com/shadps4-emu/shadPS4/issues/3274)).

## Gran Turismo Sport (`marquee-gt.patch`, 2026-11-30)

| Upstream | Patch |
| --- | --- |
| Every permutation of a shader binds with the first one's resource list, though constant folding can leave different lists. GT Sport then bound a patched-out FMask as a texture and stopped on `Unknown data_format=53` right after display setup | Each permutation keeps and binds its own list |
| A texture descriptor whose format pair has no Vulkan format stops the emulator (`data_format=57 and num_format=12` on entering a menu) | Bound blank with the existing "Rejecting invalid T#" warning |

The first was found by the [GT-Researches fork](https://github.com/LeVonikke/GT-Researches)
(commit `84aa8402`, GPL-2.0) and rewritten here. The second hides a bad
descriptor, it does not explain it. What was seen is in
[console preparation](../../../docs/CONSOLE_PREPARATION.md#gran-turismo-sport-ps4-2026-11-30).

Revision 3 (2026-12-03): a permutation gets its own list only when its
buffers, images, samplers or FMasks differ from the first one's; the others
share it, as upstream does. Giving every permutation its own list (revision 2)
hung Stray on its first load, with every thread asleep. With the narrower rule
Stray loads, and GT Sport still reaches its menu, with one shader
(`0xd0baf2ba`) keeping separate lists.

### Red races fixed, and why the card faulted (revision 6, 2026-12-05)

`marquee-glare.patch` (the former `glare-attempt.patch`) is now applied: races
have their right colours. The faults it seemed to cause, and a freeze of the
whole PC on 2026-12-05, were two texture cache bugs that `marquee-memory-safety.patch`
fixes. They were found by logging every GPU memory binding with its object name
(`VK_EXT_device_address_binding_report`) and asking the driver for the faulting
address (`VK_EXT_device_fault`); that logging is not part of the build.

| Upstream | Patch |
| --- | --- |
| A tiled image's size is counted in bits in 32-bit arithmetic: 16384 x 16384 at 16 bits is 2^32 and wraps to 0. GT Sport's 16384² shadow map (a partially resident depth texture) then never registered in the cache, so every use made another 512 MiB image: more than 100 GiB of video memory was asked for in a minute and the PC froze | 64-bit arithmetic (`tile.h`) |
| A texture descriptor is checked for its start address only. GT Sport binds one read from garbage: 1x15873, 732 layers, 3.7 GB at `0x28600`. Its upload asked for a 4 GiB staging buffer and the copy read past its end: `Xid 31`, copy engine, at exactly that buffer's end (`0x3_2B400000`, the address in every earlier fault) | Descriptors of 64 MB or more must lie in mapped memory, else they are bound blank like other invalid ones (logged once per address) |

`marquee-glare.patch`: the glare chain reads the top-left of a 960x540 target
with 8 levels as 480x270, 240x135 and smaller. Upstream crops only from
one-level images, so each read became a new image filled from stale memory (one
flat value, red when read as R11G11B10). The patch lets a mipmapped image be the
source, gives each crop one level, and does not refresh such a source from
guest memory.

Checked with all three (hidden runs, RTX 5090): an Arcade race on Dragon Trail
in right colours, about 9 minutes of driving and menus, then 13 minutes of the
idle showcase: no `Xid`, video memory steady at 4 to 7 GB. One earlier run
(before the descriptor check) stopped on a black screen with the logo: the
emulated GPU thread waited forever for a readback of memory the GPU had written
(`BufferCache::DownloadMemory` from a page fault during `RefreshComputeKey`).
It was not seen again in four runs; watch for it.

The recipe build (revision 6, without the logging) ran GT Sport for 9 minutes:
menus with the 3D car in the showroom, then the idle showcase; peak video memory
5.2 GB, no `Xid`. Still wrong: in some showcase shots the top-left quarter of
the screen (exactly 960x540 of the 1920x1080 image) shows a darker, different
picture, likely the same crop-from-mipmapped-image path as the glare, read back
into the full image. Not yet looked at. Bloodborne, Red Dead Redemption, KOF XV, The Last
Guardian, The Last of Us and Second Son each booted and drew on revision 6
(2 minutes each, no input).

Showcase check (2026-12-06, revision 6, 24 screenshots 15 s apart after the main
menu): one shot (a car blurring into the next) is visibly broken, not just a dark
quarter: rectangular blocks of the car are repeated at the wrong places and
offsets, the way a stale or partly refreshed cropped copy looks in a blur chain
between two shots. The other 23 are clean. Plausibly the same cropped-read
path as the glare (`RefreshSubrect`); it needs a GPU frame capture to settle.
Also: the showcase froze on a "Loading..." screen after about 5 minutes (the
last 7 shots are identical), so the freeze family is not only the race start.

### Open: races often hang at the start (2026-12-06)

In most scripted tries the game froze on the pre-race screen right after Start
(the baseline revision 6 too; two tries did reach the race). A thread dump at
the freeze: the game thread `ZYWAP` holds a game mutex and polls, with
`sceKernelUsleep(1000)`, until a counter in a sound object (48000 Hz, offset
`0xbc`) drops to 0; it stayed at 4. Two threads (`Zh-b`, a job thread) wait on
that mutex, the `sndx_*` sound threads wait on event flags, and the emulated
GPU is idle. Audio output kept flowing, and replacing every `std::atomic::wait`
based wait with a mutex and condition variable did not help
(`marquee-host-sync.patch`, kept but not applied). What should drop the counter
is not known yet. All of this is the original version 1.00, the only one that
runs: update 1.69 crashes at boot
([console preparation](../../../docs/CONSOLE_PREPARATION.md#gran-turismo-sport-ps4-2026-11-30)),
so whether the update avoids the hang is unknown.

Second look (2026-12-06), revision 6 on 1.00, hung 3 of 3 scripted tries
(Start pressed on the pre-race screen as soon as it is up). With logging on
every event-flag set and blocking wait, and on any `sceAudioOutOutputs` wait
over 2 s:
- The audio output is not the blocker: no wait ever lasted 2 s.
- The sound engine's event flags are nearly silent for the whole run. Only
  `sndx_audio3d_notify` (twice, at start) and `sceSndxLoaderNotify` (once, from
  the job thread `Zh-b`, just before the freeze) are ever set;
  `sndx_stream_schedular_notify` never is. The loader thread woke, went back to
  waiting at once, and the counter stayed at 4.
- So the four sounds are probably never queued for the loader. `Zh-b` sets the
  loader's flag, then blocks on the game mutex that `ZYWAP` holds while it
  polls. Likely a guest race the PS4's strict thread priorities hide (shadPS4
  ignores them). Untested: honouring priorities for the game's threads, or
  logging which thread takes that mutex first.

Third look (same day), six more scripted tries on a build that logs event-flag
sets: one got past Start (the loading screen), two ended on a black screen, three
froze on the pre-race screen. The frozen ones, and only they, show the extra
`Zh-b` signal to `sceSndxLoaderNotify` right after Start; the runs that got
through never signal the loader at all. The loader thread opens no files and
logs nothing after waking, so it likely finds its queue empty or locked. A build
that logs every mutex lock of the sound threads and `Zh-b` slowed the game
enough that the freeze did not show (one try, black screen), so the lock order
is still unconfirmed. Next: log only the mutex that `ZYWAP` holds when it
starts polling, not every lock.

Fourth look (same day), logging only `ZYWAP`'s mutexes and every lock that
blocks on one it holds; one try, which hung. `ZYWAP` is not stuck in one place:
it loops about 1 000 times a second over three sound mutexes, and it holds two
other game-wide mutexes the whole time. The job threads (`Job#4`, `Job#5`) and
`Zh-b` are all blocked on those two, so whatever job should finish the four
sounds' loading can never run, and `ZYWAP` waits for that loading. A deadlock
in the game's own ordering, which a real PS4 evidently avoids by timing. The
mixer thread keeps cycling (blocked on `ZYWAP` only now and then), so audio is
not the cause. Why the game gets there only some of the time is still open; a
workaround would have to change how the game's mutexes behave, so none is tried.

Offline-PSN test (same day). On each run the hang case issues four PSN requests
(`NpRequest_0..3`, all answered "signed out" at once; shadPS4 completes them the
instant they are made, a console answers after a network round trip). A build
that makes each request take 500 ms (poll says "running" until then, wait
sleeps) hung in 5 of 6 scripted tries (the sixth ended on the black screen),
about the same as before, so the completion timing is not the cause. The
signed-out state itself could only be changed with shadNet, which needs a
server.

Mutex deadlock breaker (same day, tried and dropped). A lock-wait watchdog
caught the exact pair at a hang: `Zh-b` waits for a mutex `ZYWAP` holds, and
`Job#4` waits for one `Zh-b` holds. A build that lets a waiter go on without
the mutex once it has starved 3 s while the owner only sleeps in polls (500+
sleep calls) fired in 5 of 6 tries, every time for `Zh-b` against `ZYWAP`
(11 times a run), and no lock wait lasted over 3 s afterwards, yet every one of
those runs still sat on the pre-race screen. So the mutexes are a symptom: what
`ZYWAP` waits for is not something those threads do. Not applied. Next lead:
the sound loader thread, which `Zh-b` wakes just before the freeze and which
then does nothing visible; logging its reads and their results.

Sound loader reads (same day). A build that logs every read, readv and preadv
made by a `sndx_*` thread, run until it hung (4 of 5 tries): not one read in
any run, hung or not. So the loader's wake-up after `Zh-b`'s signal involves no
file I/O of its own; whatever it should finish happens in memory or through
another path (AIO, `libSceFios2` workers), which is the next thing to log.

What the game waits for (2026-12-07, gdb on revision 6). `ZYWAP`'s loop
(guest `0xbbe0d3`-`0xbbe1de`) is the sound engine destroying a sound bank: it
marks the bank stopping (`+0x2c = 2`), sends a stop command for it and its
voices every 100 passes (`0xb975f0`), runs `0xbc4cd0`, mixes one 48 kHz block
itself (`0xb923e0`) only if the global `0x2b8c780` is not -1, sleeps 1 ms, and
repeats until the bank's live-voice count (`+0xbc`) is 0. At the freeze the
bank is `GTS_Menu_BGM25`, the main-menu music, with 4 voices left, and
`0x2b8c780` is -1, so only the separate mixer (`sndx_out_thread`) can retire
them, and it never does. So: pressing Start stops the menu music and the music
never finishes stopping. Why its voices do not end is still open (hardware
watchpoints on the count from boot did not catch the bank's own increments; the
count is raised elsewhere than `0xbbf4d6`/`0xbc08a8`).

The black-screen variant is different and in shadPS4: the game opens a second
clip (`/movie/m040.mp4`) through the video player, the demuxer reaches end of
file at once and the audio decoder finishes, but the video decoder waits forever
for a free frame buffer (the game never takes a video frame), so the demuxer
hangs joining it and the clip never ends. `ZYWAP` waits on a condition variable
(guest `0xbe3b35`) meanwhile.

Revision 7 (2026-12-08): the race-start freeze still happens (4 of 4 valid
scripted tries). The earlier black screens were partly the boot audio stall
above; the video-player stall on `m040.mp4` was seen once and is not fixed.

### Performance notes (2026-12-06)

Measured in a race on Dragon Trail (RTX 5090, Ryzen 9 9950X3D): 24 to 48 fps
with hitches, menus a steady 60. Neither side is saturated: the GPU about 26%
busy, shadPS4's GPU command thread (`GpuComm`) about 63%. A `perf` profile of
that thread: 22% of its time in `Image::GetBarriers`. Once part of an image is
in another layout, every later transition walks all its mip levels and layers
one by one; GT Sport has images of 2048 layers x 7 levels, and the loop went
through 733 million entries in 2 seconds. A rewrite that keeps runs of layers
in one state (one barrier per run, same barriers as before),
`marquee-barrier-runs.patch`, is built but not applied: it is not yet measured
in a race, because of the hang above. Tried on Red Dead Redemption instead
(2026-12-06, 60 s of walking at Armadillo, two runs each): it holds its own 30 fps
cap either way, and the GPU command thread used 52.0 / 51.1% of a core without
the patch and 55.5 / 53.7% with it. No gain there (images with many layers are
a GT Sport thing), so the patch stays unapplied until a GT race can be measured.

## Stray's freeze: a lost wake-up (`marquee-sxlock.patch`, revision 6, 2026-12-05)

The intermittent render-thread stall below was not the emulated GPU. A gdb dump
at the freeze showed shadPS4's `GnmCleanupThread` asleep in
`Common::SxLock::xlock_hard`, inside `std::atomic::wait`, while the lock word
read `0x1`: unlocked. Nobody held the lock; the thread had missed the wake-up.
Everything queued behind it (the GPU command thread, then the game's render
thread) waited with it. Fedora 44's libstdc++ (GCC 16) can lose notifications
in `std::atomic::wait`; GCC has a patch for it,
[PR127757](https://gcc.gnu.org/pipermail/gcc-patches/2026-October/734005.html).

| Upstream | Patch |
| --- | --- |
| `SxLock` sleeps in `std::atomic::wait` until notified | Waits by polling the lock word: spins briefly, then yields, then sleeps 100 µs between looks, so a lost notification costs at most 100 µs |

Before: 2 of 2 runs froze in the opening (revision 4). With the patch: 3 of 3
runs reached the opening alley and kept rendering for the whole test. shadPS4's
guest semaphores use `std::counting_semaphore`, which rests on the same
library code; they are untouched until a hang points there.

## The Last Guardian (`marquee-ngs2.patch`)

The patch was written on upstream `06bff4f` (2026-11-29), which added sampler and
mastering voices but not the custom submixer racks this game needs: unpatched,
that pre-release was silent in 196 s and logged "Custom rack creation is not
implemented". With the patch the game passes the wake-up prompt (the 2026-11-28 build, on the older base, did
not), reaches play, and sound was recorded in 400 of 452 s. The build shares saves and settings
with the released shadPS4; running it changed only the config's version stamp.

Both patches are GPL-2.0-or-later, like shadPS4. `marquee-ngs2.patch` changes Sony's `Ngs2` sound library:

| Upstream | Patch |
| --- | --- |
| Custom submixer racks fail ("not implemented") | Accepted; effect modules are not emulated |
| Submixers ignore every command and pass no sound | Set up, play, stop and mix into the mastering stage |
| A connection to a whole rack is refused | Goes to the rack's first voice |
| Setting a sound up again drops its connections | They stay |
| An empty destination disconnects the port | Ignored: the game sends one right after connecting, and obeying it left every sound unconnected |
| ATRAC9 and VAG sounds are refused | Decoded (ATRAC9 with the bundled LibAtrac9) |
| A sound never reports "playing" | Playing and paused flags |
| An empty batch of sound data is an error | Accepted |
| (ours) A warning for each unimplemented voice parameter | Logged at debug level: 1.17 million lines (146 MB) in one run |

It also fixes a header that defined two variables. The playing and paused flag
values, the compressed-block sample counting and VAG channel interleaving are
assumptions that no test has confirmed by ear.

## Stray and frame pointers (revision 4)

Stray (`CUSA24899`), checked 2026-12-03 from Play to the opening:

| Build | Result |
| --- | --- |
| Released v0.21.0 | Opening alley, the cat walks and turns |
| Revision 2 | Hangs on the first load (all threads asleep) |
| Upstream `8317cf4`, no patches | Loads to the alley; of two longer runs, one crashed and the other showed only a black picture |
| Revision 3 | Loads; crashes in 2 of 2 longer runs |
| Revision 3 built with frame pointers | Opening and walking in 3 of 3 runs, no crash |
| Revision 4 (frame pointers) | Freezes in the opening in 2 of 2 runs, then Unreal's own error: `GameThread timed out waiting for RenderThread after 120.00 secs` |
| Revision 4 + interrupt for RELEASE_MEM select 3 (undoing upstream `3ab91d2b`) | Stray does use select 3, but it still froze in the first run (test stopped there) |

The crash: `access violation at 0x12cde45, read from 0x7508` on the game's main
thread, after which the picture freezes and one thread spins. The code there
walks the frame-pointer chain (`[rbp]` to the next frame, `[rbp+8]` the return
address, up to 100 frames): Unreal Engine recording a call stack. On a PS4 that
chain ends at the thread's start. When shadPS4's own code calls back into the
game, as its Ngs2 library (implemented after v0.21.0) now does with the game's
allocator, the chain continues into the emulator's frames, and a release build
without frame pointers leaves arbitrary values in `rbp` there. The walk then
reads through a garbage pointer.

`build.sh` compiles with `-fno-omit-frame-pointer
-mno-omit-leaf-frame-pointer` (revision 4), so the walk succeeds and the game
reports its real error instead of crashing in the report: **the render thread
stalls** in the opening, intermittently. A gdb dump at the freeze
(`data/play-checks/stray-hang-g1/threads.txt`, not committed): the game's
RenderThread waits on a condition, its RHIThread on a game mutex, its
GnmInterruptThread in `sceKernelWaitEqueue`, and shadPS4's GpuComm thread spins
(about 99% CPU) in `Liverpool::Process`/`ProcessCeQueue`, so the emulated command
processor is waiting on something that never happens. Restoring the interrupt
for RELEASE_MEM select 3 was not enough. Next: log what GpuComm waits on
(WAIT_REG_MEM address/value or the CE/DE counters) at the freeze, or bisect the
118 upstream commits since v0.21.0 (several runs per step: it is intermittent).
The three good frame-pointer runs were luck. Revision 4 rechecked the other six
games to gameplay (2026-12-03). The stall was a lost wake-up in shadPS4's own
lock, not the command processor: fixed in revision 6 (above), and Stray moved
to this build.
