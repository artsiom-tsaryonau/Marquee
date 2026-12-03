# KytyPS5 for PRAGMATA (RE Engine pull request)

**Superseded 2026-12-03** by [kytyps5-fixed](../kytyps5-fixed/README.md): the
official build with a one-hunk fix for the hang. The launcher uses this build
only when `kytyps5-fixed` is missing. Once that one is built, this folder can be
deleted.

Official KytyPS5 hangs while loading PRAGMATA. The unmerged
[pull request 1495](https://github.com/KytyPS5/KytyPS5/pull/1495), head
`989c5dcf2e`, gets to gameplay. `build.sh` builds it with `linux.patch` (GPL-2.0,
like the emulator: one missing include, two library names) and installs it under
`<data>/builds/kyty-re-engine/`.

The `kytyps5` launcher then uses it for `PPSA02530` only. Every other game stays
on the official build. Delete that folder to go back. It is unreviewed third-party
code and runs in the same sandbox: no network or home folder, game read-only.

It is 609 official commits behind (2026-11-30), and it runs Guilty Gear at about
34 fps against 60 on official, so it was never widened to other games. Why the
official build hangs and how it was fixed is in the
[investigation](../../../docs/CONSOLE_PREPARATION.md#pragmata-loading-hang-solved-2026-12-03).

For a test, `MARQUEE_PRAGMATA_BUILD=<folder>` (with `kyty_emulator` and
`assets/`) makes the launcher use that folder for one run, for any title of the
`kytyps5` runner (to try other games on this build). Normal Play never sets it.

Experiment patches (GPL-2.0, not used by any build here):
`narrowing-switches.patch` (on `989c5dcf2e`: `KYTY_X_NO_RESIDENT`,
`KYTY_X_NO_WHOLE_FAULT`, `KYTY_X_NO_BDA_EXIT`) and `official-port-attempt.patch`
(on official `61db2f8`: `KYTY_X_BDA_WINDOW`, `_RUN`, `_WHOLE_FAULT`, `_PIN`; it
did **not** fix the hang; single switch runs did not repeat). Switches go in `<data>/kytyps5/user/options.env` as
`NAME=1`.
