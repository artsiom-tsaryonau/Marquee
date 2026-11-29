# KytyPS5 (Demon's Souls fork) with Marquee's patch

For the `kyty-demons-souls` runner only. `build.sh` builds the commit behind the
pinned release (v20261121) with the release's own settings (x86-64-v3, ThinLTO,
its PGO profile) and installs it to `<data>/builds/kyty-demons-souls/`. The
runner uses it when present and the downloaded program otherwise; delete the file
to go back. A new program prepares its shaders again, so expect first-time
stutter after switching. While a game runs, build with
`BUILD_CPUS="8-15,24-31" BUILD_JOBS=8` (on 2026-11-29 the game's title stayed at
60 fps in the readings taken during such a build).

`marquee-layout.patch` (GPL-2.0, like the emulator):

| Upstream | Patch |
| --- | --- |
| Keys are matched by the character typed, so under a Russian (or other non-Latin) layout letter bindings do nothing | A key that types a non-ASCII character is matched by its place, as a US layout names it. ASCII layouts and typed text are unchanged |

**Status 2026-11-29:** built and installed after a hidden check: physical J
opens and L closes the game's Settings under `ru`, and J opens it under `us`.
After changing the patch or the commit, build with `BUILD_ONLY=1` and repeat that
check before installing.

## Shader precompile

`precompile.sh <game folder>` runs the fork's `precompile-linux.sh` in a sandbox
that can write only `<data>/kyty-demons-souls/user/`, with the
`kyty_shader_precompile` that `build.sh` installs beside the patched emulator.
Close the game first; running it again resumes. `--cpus 2-15,18-31` leaves two
cores for the desktop. Run it again after changing the program or the graphics
driver.
