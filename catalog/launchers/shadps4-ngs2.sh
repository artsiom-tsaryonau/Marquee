#!/bin/sh
# shadPS4 built with Marquee's patches (catalog/source-builds/shadps4).
# It uses the released shadPS4's own folders, so saves and settings are shared.
set -eu
data=${XDG_DATA_HOME:?Marquee sets XDG_DATA_HOME}
data=${data%/shadps4-ngs2/xdg-data}
program=$data/builds/shadps4-ngs2/shadps4
if [ ! -x "$program" ]; then
    echo "Build it first: catalog/source-builds/shadps4/build.sh" >&2
    exit 1
fi
export XDG_CONFIG_HOME="$data/shadps4/xdg-config"
export XDG_DATA_HOME="$data/shadps4/xdg-data"
export XDG_CACHE_HOME="$data/shadps4/xdg-cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME/shadPS4/custom_configs" "$XDG_CACHE_HOME"
# Marquee writes this runner's per-game settings (readbacks, pipeline cache, the
# Last of Us patch) into its own data folder; copy any the shared one lacks.
own=$data/shadps4-ngs2/xdg-data/shadPS4
[ -d "$own" ] && cp -rn "$own/." "$XDG_DATA_HOME/shadPS4/"
exec "$program" "$@"
