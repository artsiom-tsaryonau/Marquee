# KytyPS5 for PRAGMATA (RE Engine pull request)

Official KytyPS5 hangs while loading PRAGMATA. The unmerged
[pull request 1495](https://github.com/KytyPS5/KytyPS5/pull/1495), head
`989c5dcf2e`, gets to gameplay. `build.sh` builds it with `linux.patch` (GPL-2.0,
like the emulator: one missing include, two library names) and installs it under
`<data>/builds/kyty-re-engine/`.

The `kytyps5` launcher then uses it for `PPSA02530` only. Every other game stays
on the official build. Delete that folder to go back. It is unreviewed third-party
code and runs in the same sandbox: no network or home folder, game read-only.

Drop it when the official build gets PRAGMATA to gameplay. It is 609 official
commits behind its replacement point (2026-11-30), so do not widen it to other
games without checking them. Why the official build hangs is still not known
([investigation](../../../docs/CONSOLE_PREPARATION.md#pragmata-loading-hang-open-investigation-2026-11-30)).

For a test, `MARQUEE_PRAGMATA_BUILD=<folder>` (with `kyty_emulator` and
`assets/`) makes the launcher use that folder for one run, for any title of the
`kytyps5` runner (to try other games on this build). Normal Play never sets it.

Experiment patches (GPL-2.0, not used by any build here):
`narrowing-switches.patch` (on `989c5dcf2e`: `KYTY_X_NO_RESIDENT`,
`KYTY_X_NO_WHOLE_FAULT`, `KYTY_X_NO_BDA_EXIT`) and `official-port-attempt.patch`
(on official `61db2f8`: `KYTY_X_BDA_WINDOW`, `_RUN`, `_WHOLE_FAULT`, `_PIN`; it
did **not** fix the hang; single switch runs did not repeat). Switches go in `<data>/kytyps5/user/options.env` as
`NAME=1`.
