# KytyPS5 with Marquee's fixes (official build)

`build.sh` builds the official commit behind Marquee's pinned release
(`d3e3251`, KytyPS5-2026-12-04) with every `*.patch` in this folder, in name
order (GPL-2.0, like the emulator). It installs the result under
`<data>/builds/kytyps5-fixed/`. The `kytyps5` launcher then uses it for every
title of that runner. Delete the folder to go back to the downloaded release.
Without this build, PRAGMATA falls back to the
[RE Engine build](../kyty-re-engine/README.md) if that one is built. Setup
offers this build for PRAGMATA and ASTRO BOT.

This is the "one KytyPS5, fixes in one place" build from the
[roadmap](../../../docs/ROADMAP.md): the official commit Marquee pins, plus
Marquee's patches in this folder. Drop a patch once official has it, and move
`commit` together with the pinned release in `catalog/emulators/kytyps5.json`.
Raise `revision` in `build.sh` and `catalog/setup.json` with every change, so
setup rebuilds older builds.

| Patch | Fixes |
| --- | --- |
| `00-upstream-prs.patch` | Upstream PRs #2740, #2802, #2822 and #2931, not merged there on 2026-12-23: read-backs of GPU memory that do not hold up the frame, and other fixes for ASTRO BOT. Applied first; drop each part once official has it |
| `avplayer-close-race.patch` | TMNT: Shredder's Revenge sometimes closes the emulator when its intro video is skipped: the game closes the video player while its own audio thread still asks whether the player is active, and the emulator read the freed player (a fault in `pthread_mutex_lock` from `AvPlayerIsActive`, thread `av_audio_output_thread`). Handles now stay valid while a call uses them; a closed handle reads as null |
| `depth-dcc-bits.patch` | Demon's Souls exits in character creation: "unsupported sampled depth image" |
| `meta-clear-runs.patch` | PRAGMATA hangs while loading (`Xid 109`) |
| `shake-key.patch` | ASTRO BOT asks to shake the controller, which a keyboard cannot: holding V shakes it |
| `thread-dispatch-on-gpu.patch` | PRAGMATA's frame rate: about 1,100 times a second the emulator read an indirect dispatch's thread counts back to the CPU, draining the GPU each time |
| `user-service-init.patch` | TMNT: Shredder's Revenge ignores every key at "Press any button" |

Revision 8 (2026-12-23) moved from `61db2f8` to `d3e3251` and dropped
`mip-view-past-max.patch` and `read-protected-pages.patch`, whose fixes the new
base and the merged PRs contain.

`game-patches/<title id>-<version>.json` changes one game's program in memory,
for exactly that title and version; the launcher passes it as `--game-patch`. The
game's files stay as they are.

**Checked 2026-12-23 (revision 8), hidden runs:**
- ASTRO BOT: 6 of 6 runs of 110 s passed the opening, and two runs of 400 s
  reached play, at about 57 fps.
- TMNT 60 fps, Guilty Gear 59–60 fps, as before.
- PRAGMATA: @PRAG@
- No `Xid` in any run.

**Checked 2026-12-03 through normal Play (revision 4):**
- PRAGMATA: title, intro, walking in the first corridor and the lobby, no
  `Xid`. 12–15 fps there, about 14 on average (10–12 before revision 4).
- Guilty Gear -Strive-: tutorial fight at 58–60 fps, the same as the release.
- TMNT: menus to character select at 60 fps. Fighting in the first level was
  checked on revision 2; revision 4 changes only thread-dimension indirect
  dispatches.

The build matches the release's settings (Release, clang, ThinLTO); the release
also builds its Qt launcher, which Marquee does not use.

## ASTRO BOT: command buffers too small

The game records its drawing into five command buffers of a fixed size (7, 7, 4,
4 and 6 MB) and stops with "There are too many objects/batches in this scene"
when one is full. On this emulator they fill up in the opening, in the threads
`Draw Shadow` and `Draw Geometry`. It looked like a null write at guest pc
`0x9004a020e`, which is that assert. Why they need more room here than on the
console is not known. The game patch doubles all five.

Open: one earlier run stopped on an empty file name in the thread
`GfxModelStreamerThread` (guest pc `0x90706b5be`), seen once.

## PRAGMATA: a skipped clear

To save work, official replaces a compute dispatch with a metadata clear when
one of its written buffers starts at an address registered as a render target's
compression metadata. It records "this surface is cleared" and skips the
dispatch. The registry keeps an address after the game has reused that memory
for something else.

PRAGMATA allocates a small GPU work queue (512 slots and 4 counters) from
transient memory that render targets also use. It clears the queue with a
compute shader, then runs a job that drains it. Now and then the allocator puts
the queue on an address still registered as metadata. Official then skips the
clear, the job starts on leftover pixel bytes (an active-worker count of about
1.8 billion), and it spins until the graphics card times out (`Xid 109`).

The patch keeps the metadata bookkeeping but always runs the shader, as the
console does. The full investigation is in
[CONSOLE_PREPARATION.md](../../../docs/CONSOLE_PREPARATION.md).

The pull request's commit `8cacf9e9` narrows the same shortcut: one store, no
images, inside the metadata range. It can still skip a clear that covers a
whole metadata slice, so this patch does not consume the dispatch at all.

## TMNT: a login event too early

TMNT's own layer polls `sceUserServiceGetEvent` (through its `UserService::Update`)
before it calls `sceUserServiceInitialize`. Official answers the first poll
with the initial user's login. The game then tries to seat user 1000 before its
player slots exist ("ERROR: Couldn't assign user 1000 to player slot!" in the
log) and never opens a pad, so no key works. Official sends the login only once.
On the console, events before initialisation fail with
`SCE_USER_SERVICE_ERROR_NOT_INITIALIZED`, so the login arrives on a later poll.
The patch does the same.

It worked on 2026-11-29 with the same binary and stopped by 2026-12-02. Why it
worked then is not known; the 11-29 log is gone.

## Demon's Souls: not yet

Demon's Souls stays on its own fork (`kyty-demons-souls`). It was tried on this
build on 2026-12-03 with its runner switched for the test only. The fork's save
was backed up to `<data>/backups/demons-souls-save-20261203` and never used: the
two builds store saves differently, so a move also needs a save conversion.
- It boots, runs the settings and the intro at 60 fps, and reaches the title,
  New Game and character creation.
- It then exited with "unsupported sampled depth image". The guest's depth
  texture has bit 22 (DCC alpha position) set beside its HTILE settings, and
  official compares those bits exactly. `depth-dcc-bits.patch` leaves out the
  two colour-only bits.
- With that patch it exits a little later with "invalid color metadata"
  (`image.cpp:644`). A sampled texture is marked DCC-compressed without a valid
  metadata range or with an unsupported compression setting. Official records
  the range from the descriptor's metadata address; the fork binds a null
  texture when that address is 0 or outside guest memory, where official
  exits. Not reproduced in the next run, which printed the state before the
  exit; it depends on timing.
- **Gameplay, 2026-12-03 (revision 4 plus that diagnostic):** title, New Game,
  character creation, the opening cinematic, then walking and using an item in
  the tutorial tunnel. The picture is right. **10 fps**, against 60 on the fork
  at a similar spot: six of the game's job threads at 95–99% CPU (about 97
  ms/frame each), 26,700 write-tracking faults/s, guest GPU about 99 ms/frame.
  The fork's speed comes from its own code (2,244 commits, frame pacing modes,
  shader precompile). The renice of the job threads applies to both builds, and
  `KYTY_RENDER_CPUS` is the only fork-only option. Moving Demon's Souls means
  porting that performance work, not a few fixes.

## PRAGMATA: indirect dispatches converted on the GPU

A wait profile (call stacks of every blocking GPU wait and every submit, 10 s
windows in the first corridor, 2026-12-03) put the emulator's GPU thread at
about 28% blocked. A blocked wait is about 0.07 ms, but each one drains the
GPU and splits the command stream (about 4,000 submits a second). The causes:

| Source | Waits per 10 s |
| --- | --- |
| `DispatchIndirect` in thread dimensions: the CPU reads the guest's thread counts first (`ReadGuestMemory`) | 11,000 |
| Guest CPU reads of GPU-written pages (fault, then download on the GPU thread) | 10,000 on each side |
| Faults from `DrawIndirectMulti` and `WriteData` | about 700 |

`thread-dispatch-on-gpu.patch` brings the idea of the pull request's
`cafef8b5` to official, in a smaller form:
- A one-thread helper pass turns the thread counts into group counts and
  extents, in a GPU ring (head's `threadDispatch.cpp` and
  `gpu_dispatch_threads.comp`).
- The dispatch is then a plain `vkCmdDispatchIndirect`.
- The shader's existing `GetDispatchThreadExtent` reads the extents through a
  64-bit address held in its three dispatch-thread shader-data dwords. This
  uses a new pipeline flag, `dispatch_thread_limit_on_gpu`. Head added a new IR
  opcode and pass changes instead.

Same route, non-LTO builds with the profiler: 12 fps before, 13–14 fps after;
waits per 10 s 34,500 before, 26,900 after. The rest of the frame is mostly the
GPU thread recording about 1,700 draws and 2,250 dispatches a frame, and the
guest's own reads of GPU-written memory.

### What is left in PRAGMATA's frame (2026-12-03, after revision 4)

A fault classifier sorted each guest read of GPU-written memory by the
submission that last wrote it (10 s windows, corridor). About 470 reads a
second land on 55–121 pages of 64 KB, each about once a frame:

| Last writer | Reads per 10 s |
| --- | --- |
| Already finished on the GPU | 4,450 (94%) |
| Still recording | 260 |
| Submitted, not finished | about 7 |

Official still records each read-back into the open command buffer, submits
it and waits for everything queued, so a read of long-finished data waits for
the current frame. Tried, and not kept:
- **`WRITE_DATA` in GPU order** (`BufferCache::WriteMemory`, the experiment's
  `KYTY_X_CP_WRITE` made the default). It removed about 55 waits a second of
  2.2 ms each, but the time moved to the guest's next read: 13–14 fps against
  14.
- **A second queue of the graphics family for finished-writer read-backs.**
  The interval map of write ticks needed three more writers than the obvious
  one before it stopped returning stale bytes:
  - pointer (BDA) stores, counted as writing all memory
  - buffer merges
  - image bytes copied into texel buffers
  With those, main-timeline waits fell from about 27,000 to 4,000–4,600 per
  10 s, but the frame rate fell to 8–12 fps. The copy shares the graphics
  family's hardware, so it waits behind the frame anyway.
- **The same read-back on a transfer-only family** (the copy engine), with
  every buffer created for concurrent sharing: 10–13 fps, waits about 4,400
  and submits about 6,600 per 10 s.
So the read-backs are not what limits the frame: taking them away moves the
time rather than saving it. The GPU thread is busy about 70% of the frame,
recording about 4,000 draws and dispatches. Next: a sampling CPU profile of
that thread. Patches are in `~/.cache/marquee-builds/pragmata-bisect/`
(`readback*.py`, `copyengine.py`, `cpwrite2.py`).

**CPU profile of the GPU thread** (`cpuprof.py`: the thread's CPU-time clock
sampled at 1 kHz with `backtrace`, 10 s windows, corridor, revision 4 at
13–14 fps). The thread is on the CPU only about 41% of the time; the rest it is
blocked, on GPU waits or waiting for the game's threads. Of the samples:

| Cost | Share |
| --- | --- |
| `PrepareBda` before each pointer-using dispatch: write-watch re-protection after uploads (`UpdatePageWatchers<true,false>` → `mprotect`), plus a contended lock | about 9.5% |
| `ObtainBuffer` for written storage buffers: read-watch (no-access) protection (`UpdatePageWatchers<true,true>`) | about 8% |
| Copying read-backs into guest memory (`TryWriteBacking`, 512 KB windows) | about 5% |
| Lifting protection after read-backs (`UpdateProtection<false,true>`) | about 2% |

These are the costs of page-protection write tracking: every page the game
writes, or reads after the GPU wrote it, goes through a fault, a copy and
`mprotect` calls each frame. With dozens of threads, each `mprotect` flushes
the TLBs of every core running the process. Next idea: leave pages the CPU
writes every frame unprotected and upload them each time. That needs care, as
it is the emulator's correctness core.

Also checked: 10 of 10 normal-Play starts of the shared build reached the
title without a device loss (2026-12-03), so the early losses below are tied
to the profiling builds.

Also seen: two of about ten profiled runs lost the device very early (tick
45–46, setup screens), on builds with and without the read-back change. Not
yet looked at.

Report upstream (written by the owner; KytyPS5 asks for human-written issues):
each patch is one function in the emulator (`RenderExecutor::TryConsumeComputeMetaClear`;
`UserServiceGetEvent` with `UserServiceInitialize`; `IsSupportedDepthTextureEncoding`), except
`thread-dispatch-on-gpu.patch`, which is a port of the pull request's `cafef8b5`.
