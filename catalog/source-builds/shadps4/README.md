# shadPS4 with Marquee's audio patch

**Experimental.** For The Last Guardian only
(`catalog/emulators/shadps4-ngs2.json`); other PS4 games keep the released
shadPS4. With it the game has sound, but its one complete run through Marquee
stayed at the wake-up prompt (see `docs/ROADMAP.md`). Build with `./build.sh` on Fedora 44 x86_64,
then install the runner: `marquee emulators install shadps4-ngs2`.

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

It also fixes a header that defined two variables. The playing and paused flag
values, the compressed-block sample counting and VAG channel interleaving are
assumptions that no test has confirmed by ear. Measured 2026-11-28: sound in
402 of 444 seconds, peak 0.0 dBFS with a trace of clipping.
