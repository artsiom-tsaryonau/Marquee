#!/bin/sh
# Build official KytyPS5 at the commit of Marquee's pinned release with
# Marquee's patches (every *.patch here, in name order), and install it for
# the kytyps5 runner. Needs git and rootless Podman, and several GB.
#
#   catalog/source-builds/kytyps5-fixed/build.sh [Marquee data folder]
#
# BUILD_ONLY=1 builds without installing. BUILD_CPUS="8-15,24-31" and BUILD_JOBS
# keep a running game's cores free.
set -eu
# The commit behind KytyPS5-2026-12-04-d3e3251 (catalog/emulators/kytyps5.json).
commit=d3e325159e5ce6cdb580c6f6b360430489fd0cda
# Raise with every change to the patches; catalog/setup.json asks for the same.
revision=8
recipe=$(cd "$(dirname "$0")" && pwd)
data=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/marquee}
work=${MARQUEE_BUILD_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/marquee-builds/kytyps5-fixed}
jobs=${BUILD_JOBS:-$(nproc)}
cpus=${BUILD_CPUS:-0-$(($(nproc) - 1))}
mkdir -p "$work"
[ -d "$work/src/.git" ] || git clone -q --filter=blob:none https://github.com/KytyPS5/KytyPS5.git "$work/src"
# Only this commit: a whole fetch into an older partial clone can fail
# ("pack has unresolved deltas"), and then the checkout below cannot work.
git -C "$work/src" cat-file -e "$commit^{commit}" 2>/dev/null \
    || git -C "$work/src" fetch -q --depth 1 origin "$commit"
git -C "$work/src" checkout -q --force "$commit"
# Files a patch added last time are untracked and would stop it applying again;
# the build folder (_Build) is ignored and kept.
git -C "$work/src" clean -fdq
git -C "$work/src" submodule update -q --init --recursive --depth 1
for patch in "$recipe"/*.patch; do git -C "$work/src" apply "$patch"; done
# The same build image as the RE Engine recipe. Link-time optimisation as in
# the official release workflow (.github/workflows/build.yml).
podman build -q -t marquee-kyty-build "$recipe/../kyty-demons-souls" > "$work/image.log"
printf 'FROM localhost/marquee-kyty-build\nRUN dnf install -y libXtst-devel\n' \
    | podman build -q -t marquee-kyty-re-engine-build -f - "$recipe" >> "$work/image.log"
# CMake downloads dependencies while configuring, so the container has a network.
podman run --rm -v "$work:/work:Z" -w /work/src marquee-kyty-re-engine-build \
    nice -n 19 taskset -c "$cpus" sh -c \
    "cmake -S . -B _Build/linux -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON -DKYTY_BUILD_LAUNCHER=OFF -DCMAKE_LINKER_TYPE=LLD -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ -DCMAKE_C_FLAGS=-gline-tables-only -DCMAKE_CXX_FLAGS=-gline-tables-only && cmake --build _Build/linux --target kyty_emulator --parallel $jobs" \
    > "$work/build.log" 2>&1
[ "${BUILD_ONLY:-0}" = 0 ] || { echo "built $work/src/_Build/linux/kyty_emulator"; exit 0; }
out=$data/builds/kytyps5-fixed
install -D -m 755 "$work/src/_Build/linux/kyty_emulator" "$out/kyty_emulator"
rm -rf "${out:?}/assets"
cp -r "$work/src/_Build/linux/assets" "$out/assets"
# Changes to one game in memory; the launcher picks by title and version.
cp -r "$recipe/game-patches" "$out/assets/game-patches"
{ echo "$commit"; (cd "$recipe" && sha256sum ./*.patch game-patches/*.json); } > "$out/source.txt"
echo "$revision" > "$out/revision"
echo "installed $out/kyty_emulator"
