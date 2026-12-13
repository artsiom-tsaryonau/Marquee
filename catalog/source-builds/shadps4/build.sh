#!/bin/sh
# Build shadPS4 with Marquee's patches (The Last Guardian's sound, Gran Turismo
# Sport's rendering) and install it for the "shadps4-ngs2" runner. Needs git and rootless Podman, and about 4 GB.
#
#   catalog/source-builds/shadps4/build.sh [Marquee data folder]
set -eu
commit=8317cf44e0ac0a8f2bcde36f369ede568a1bc5a1
# Raise with catalog/setup.json whenever the commit or a patch changes.
revision=15
patches="marquee-ngs2.patch marquee-gt.patch marquee-motion.patch marquee-memory-safety.patch marquee-glare.patch marquee-sxlock.patch marquee-sdl-default-device.patch marquee-barrier-runs.patch marquee-avplayer-eof.patch marquee-exec-write.patch marquee-gt169.patch marquee-gt-cores.patch"
recipe=$(cd "$(dirname "$0")" && pwd)
data=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/marquee}
work=${MARQUEE_BUILD_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/marquee-builds/shadps4}
mkdir -p "$work"
[ -d "$work/src" ] || git clone -q https://github.com/shadps4-emu/shadPS4.git "$work/src"
git -C "$work/src" fetch -q origin "$commit"
git -C "$work/src" checkout -q --force "$commit"
git -C "$work/src" submodule update -q --init --recursive --depth 1 --force
for patch in $patches; do git -C "$work/src" apply "$recipe/$patch"; done
# Frame pointers in the emulator's own code: games that record a call stack
# (Unreal Engine does) follow the frame chain into it when it calls them back.
# Without them Stray crashes in its opening (see README).
frame_pointers="-fno-omit-frame-pointer -mno-omit-leaf-frame-pointer"
podman build -q -t marquee-shadps4-build "$recipe" > "$work/image.log"
# CMake downloads one dependency, so only this step has a network.
podman run --rm -v "$work:/work:Z" -w /work/src marquee-shadps4-build \
    cmake -S . -B ../build -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ \
    "-DCMAKE_C_FLAGS=$frame_pointers" "-DCMAKE_CXX_FLAGS=$frame_pointers" > "$work/configure.log"
podman run --rm --network=none -v "$work:/work:Z" -w /work/build marquee-shadps4-build \
    ninja > "$work/build.log"
# The container matches Fedora 44, so the program runs on that host as it is.
install -D -m 755 "$work/build/shadps4" "$data/builds/shadps4-ngs2/shadps4"
{
    echo "$commit"
    (cd "$recipe" && sha256sum $patches)
} > "$data/builds/shadps4-ngs2/source.txt"
echo "$revision" > "$data/builds/shadps4-ngs2/revision"
echo "installed $data/builds/shadps4-ngs2/shadps4"
