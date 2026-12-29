#!/usr/bin/env bash
# Starts a KytyPS5 PlayStation 5 emulator for Marquee: the official build
# (KytyPS5/KytyPS5), or for Demon's Souls the third-party fork
# (chenxiao07/KytyPS5). Marquee copies this file beside the downloaded program.
#
#   marquee-run.sh [--fullscreen] <game folder>/eboot.bin
#
# The program is untrusted: it runs without network or a view of the home folder.
# It sees the game (read-only), its own state folder (saves, shader cache, logs),
# the GPU, game controllers and the display. Sound goes to a private audio server
# that has only a silent output and refuses to load modules, so the program cannot
# reach the real server or the microphone. Marquee copies that output to the
# speakers, one way.
#
# Known limit: an X11 display is shared with the other X11 programs on the desktop.
set -euo pipefail

app=$(cd "$(dirname "$0")" && pwd)
screen=()
if [ "${1:-}" = --fullscreen ]; then screen=(--fullscreen); shift; fi
eboot=${1:?usage: marquee-run.sh [--fullscreen] <eboot.bin>}
game=$(cd "$(dirname "$eboot")" && pwd)
config=${XDG_CONFIG_HOME:?Marquee must set XDG_CONFIG_HOME}
state=${config%/*}/user

# Marquee's folder for the emulator says which one this copy serves.
case $config in
    */kyty-demons-souls/xdg-config)
        if ! grep -a -q -E '"titleId": *"(PPSA01341|PPSA01342)"' "$game/sce_sys/param.json" 2>/dev/null; then
            echo "This runner only starts Demon's Souls (PPSA01341, PPSA01342)" >&2
            exit 2
        fi
        # Switches only the fork knows.
        build=(--shader-validation false)
        forkenv=(--setenv KYTY_RENDER_CPUS "1,2,3,4,5,6,7")
        ;;
    *)
        # The official build keeps no compiled shaders unless asked to.
        build=(--shader-cache)
        forkenv=()
        ;;
esac
mkdir -p "$state/home"
# A downloaded zip may lose the execute bit.
[ -x "$app/kyty_emulator" ] || chmod +x "$app/kyty_emulator"
# The emulator looks for its shader hints below the folder it runs in.
ln -sfn /app/tools "$state/tools"

audio=$(mktemp -d)
pids=()
cleanup() {
    [ ${#pids[@]} -eq 0 ] || kill "${pids[@]}" 2>/dev/null || true
    rm -rf "$audio"
}
trap cleanup EXIT
trap 'exit 143' TERM INT

wait_socket() {
    for _ in $(seq 1 100); do [ -S "$1" ] && return 0; sleep 0.1; done
    return 1
}
# The private servers must not inherit anything that points at another audio
# server: PIPEWIRE_REMOTE overrides the runtime folder, and with it the "private"
# server would join the real one, microphone included.
clean=(-u PIPEWIRE_REMOTE -u PIPEWIRE_RUNTIME_DIR -u PIPEWIRE_NODE -u PIPEWIRE_PROPS
    -u PULSE_SERVER -u PULSE_SINK -u PULSE_SOURCE -u PULSE_CLIENTCONFIG -u PULSE_COOKIE)
# exec: each background job must be the server itself so cleanup can stop it.
private() {
    exec env "${clean[@]}" XDG_RUNTIME_DIR="$audio" PIPEWIRE_RUNTIME_DIR="$audio" \
        PULSE_RUNTIME_PATH="$audio/pulse" XDG_CONFIG_HOME="$audio/conf" "$@"
}
ask() { env "${clean[@]}" XDG_RUNTIME_DIR="$audio" PULSE_SERVER="unix:$audio/pulse/native" "$@"; }
# Names of the private server's sinks or sources, one per line.
names() { ask pactl list short "$1" 2>/dev/null | awk '{print $2}'; }
# Fail closed: the sandbox gets this server only if it holds nothing but the
# silent output and its monitor, and refuses to load modules.
isolated() {
    [ "$(names sinks)" = silent ] && [ "$(names sources)" = silent.monitor ] \
        && ! ask pactl load-module module-null-sink sink_name=probe > /dev/null 2>&1
}
start_audio() {
    mkdir -p "$audio/conf/pipewire/pipewire-pulse.conf.d"
    cat > "$audio/conf/pipewire/pipewire-pulse.conf.d/90-marquee.conf" <<'CONF'
pulse.properties = {
    pulse.allow-module-loading = false
}
pulse.cmd = [
    { cmd = "load-module" args = "module-null-sink sink_name=silent" flags = [ ] }
]
CONF
    # No AirPlay discovery (Fedora's pipewire-config-raop): it found a MacBook on the
    # network as an output, and the game played to it instead of to this server.
    private pipewire -P '{ module.raop = false }' > "$audio/pipewire.log" 2>&1 & pids+=($!)
    wait_socket "$audio/pipewire-0" || return 1
    # The policy profile runs no hardware monitors: no sound cards, no microphone.
    private wireplumber -p policy > "$audio/wireplumber.log" 2>&1 & pids+=($!)
    private pipewire-pulse > "$audio/pulse.log" 2>&1 & pids+=($!)
    wait_socket "$audio/pulse/native" || return 1
    for _ in $(seq 1 50); do
        isolated && return 0
        sleep 0.1
    done
    return 1
}
sound=()
if command -v pipewire wireplumber pipewire-pulse pactl parec pacat > /dev/null && start_audio; then
    format=(--format=s16le --rate=48000 --channels=2 --latency-msec=40 --raw)
    # parec reads the private server; pacat plays on the desktop's own.
    ask parec -d silent.monitor "${format[@]}" 2>/dev/null \
        | pacat --playback --client-name="Marquee game audio" "${format[@]}" 2>/dev/null &
    pids+=($!)
    sound=(--ro-bind "$audio/pulse/native" /tmp/pulse-native
        --setenv PULSE_SERVER unix:/tmp/pulse-native)
else
    echo "No isolated audio server; starting without sound" >&2
fi

devices=()
for node in /dev/dri /dev/input /dev/nvidia*; do
    [ -e "$node" ] && devices+=(--dev-bind "$node" "$node")
done
display=(--setenv DISPLAY "${DISPLAY:?no display}")
if [ -n "${XAUTHORITY:-}" ] && [ -f "$XAUTHORITY" ]; then
    display+=(--ro-bind "$XAUTHORITY" /tmp/Xauthority --setenv XAUTHORITY /tmp/Xauthority)
fi
if [ ${#sound[@]} -eq 0 ]; then sound=(--setenv SDL_AUDIODRIVER dummy); fi
# Marquee's patched build (catalog/source-builds/kyty-demons-souls) replaces the
# downloaded program once it has been built; delete it to go back.
program=()
patched=${config%/kyty-demons-souls/xdg-config}/builds/kyty-demons-souls/kyty_emulator
if [ -x "$patched" ]; then program=(--ro-bind "$patched" /app/kyty_emulator); fi
# catalog/source-builds/kytyps5-fixed: the official release's commit with
# Marquee's patches (PRAGMATA's hang fix). Once built, every title of this runner
# uses it; delete the folder to go back to the downloaded release.
# Without it, PRAGMATA (which hangs on the release) uses
# catalog/source-builds/kyty-re-engine if built; that build brings its own
# support files and does not know --shader-cache.
# MARQUEE_PRAGMATA_BUILD names a build folder for one run (testing); while it is
# set, every title of this runner uses that build.
assets=
fixed=${config%/kytyps5/xdg-config}/builds/kytyps5-fixed
re_engine=${config%/kytyps5/xdg-config}/builds/kyty-re-engine
if [[ $config == */kytyps5/xdg-config ]] && [ -n "${MARQUEE_PRAGMATA_BUILD:-}" ] \
    && [ -x "$MARQUEE_PRAGMATA_BUILD/kyty_emulator" ] && [ -d "$MARQUEE_PRAGMATA_BUILD/assets" ]; then
    echo "KytyPS5: using the test build in $MARQUEE_PRAGMATA_BUILD" >&2
    assets=$MARQUEE_PRAGMATA_BUILD/assets
    program=(--ro-bind "$MARQUEE_PRAGMATA_BUILD/kyty_emulator" /app/kyty_emulator
        --ro-bind "$assets" /app/assets)
    build=()
elif [[ $config == */kytyps5/xdg-config ]] && [ -x "$fixed/kyty_emulator" ] \
    && [ -d "$fixed/assets" ]; then
    echo "KytyPS5: using the fixed official build in $fixed" >&2
    assets=$fixed/assets
    program=(--ro-bind "$fixed/kyty_emulator" /app/kyty_emulator
        --ro-bind "$assets" /app/assets)
elif [[ $config == */kytyps5/xdg-config ]] && [ -x "$re_engine/kyty_emulator" ] \
    && [ -d "$re_engine/assets" ] \
    && grep -a -q -E '"titleId": *"PPSA02530"' "$game/sce_sys/param.json" 2>/dev/null; then
    echo "KytyPS5: using the RE Engine build in $re_engine" >&2
    program=(--ro-bind "$re_engine/kyty_emulator" /app/kyty_emulator
        --ro-bind "$re_engine/assets" /app/assets)
    build=()
fi

# A change to this game's program in memory, for exactly this title and version
# (catalog/source-builds/kytyps5-fixed/game-patches). The game's files stay as they are.
param() {
    grep -a -o -m 1 -E "\"$1\": *\"[0-9A-Za-z.]+\"" "$game/sce_sys/param.json" 2>/dev/null \
        | head -n 1 | cut -d '"' -f 4 || true
}
game_patch=game-patches/$(param titleId)-$(param contentVersion).json
if [ -n "$assets" ] && [ -f "$assets/$game_patch" ]; then
    build+=(--game-patch "/app/assets/$game_patch")
fi

# MARQUEE_KYTY_PRINTF=Console shows the emulator's own messages (window focus,
# input) in the game log, for debugging one run.
printf_direction=Silent
[ "${MARQUEE_KYTY_PRINTF:-}" = Console ] && printf_direction=Console

# Extra emulator switches the owner chose: KYTY_NAME=value lines in options.env.
options=()
if [ -f "$state/options.env" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
        [[ $line =~ ^(KYTY_[A-Z0-9_]+)=([^[:space:]]*)$ ]] || continue
        options+=(--setenv "${BASH_REMATCH[1]}" "${BASH_REMATCH[2]}")
    done < "$state/options.env"
fi
# While the file record-frames exists, save every frame's time, for finding
# stutter: flips/*.txt, the last 3000 frames about every 12 s (as run_ds.sh does).
if [ -e "$state/record-frames" ]; then
    mkdir -p "$state/flips"
    rm -f "$state/flips/"*.txt
    printf 'id 0\n' > "$state/live-commands.txt"
    (
        sleep 6; n=0
        while :; do
            n=$((n + 1))
            printf 'id %d\nflips 3000 flips/%05d.txt\n' "$n" "$n" > "$state/live-commands.tmp" \
                && mv "$state/live-commands.tmp" "$state/live-commands.txt"
            sleep 12
        done
    ) &
    pids+=($!)
    options+=(--setenv KYTY_LIVE_FILE /state/live-commands.txt)
fi

# KYTY_RENDER_CPUS and the arguments are the package's own run_ds.sh defaults.
# Without udev in the sandbox SDL finds controllers by looking at /dev/input.
bwrap --unshare-all --die-with-parent --new-session \
    --ro-bind /usr /usr --ro-bind /etc /etc --ro-bind /sys /sys \
    --symlink usr/lib /lib --symlink usr/lib64 /lib64 --symlink usr/bin /bin \
    --dev /dev "${devices[@]}" --proc /proc --tmpfs /tmp --tmpfs /run \
    --ro-bind /tmp/.X11-unix /tmp/.X11-unix \
    --ro-bind "$app" /app "${program[@]}" --bind "$state" /state \
    --ro-bind "$game" /game \
    --clearenv --setenv HOME /state/home --setenv PATH /usr/bin \
    --setenv XDG_RUNTIME_DIR /tmp --setenv SDL_VIDEODRIVER x11 \
    --setenv DBUS_SESSION_BUS_ADDRESS disabled: --setenv NO_AT_BRIDGE 1 \
    --setenv SDL_JOYSTICK_DISABLE_UDEV 1 "${forkenv[@]}" \
    "${display[@]}" "${sound[@]}" "${options[@]}" \
    --chdir /state /app/kyty_emulator --game /game "${screen[@]}" \
    --screen-width 1920 --screen-height 1080 --console-language 1 \
    "${build[@]}" --shader-log-direction Silent --printf-direction "$printf_direction" \
    --vblank-frequency 60 --present-mode Mailbox &
child=$!
pids+=($child)

# The emulator raises its render thread above the game's own threads, which
# Linux refuses without a raised nice limit, so it fails without a word. Lowering
# the game's job threads needs no permission and has the same relative effect.
descendants() {
    local kid
    for kid in $(cat /proc/"$1"/task/*/children 2>/dev/null); do
        echo "$kid"
        descendants "$kid"
    done
}
(
    while sleep "${MARQUEE_PRIORITY_INTERVAL:-10}"; do
        for pid in $(descendants "$child"); do
            for thread in /proc/"$pid"/task/*; do
                case $(cat "$thread/comm" 2>/dev/null) in
                    "BPE JobWorker"*)
                        # Field 19 of stat, counted after the name in brackets.
                        stat=$(cat "$thread/stat" 2>/dev/null) || continue
                        read -r -a field <<< "${stat##*) }"
                        [ "${field[16]:-5}" -ge 5 ] \
                            || renice -n 5 -p "${thread##*/}" > /dev/null 2>&1 || true
                        ;;
                esac
            done
        done
    done
) &
pids+=($!)
wait "$child"
