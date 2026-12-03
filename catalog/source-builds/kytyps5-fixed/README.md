# KytyPS5 with Marquee's fixes (official build)

Official KytyPS5 hangs while loading PRAGMATA. `build.sh` builds the official
commit behind Marquee's pinned release (`61db2f8`, KytyPS5-2026-11-26) with
`meta-clear-runs.patch` (GPL-2.0, like the emulator) and installs it under
`<data>/builds/kytyps5-fixed/`. The `kytyps5` launcher then uses it for every
title of that runner. Delete the folder to go back to the downloaded release.
Without this build, PRAGMATA falls back to the
[RE Engine build](../kyty-re-engine/README.md) if that one is built.

This is the "one KytyPS5, fixes in one place" build from the
[roadmap](../../../docs/ROADMAP.md): the official commit Marquee pins, plus
Marquee's patches in this folder. Drop a patch once official has it, and move
`commit` together with the pinned release in `catalog/emulators/kytyps5.json`.

**Checked 2026-12-03 through normal Play:**
- PRAGMATA: title, intro, walking in the first corridor and the lobby, no
  `Xid`. About 10–12 fps there, limited by CPU waits on the GPU, as on the RE
  Engine build.
- Guilty Gear -Strive-: tutorial fight at 59–60 fps, the same as the release,
  with about 1,500 write-tracking faults/s as on the release.
- TMNT: stops at "Press any button", unchanged; it never opens a pad, on the
  release too.

The build matches the release's settings (Release, clang, ThinLTO); the release
also builds its Qt launcher, which Marquee does not use.

## The bug and the fix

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

Report upstream (written by the owner; KytyPS5 asks for human-written issues):
the patch is one hunk in `RenderExecutor::TryConsumeComputeMetaClear`.
