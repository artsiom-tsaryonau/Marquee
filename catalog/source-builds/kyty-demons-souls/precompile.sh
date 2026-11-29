#!/usr/bin/env bash
# Prepare Demon's Souls' shaders ahead of play, to remove most "compiling
# shaders" stutter. Runs the fork's precompile-linux.sh in a sandbox that can
# write only the game's Marquee state folder. Close the game first, and run it
# from the desktop session. It uses the processor and graphics card for a long
# while; run it again to resume.
#
#   catalog/source-builds/kyty-demons-souls/precompile.sh <game folder> [options]
#
# Options go to precompile-linux.sh (--quick, --jobs N, --cpus LIST). Run it
# again after changing the emulator program or the graphics driver.
set -euo pipefail
game=$(cd "${1:?usage: precompile.sh <game folder> [options]}" && pwd)
shift
data=${MARQUEE_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/marquee}
app=$data/runners/kyty-demons-souls/current
state=$data/kyty-demons-souls/user
builds=$data/builds/kyty-demons-souls
if pgrep -x kyty_emulator > /dev/null; then echo "Close the game first" >&2; exit 1; fi
# The precompile program must match the emulator Play will start.
if [ -x "$builds/kyty_emulator" ]; then
    program=$builds/kyty_shader_precompile
else
    program=$app/kyty_shader_precompile
fi
[ -x "$program" ] || { echo "Missing $program (run build.sh)" >&2; exit 1; }
# NVIDIA's driver reports another pipeline cache identity to a program that
# cannot reach a display, and the game then ignores everything compiled here.
display=(--ro-bind /tmp/.X11-unix /tmp/.X11-unix --setenv DISPLAY "${DISPLAY:?run from the desktop session}")
if [ -n "${XAUTHORITY:-}" ] && [ -f "$XAUTHORITY" ]; then
    display+=(--ro-bind "$XAUTHORITY" /tmp/Xauthority --setenv XAUTHORITY /tmp/Xauthority)
fi
mkdir -p "$state/home" "$state/tmp"
ln -sfn /app/tools "$state/tools"
devices=()
for node in /dev/dri /dev/nvidia*; do
    [ -e "$node" ] && devices+=(--dev-bind "$node" "$node")
done
exec bwrap --unshare-all --die-with-parent --new-session \
    --ro-bind /usr /usr --ro-bind /etc /etc --ro-bind /sys /sys \
    --symlink usr/lib /lib --symlink usr/lib64 /lib64 --symlink usr/bin /bin \
    --dev /dev "${devices[@]}" --proc /proc --tmpfs /tmp --tmpfs /run \
    --ro-bind "$app" /app --bind "$state" /state --ro-bind "$game" /game \
    --ro-bind "$app/precompile-linux.sh" /state/precompile-linux.sh \
    --ro-bind "$program" /tmp/kyty_shader_precompile \
    --clearenv --setenv HOME /state/home --setenv PATH /usr/bin \
    --setenv XDG_RUNTIME_DIR /tmp --setenv TMPDIR /state/tmp "${display[@]}" \
    --chdir /state bash /state/precompile-linux.sh --game /game \
    --exe /tmp/kyty_shader_precompile "$@"
