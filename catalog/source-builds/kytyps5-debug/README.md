# KytyPS5 hang hunting (debugging only)

`hang-hunt.patch` (GPL-2.0, like the emulator) applies to the official KytyPS5
at commit `61db2f8`. It is for finding what hangs the graphics card, and no
Marquee runner uses it. It keeps symbols (line tables, no strip) and, when
a submission is not finished after 8 s, prints `HANG-WAIT` and every draw and
dispatch in that submission with its shader hash.

| Variable (in `<data>/kytyps5/user/options.env`) | Effect |
| --- | --- |
| `KYTY_LOOP_GUARD=<n>` | Workaround and probe: a compute shader returns once any one of its loops passes `n` iterations in an invocation (65536 got PRAGMATA to gameplay). Its results are then incomplete. Which loops were cut is printed only with `--vulkan-validation --spirv-debug-printf` and keep-going on |
| `KYTY_HANG_SPLIT=1` | Submit each draw and dispatch alone, so a hung submission names one |
| `KYTY_SKIP_CS=0x<hash>` | Leave one compute shader out (first 5 are logged) |
| `KYTY_VALIDATION_KEEP_GOING=1` | With `--vulkan-validation`: print each message once, do not exit |
| `KYTY_FORCE_COHERENT=1` | Experiment: mark all buffer access coherent / volatile |
| `KYTY_BDA_MISSING_ONES=1` | Experiment: an unbacked page reads as all ones in every shader |

Build: the Demon's Souls fork's build image plus `libXtst-devel` (and
`spirv-tools` for `spirv-dis`), with `-DKYTY_BUILD_LAUNCHER=OFF
-DCMAKE_LINKER_TYPE=LLD -DCMAKE_{C,CXX}_FLAGS=-gline-tables-only`, target
`kyty_emulator`. To run it through Marquee, put a wrapper script in place of
`<data>/runners/kytyps5/current/kyty_emulator` that runs the debug program from a
subfolder (with a link to `assets/`), and **put the official program back
afterwards**. Shaders are only dumped with `--graphics-debug-dump
--shader-log-direction File --shader-log-folder /state/<folder>`, and only when
compiled fresh: move the title's files out of `_PipelineCache` first, and delete
what an experiment wrote there before restoring them. The Khronos validation
layer can be unpacked from the Fedora package into the state folder and found
with `VK_ADD_LAYER_PATH`. In one guarded PRAGMATA run the layer itself crashed
(inside `libVkLayer_khronos_validation.so`) after about 17 minutes; the run
without it did not crash before it was closed.

Every reproduced hang resets the graphics channel (`NVRM: Xid 109` in the kernel
log). Do not repeat runs while other graphics work matters.

`swap-runner.sh on [extra emulator arguments]` and `swap-runner.sh off` do that
swap with the build in `~/.cache/marquee-builds/kytyps5-official` (set
`DEBUG_ENV` for switches). `off` also removes `options.env`. What has been learned
about the PRAGMATA hang, and what to try next, is in
[console preparation](../../../docs/CONSOLE_PREPARATION.md#pragmata-loading-hang-open-investigation-2026-11-30).

Two further patches (GPL-2.0), from the
[RE Engine pull request audit](../../../docs/CONSOLE_PREPARATION.md#re-engine-pull-request-audit-2026-11-30);
both builds compile and neither has been run:

- `dwordx2-store.patch`: on `61db2f8`, upstream pull request commit
  `9abcd7d8d6` ported by hand.
- `re-engine-linux.patch`: on that pull request's head `989c5dcf2e`, so that it
  builds on Linux.

For a build with networking off, copy `_deps/*-src`, `_deps/noto-sans` and the
unpacked FFmpeg package from an earlier build, and set
`-DFETCHCONTENT_FULLY_DISCONNECTED=ON -DFFMPEG_PREBUILT_DIR=<package>`.
