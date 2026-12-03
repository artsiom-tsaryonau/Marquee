# shadPS4 with Marquee's patches

Marquee's one shadPS4 build (runner `shadps4-ngs2`,
`catalog/emulators/shadps4-ngs2.json`): The Last Guardian and Gran Turismo Sport
need its patches, and Bloodborne, The Last of Us, Red Dead Redemption and
KOF XV moved to it on 2026-12-03 after each was played to gameplay on it.
Stray stays on the released shadPS4 (below); The Order: 1886 still has its own.
The runner has the released shadPS4's per-game settings as seeds; its launcher
copies any the shared folder lacks.
Build with `marquee setup ps4 <title-id>`, the game's page, or `./build.sh` on
Fedora 44 x86_64. `build.sh` holds the upstream commit (`8317cf4` since
2026-11-30) and a revision number; raise it, also in `catalog/setup.json`, when
the commit or a patch changes, so an older build counts as missing.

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

`glare-attempt.patch` is **not applied**: it removes the red tint of races but
faults the card in most runs.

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

## Stray stays on the release

Checked 2026-12-03, Stray (`CUSA24899`) driven from Play to the opening:

| Build | Result |
| --- | --- |
| Released v0.21.0 | Opening alley, the cat walks and turns |
| Revision 2 | Hangs on the first load (all threads asleep) |
| Upstream `8317cf4`, no patches | Loads to the alley; of two longer runs, one crashed (the game's main thread: `access violation at 0x12cde45, read from 0x7508`; the picture freezes and one thread spins) and the other showed only a black picture |
| Revision 3 | Loads; the same crash in 2 of 2 longer runs |

The crash happens without Marquee's patches, so it comes from upstream changes
after v0.21.0. A guess, not tested: shadPS4's own Ngs2 sound library, which was
implemented in that span and which Stray uses even though its folder of dumped
modules has Sony's. Retest when the build moves to a newer upstream.
