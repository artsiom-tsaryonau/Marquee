# shadPS4 with Marquee's patches

Marquee's one shadPS4 build (runner `shadps4-ngs2`, revision 15,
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

## Gran Turismo Sport races at full speed (`marquee-gt-cores.patch`, revision 15, 2026-12-13)

Update 1.69 raced at about 40% of real time with the graphics card idle. It
started 63 job threads (1.00 starts six), which kept about 25 host cores busy.
The count comes from the game's own `libc.prx`: the bits of the current
thread's affinity mask, less one, and shadPS4 answered 64 for a thread without
an explicit mask. For this title the answer is now the console's seven cores.
Measured on an RTX 5090 and a Ryzen 9950X3D at Northern Isle, race clock over
real time: 0.41 with 63 threads, 0.99 with six.

With fewer threads a new car's thumbnail starts before the car has loaded: the
game draws the outline pass but not the colour one and stops on
`thumbnail_functions.ad:473` (file too small; the error box cannot be
dismissed). 11, 15, 31 and 47 threads all did this. The lookup of the missing
thumbnail now waits 6 s, once per new car. Other titles are not changed: the
64-core answer is wrong for them too, but they were not tested with seven.

## Gran Turismo Sport update 1.69 starts (`marquee-gt169.patch`, revision 13, 2026-12-10)

A timing bug in the game's boot script; the fix applies only to CUSA02168 1.69.
Revision 14 drops the thumbnail workaround of revision 13: the thumbnails were
blank because the picture never came back from the GPU, which the game's
`readback_linear_images_enabled` setting (seeded for CUSA02168) fixes. It also
brings back the car previews. Cause and result in
[console preparation](../../../docs/CONSOLE_PREPARATION.md#gran-turismo-sport-ps4-2026-11-30).

## Uncharted 4 reaches gameplay (`marquee-exec-write.patch`, revision 12, 2026-12-10)

CUSA00917 (1.00) boots and runs its menus on the released shadPS4 0.21.0, which
closes while loading the first level (`resource_discover_pass.cpp:289`). On this
build it needs two things: precise GPU readbacks (seeded; without them the game's
own assert in `meshraycaster.cpp` fires, its ray tests reading stale results), and
the patch: a shader writes one 32-bit half of EXEC, which the recompiler did not
accept as a destination. With both: the opening boat chase (accelerating and
steering), the crash into the sea and swimming underwater, with sound.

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
race-start freeze was a separate bug, fixed in revision 8 (below). Stray boots to
its menu with sound.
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

### Races hung at the start: stopped voices stayed "in use" (`marquee-ngs2.patch`, revisions 8 and 9, 2026-12-09)

Until revision 8 most scripted tries froze on the pre-race screen right after
Start (4 of 4 valid tries on revision 7). Pressing Start makes the game unload
the menu music (sound bank `GTS_Menu_BGM25`): its thread `ZYWAP` sends a stop to
the bank's sound instance every 100 passes and polls, with a 1 ms sleep, until
the bank's reference count (`+0xbc`) is 0. Each playing music voice holds one
reference, and the game releases a voice only once Sony's sound library NGS2
reports it no longer in use: its voice table (`0xc8`-byte slots polled at guest
`0xbc5012` through `sceNgs2VoiceGetState`) marks a slot finished (`0x100`) when
the in-use flag (`0x1`) drops. Marquee's NGS2 cleared that flag only on a Kill
event, never after Stop, so the stopped music voices never finished and the poll
never ended. At a freeze 202 of the game's 256 voice slots were still held.

Fix (revision 8): a sampler voice is reported not in use once a Stop event has
stopped it (Play or a new Setup makes it in use again). Every scripted try that
reached the pre-race screen then started the race (5 of 5, lap timer running,
sound throughout).

Revision 9 (2026-12-10) also reports a voice that has played to the end of its
waveform blocks as not in use (only once it has rendered, so a voice told to play
before its first block is not retired). Without it the voices of finished sounds
are never released: on revision 8, 240 of the 256 slots were held 30 s into a
race and stayed there; with it, about 110 (sounds that really play, such as
engines). Revision 8 left this part out because The Last Guardian went silent in
2 of 3 boots with it, but those checks were broken by AirPlay (see
`scripts/play-check.sh`: the private sound server had found a MacBook on the
network and some games played to it); with that fixed it had sound in 3 of 3.

How it was found (2026-12-06 to 12-09; the dead ends, briefly): audio output
timing, PSN replies taking 500 ms like a console's, a mutex deadlock breaker and
the sound loader's file reads all changed nothing. The game threads blocked on
`ZYWAP`'s mutexes were a symptom. Hardware watchpoints on the count's guest
address caught the music's reference taken by the play command (guest
`0xbbe970`, called from `0xb9b640`) and never released, and a memory scan at the
freeze found the four holders: sound instance `0xc22`, a sequencer track and
its voice node. The instance had seen the stop (flag `0x40` at `+0x138`) and its
track was finished; the voice node waited for NGS2. (shadPS4 also maps direct
memory a second time at a host address, so a watchpoint on the guest address
misses host-side writes.)

The dark-screen variant (`marquee-avplayer-eof.patch`, revision 11, 2026-12-10):
the game opens a second intro clip, `/movie/m040.mp4`, through the video player.
At the end of a file the demuxer thread sets an end flag, notifies once and joins
the decoder threads; the clip's stop event follows. In the stalled runs the video
decoder never exited, so the demuxer never finished and the game waited on a dark
screen (seen twice in about 40 scripted runs, once on a flat dark-green frame 23 s
into a boot). Two waits could miss the end: a decoder waiting for a packet woke
only for a packet, and the video decoder waiting for a free frame buffer woke only
when the game freed one, which it does not once it stops taking frames. The packet
waits now also wake at the end, and at the end of the file the video decoder gives
up on a buffer after 2 s and drops the clip's remaining frames. Four scripted races
on it ran through both clips; the stall could not be forced (starving the clip of
buffers made the game stop it itself), so whether it is gone will show over time.

### Performance notes (2026-12-06)

Measured in a race on Dragon Trail (RTX 5090, Ryzen 9 9950X3D): 24 to 48 fps
with hitches, menus a steady 60. Neither side is saturated: the GPU about 26%
busy, shadPS4's GPU command thread (`GpuComm`) about 63%. A `perf` profile of
that thread: 22% of its time in `Image::GetBarriers`. Once part of an image is
in another layout, every later transition walks all its mip levels and layers
one by one; GT Sport has images of 2048 layers x 7 levels, and the loop went
through 733 million entries in 2 seconds. A rewrite that keeps runs of layers
in one state (one barrier per run, same barriers as before),
`marquee-barrier-runs.patch`, is applied from revision 10 (2026-12-10). Measured
in 4-minute Dragon Trail races with fps logging, alternating builds: 25.7 and
28.6 fps without it, 35.8, 36.4 and 33.2 with it (about 29% faster), and fewer
seconds with a frame over 50 ms (163 and 169 against 118 to 138). One patched
boot froze on a flat dark-green frame 23 s in; its log shows the video-clip stall
above, not this patch. Bloodborne, The Last of Us, inFAMOUS Second
Son, The Last Guardian, Stray, Red Dead Redemption and KOF XV boot and render as
before on revision 10. On Red Dead Redemption (2026-12-06) it made no difference:
that game holds its own 30 fps cap.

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
