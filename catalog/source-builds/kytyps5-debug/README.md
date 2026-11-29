# KytyPS5 hang hunting (debugging only)

`hang-hunt.patch` (GPL-2.0, like the emulator) applies to the official KytyPS5
at commit `61db2f8`. It is for finding what hangs the graphics card, not for
play, and no runner uses it. It keeps symbols (line tables, no strip) and, when
a submission is not finished after 8 s, prints `HANG-WAIT` and every draw and
dispatch in that submission with its shader hash.

| Variable (in `<data>/kytyps5/user/options.env`) | Effect |
| --- | --- |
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
with `VK_ADD_LAYER_PATH`.

Every reproduced hang resets the graphics channel (`NVRM: Xid 109` in the kernel
log). Do not repeat runs while other graphics work matters.
