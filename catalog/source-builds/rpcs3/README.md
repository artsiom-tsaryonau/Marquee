# RPCS3 with Marquee's fix

Runner `rpcs3-fixed` (`catalog/emulators/rpcs3-fixed.json`), for inFAMOUS 2
(NPEA00318, and the disc IDs BCES01143 and BCUS98125). Other PS3 games stay on
the released RPCS3 until each is played on this build. The launcher points it at
the released RPCS3's folders, so firmware, installed games, saves, shader caches
and per-game settings are shared; set up RPCS3 and its firmware first.

Build with `marquee setup ps3 NPEA00318`, the game's page, or `./build.sh` on
Fedora 44 x86_64 (rootless Podman, about 6 GB, 15 minutes on 32 threads). It
builds the commit behind Marquee's pinned release (`46b7fb67`, v0.0.43-20395)
with every `*.patch` here, LLVM from Fedora instead of the 2 GB submodule, and
not `-march=native`, like the released builds. Libraries the host lacks (Qt
Multimedia, GLEW and theirs) are copied into `lib/` and the launcher puts that
on the search path. Raise `revision` here and in `catalog/setup.json` when the
commit or a patch changes.

## inFAMOUS 2 (`vk-empty-framebuffer.patch`, 2026-12-05)

| Upstream | Patch |
| --- | --- |
| Vulkan keeps one framebuffer cache keyed by size. The draw path can cache a framebuffer with no attachments (a pass with no colour or depth target); the presentation path then looks up the same size and reads `attachments[0]` of every entry. On the empty one that is a null read, and the RSX thread dies | Entries with no attachments are skipped |

Seen: the menu and the opening comic work, then the first in-engine cutscene
(Cole and Zeke at the docks) crashes about 3 minutes in, every run. Reproduced
on the pinned build and on the newest (0.0.44-20690, 2026-12-05); the crash
address resolves to `vk::get_framebuffer(..., VkImage)` in
`rpcs3/Emu/RSX/VK/VKFramebuffer.cpp` (the release ships debug information).
Stricter FIFO settings did not help; OpenGL avoids the crash but hangs on the
next loading screen.
