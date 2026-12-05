#!/bin/sh
# Build RPCS3 at the commit of Marquee's pinned release with Marquee's patches
# (every *.patch here, in name order) and install it for the rpcs3 runner.
# Needs git and rootless Podman, and about 6 GB.
#
#   catalog/source-builds/rpcs3/build.sh [Marquee data folder]
#
# BUILD_ONLY=1 builds without installing. BUILD_CPUS="8-15,24-31" and BUILD_JOBS
# keep a running game's cores free.
set -eu
# The commit behind v0.0.43-20395 (catalog/emulators/rpcs3.json).
commit=46b7fb670b280d08036c7670270b713daef912c2
# Raise with every change to the patches; catalog/setup.json asks for the same.
revision=1
recipe=$(cd "$(dirname "$0")" && pwd)
data=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/marquee}
work=${MARQUEE_BUILD_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/marquee-builds/rpcs3}
jobs=${BUILD_JOBS:-$(nproc)}
cpus=${BUILD_CPUS:-0-$(($(nproc) - 1))}
mkdir -p "$work"
[ -d "$work/src/.git" ] || git clone -q --filter=blob:none https://github.com/RPCS3/rpcs3.git "$work/src"
git -C "$work/src" fetch -q origin "$commit" || true
git -C "$work/src" checkout -q --force "$commit"
# LLVM comes from Fedora, so its 2 GB submodule is skipped.
git -C "$work/src" -c submodule.3rdparty/llvm/llvm.update=none \
    submodule update -q --init --recursive --depth 1
for patch in "$recipe"/*.patch; do git -C "$work/src" apply "$patch"; done
podman build -q -t marquee-rpcs3-build "$recipe" > "$work/image.log"
# A second configure in the same folder fails on the bundled SDL's export, so
# every build starts clean.
rm -rf "$work/build"
# Not -march=native, like the released builds. SDL is the bundled one (Fedora's
# host has no SDL3 development files to match).
podman run --rm -v "$work:/work:Z" -w /work/src marquee-rpcs3-build \
    nice -n 19 taskset -c "$cpus" sh -c \
    "cmake -S . -B ../build -G Ninja -DCMAKE_BUILD_TYPE=Release -DUSE_NATIVE_INSTRUCTIONS=OFF -DUSE_SYSTEM_SDL=OFF -DBUILD_LLVM=OFF -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ -DCMAKE_LINKER_TYPE=LLD -DCMAKE_C_FLAGS=-gline-tables-only -DCMAKE_CXX_FLAGS=-gline-tables-only" \
    > "$work/configure.log" 2>&1
podman run --rm --network=none -v "$work:/work:Z" -w /work/build marquee-rpcs3-build \
    nice -n 19 taskset -c "$cpus" ninja -j "$jobs" > "$work/build.log" 2>&1
[ "${BUILD_ONLY:-0}" = 0 ] || { echo "built $work/build/bin/rpcs3"; exit 0; }
out=$data/builds/rpcs3-fixed
rm -rf "${out:?}"
mkdir -p "$out/lib"
cp -r "$work/build/bin/." "$out/"
# Libraries the container linked that the host does not have (Qt Multimedia,
# GLEW and theirs) go into lib/; the launcher puts that on the search path.
podman run --rm -v "$work:/work:Z" marquee-rpcs3-build \
    sh -c 'ldd /work/build/bin/rpcs3 | awk "/=> \\//{print \$3}"' > "$work/libs.txt"
while read -r lib; do
    [ -e "$lib" ] || podman run --rm -v "$out/lib:/out:Z" marquee-rpcs3-build \
        cp -L "$lib" /out/
done < "$work/libs.txt"
{
    echo "$commit"
    (cd "$recipe" && sha256sum ./*.patch)
} > "$out/source.txt"
echo "$revision" > "$out/revision"
echo "installed $out/rpcs3"
