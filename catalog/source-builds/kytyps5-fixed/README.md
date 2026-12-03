# KytyPS5 with Marquee's fixes (official build)

`build.sh` builds the official commit behind Marquee's pinned release
(`61db2f8`, KytyPS5-2026-11-26) with every `*.patch` in this folder, in name
order (GPL-2.0, like the emulator). It installs the result under
`<data>/builds/kytyps5-fixed/`. The `kytyps5` launcher then uses it for every
title of that runner. Delete the folder to go back to the downloaded release.
Without this build, PRAGMATA falls back to the
[RE Engine build](../kyty-re-engine/README.md) if that one is built. Setup
offers this build for PRAGMATA.

This is the "one KytyPS5, fixes in one place" build from the
[roadmap](../../../docs/ROADMAP.md): the official commit Marquee pins, plus
Marquee's patches in this folder. Drop a patch once official has it, and move
`commit` together with the pinned release in `catalog/emulators/kytyps5.json`.
Raise `revision` in `build.sh` and `catalog/setup.json` with every change, so
setup rebuilds older builds.

| Patch | Fixes |
| --- | --- |
| `depth-dcc-bits.patch` | Demon's Souls exits in character creation: "unsupported sampled depth image" |
| `meta-clear-runs.patch` | PRAGMATA hangs while loading (`Xid 109`) |
| `user-service-init.patch` | TMNT: Shredder's Revenge ignores every key at "Press any button" |

**Checked 2026-12-03 through normal Play (revision 2; revision 3 only adds
`depth-dcc-bits.patch`, which changes nothing for a game that did not exit there):**
- PRAGMATA: title, intro, walking in the first corridor and the lobby, no
  `Xid`. About 10–12 fps there, limited by CPU waits on the GPU, as on the RE
  Engine build.
- Guilty Gear -Strive-: tutorial fight at 60 fps, the same as the release,
  with about 1,400 write-tracking faults/s as on the release.
- TMNT: Press any button, Story, New Game, character select, intro, and
  fighting in the first level at 60 fps.

The build matches the release's settings (Release, clang, ThinLTO); the release
also builds its Qt launcher, which Marquee does not use.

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
  metadata range or with an unsupported compression setting. Next: log that
  texture's descriptor and `ImageInfo::metadata` and compare with the fork.

Report upstream (written by the owner; KytyPS5 asks for human-written issues):
each patch is one function in the emulator (`RenderExecutor::TryConsumeComputeMetaClear`;
`UserServiceGetEvent` with `UserServiceInitialize`; `IsSupportedDepthTextureEncoding`).
