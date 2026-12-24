#!/usr/bin/env bash
# One way to start Marquee:
#   scripts/run.sh desktop   production app, rebuilt when sources change; no Vite/web server
#   scripts/run.sh build     build the app, `marquee` and the manager, opening nothing
#   scripts/run.sh web       the web UI only, no window; the same build as the app
#   scripts/run.sh dev       web API + Vite with hot reload, at http://localhost:1420
#   scripts/run.sh both      the app window, also served to a browser
# Extra arguments go to the underlying command.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
mode="${1:-}"
shift || true

# Native startup selects a compatible accelerated transport. The software
# fallback is opt-in: MARQUEE_RENDERER=software. See docs/DESKTOP_RENDERING.md.

release_binary() {
  (cd "$root" && cargo metadata --no-deps --format-version=1 | node -e '
    let input = ""; process.stdin.setEncoding("utf8"); process.stdin.on("data", chunk => input += chunk);
    process.stdin.on("end", () => process.stdout.write(JSON.parse(input).target_directory + "/release/marquee-desktop"));
  ')
}
# GNU and macOS name the same facts differently.
facts() { stat -c '%n|%y|%s' "$@" 2>/dev/null || stat -f '%N|%m|%z' "$@"; }
# One build for every surface: the app, `marquee` (which serves the web UI) and
# the manager come from the same source, with the same UI in apps/desktop/dist.
build_release() {
  (cd "$root/apps/desktop" && pnpm tauri build --no-bundle "$@")
  (cd "$root" && cargo build --release --locked -p marquee-cli -p marquee-manager)
  local built_binary
  built_binary="$(release_binary)"
  facts "$built_binary" "$(dirname "$built_binary")/marquee-manager" "$(dirname "$built_binary")/marquee" > "$(dirname "$built_binary")/.marquee-release-stamp"
}
ensure_release() {
  binary="$(release_binary)"
  local rebuild=0 changed build_stamp
  build_stamp="$(dirname "$binary")/.marquee-release-stamp"
  if [[ ! -x "$binary" || ! -x "$(dirname "$binary")/marquee-manager" || ! -x "$(dirname "$binary")/marquee" || ${MARQUEE_REBUILD:-0} == 1 ]]; then rebuild=1; fi
  if [[ $rebuild == 0 ]]; then
    # A shared receipt records a successful build of all three programs. Cargo
    # may legitimately reuse an older unchanged manager; comparing their ages
    # alone would rebuild forever. Detect manual rebuilds/replacements instead.
    if [[ ! -f "$build_stamp" ]] || [[ "$(facts "$binary" "$(dirname "$binary")/marquee-manager" "$(dirname "$binary")/marquee")" != "$(cat "$build_stamp")" ]]; then rebuild=1; fi
  fi
  if [[ $rebuild == 0 ]]; then
    # Directory mtimes also catch removed inputs; prune build outputs so merely
    # running Vite/pnpm does not invalidate the production executable.
    changed="$(cd "$root" && find apps/desktop crates catalog Cargo.toml Cargo.lock \
      -type d \( -name node_modules -o -name dist -o -name target -o -name gen \) -prune \
      -o -newer "$build_stamp" -print | sed -n 1p)"
    if [[ -n $changed ]]; then rebuild=1; fi
  fi
  if [[ $rebuild == 1 ]]; then build_release; fi
}

case "$mode" in
  desktop|both)
    ensure_release
    if [[ $mode == both ]]; then export MARQUEE_WEB=1; set -- --open-browser "$@"; fi
    exec "$binary" "$@"
    ;;
  build)
    build_release "$@"
    ;;
  web)
    ensure_release
    # The command's default UI folder is relative to the repository.
    cd "$root" && exec "$(dirname "$binary")/marquee" run web "$@"
    ;;
  dev)
    (cd "$root" && cargo build --locked -p marquee-manager)
    exec node "$root/scripts/dev.mjs" "$@"
    ;;
  *)
    echo "usage: scripts/run.sh desktop|web|dev|both|build [args...]" >&2
    exit 2
    ;;
esac
