#!/usr/bin/env bash
# Swap the installed kytyps5 program for the local debug build, and back.
# Debugging only; always run "off" afterwards. DEBUG_ENV="A=1 B=2" adds switches.
# debug_runner.sh on [extra emulator arguments] | off
set -euo pipefail
R=$HOME/.local/share/marquee/runners/kytyps5/current
U=$HOME/.local/share/marquee/kytyps5/user
B=$HOME/.cache/marquee-builds/kytyps5-official/src/_Build/symbols/kyty_emulator
V=$HOME/.cache/marquee-builds/vvl/root/usr
[ "$(pgrep -c -x kyty_emulator || true)" = 0 ] || { echo "an emulator is running"; exit 1; }
case "$1" in
on)
    shift
    [ -e "$R/kyty_emulator.official" ] || cp -p "$R/kyty_emulator" "$R/kyty_emulator.official"
    mkdir -p "$R/debug" "$U/_debug"
    install -m 755 "$B" "$R/debug/kyty_emulator"
    ln -sfn ../assets "$R/debug/assets"
    cp "$V/lib64/libVkLayer_khronos_validation.so" "$U/_debug/"
    sed 's#"library_path": *"[^"]*"#"library_path": "/state/_debug/libVkLayer_khronos_validation.so"#' \
        "$V/share/vulkan/explicit_layer.d/VkLayer_khronos_validation.json" > "$U/_debug/VkLayer_khronos_validation.json"
    {
        echo '#!/bin/sh'
        echo 'export VK_ADD_LAYER_PATH=/state/_debug'
        echo "exec /app/debug/kyty_emulator \"\$@\" $*"
    } > "$R/kyty_emulator"
    chmod 755 "$R/kyty_emulator"
    { echo 'KYTY_VALIDATION_KEEP_GOING=1'; for v in ${DEBUG_ENV:-}; do echo "$v"; done; } > "$U/options.env"
    echo "debug runner ON: $*"
    ;;
off)
    [ -e "$R/kyty_emulator.official" ] && mv -f "$R/kyty_emulator.official" "$R/kyty_emulator"
    rm -rf "${R:?}/debug" "${U:?}/_debug"
    rm -f "$U/options.env"
    echo "debug runner OFF: $(sha256sum "$R/kyty_emulator" | cut -c1-16)"
    ;;
esac
