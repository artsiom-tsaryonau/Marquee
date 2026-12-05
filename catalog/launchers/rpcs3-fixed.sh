#!/bin/sh
# RPCS3 built with Marquee's fix (catalog/source-builds/rpcs3). It uses the
# released RPCS3's folders, so firmware, installed games, saves and settings are
# shared.
set -eu
data=${XDG_DATA_HOME:?Marquee sets XDG_DATA_HOME}
data=${data%/rpcs3-fixed/xdg-data}
build=$data/builds/rpcs3-fixed
if [ ! -x "$build/rpcs3" ]; then
    echo "Build it first: catalog/source-builds/rpcs3/build.sh" >&2
    exit 1
fi
export XDG_CONFIG_HOME="$data/rpcs3/xdg-config"
export XDG_DATA_HOME="$data/rpcs3/xdg-data"
export XDG_CACHE_HOME="$data/rpcs3/xdg-cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
# Libraries the host lacks, copied from the build image.
export LD_LIBRARY_PATH="$build/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$build/rpcs3" "$@"
