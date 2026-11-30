# shadPS4 with Marquee's patches

One build for the PS4 games that need fixes (runner `shadps4-ngs2`,
`catalog/emulators/shadps4-ngs2.json`): The Last Guardian and Gran Turismo Sport.
Other PS4 games keep the released shadPS4 (The Order: 1886 still has its own).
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
