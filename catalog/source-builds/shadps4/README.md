# shadPS4 with Marquee's audio patch

For The Last Guardian only (`catalog/emulators/shadps4-ngs2.json`); other PS4
games keep the released shadPS4. Rebased 2026-11-29 onto upstream `06bff4f`
(`build.sh` holds the commit), which added sampler and mastering voices but not
the custom submixer racks this game needs: unpatched, that pre-release was silent
in 196 s and logged "Custom rack creation is not implemented". With the patch the
game passes the wake-up prompt (the 2026-11-28 build, on the older base, did
not), reaches play, and sound was recorded in 400 of 452 s. Build with
`./build.sh` on Fedora 44 x86_64, then install the runner:
`marquee emulators install shadps4-ngs2`. The build shares saves and settings
with the released shadPS4; running it changed only the config's version stamp.

`marquee-ngs2.patch` (GPL-2.0-or-later, like shadPS4) applies to the pinned
commit in `build.sh` and changes Sony's `Ngs2` sound library:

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
