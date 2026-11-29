#!/bin/sh
# Build the Demon's Souls KytyPS5 fork with Marquee's keyboard-layout patch and
# install it for the "kyty-demons-souls" runner. Needs git and rootless Podman,
# and several GB. The runner uses the downloaded program until this is built.
#
#   catalog/source-builds/kyty-demons-souls/build.sh [Marquee data folder]
#
# BUILD_ONLY=1 builds without installing. BUILD_CPUS="8-15,24-31" and BUILD_JOBS
# keep a running game's cores free.
set -eu
# The commit the pinned release v20261121 was built from.
commit=65433d2e6e23f0dd771deee403391da880700725
recipe=$(cd "$(dirname "$0")" && pwd)
data=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/marquee}
work=${MARQUEE_BUILD_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/marquee-builds/kyty}
jobs=${BUILD_JOBS:-$(nproc)}
cpus=${BUILD_CPUS:-0-$(($(nproc) - 1))}
mkdir -p "$work"
[ -d "$work/src/.git" ] || git clone -q --filter=blob:none https://github.com/chenxiao07/KytyPS5.git "$work/src"
git -C "$work/src" fetch -q origin "$commit" || true
git -C "$work/src" checkout -q --force "$commit"
git -C "$work/src" submodule update -q --init --recursive --depth 1
git -C "$work/src" apply "$recipe/marquee-layout.patch"
podman build -q -t marquee-kyty-build "$recipe" > "$work/image.log"
# The release's own settings: x86-64-v3, ThinLTO and its Linux profile (PGO).
# CMake downloads two dependencies while configuring, so the container has a
# network.
podman run --rm -v "$work:/work:Z" -w /work/src \
    -e KYTY_MARCH=x86-64-v3 -e CMAKE_BUILD_PARALLEL_LEVEL="$jobs" \
    -e KYTY_CMAKE_ARGS="-DKYTY_PGO_USE=/work/src/tools/pgo/kyty-linux.profdata -DKYTY_BUILD_LINUX_LAUNCHER=OFF -DCMAKE_LINKER_TYPE=LLD" \
    marquee-kyty-build nice -n 19 taskset -c "$cpus" sh -c \
    './build-linux.sh kyty_emulator && ./build-linux.sh kyty_shader_precompile' \
    > "$work/build.log" 2>&1
[ "${BUILD_ONLY:-0}" = 0 ] || { echo "built $work/src/_Build/linux/kyty_emulator"; exit 0; }
for program in kyty_emulator kyty_shader_precompile; do
    install -D -m 755 "$work/src/_Build/linux/$program" "$data/builds/kyty-demons-souls/$program"
done
printf '%s %s\n' "$commit" "$(sha256sum "$recipe/marquee-layout.patch" | cut -d' ' -f1)" \
    > "$data/builds/kyty-demons-souls/source.txt"
echo "installed $data/builds/kyty-demons-souls/kyty_emulator"
