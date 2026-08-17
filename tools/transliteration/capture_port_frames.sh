#!/usr/bin/env bash
#
# Drive the shared route scripts into the Rust port and capture one frame per
# `shot`, in the layout `tools/transliteration/compare_java_me_frames.py` expects.
#
# The routes in tools/transliteration/java-me/routes are the *same files* that drive
# FreeJ2ME-Plus through tools/transliteration/capture_java_me_reference.sh. Feeding the same
# keystrokes into both runtimes is what makes the comparison a comparison of
# behaviour, and it exercises the input path -- which seeding a save into both
# would not.
#
# The port renders through `--renderer=cpu`, which is the deterministic path, and
# `stalker-linux --script` uses a scratch record store per run, so a capture can
# neither read nor overwrite the player's saves.
#
# Usage:
#   tools/transliteration/capture_port_frames.sh [options]
#
#     --out DIR        capture root (default _reference/java-me-captures/port)
#     --routes A,B     only these routes, by file stem
#     --route-dir DIR  read routes from here instead of tools/transliteration/java-me/routes
#     --passes N       run the whole matrix N times (default 2, for flakiness)
#     --binary PATH    use this stalker-linux instead of building one
#     --jar PATH       archive to run (default _originals/nokia-n70_ru.jar)
#
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="$REPO_ROOT/_reference/java-me-captures/port"
ROUTE_DIR="$REPO_ROOT/tools/transliteration/java-me/routes"
JAR="$REPO_ROOT/_originals/nokia-n70_ru.jar"
BINARY=""
ROUTE_FILTER=""
PASSES=2

while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT_DIR="$2"; shift 2 ;;
    --routes) ROUTE_FILTER="$2"; shift 2 ;;
    --route-dir) ROUTE_DIR="$2"; shift 2 ;;
    --passes) PASSES="$2"; shift 2 ;;
    --binary) BINARY="$2"; shift 2 ;;
    --jar) JAR="$2"; shift 2 ;;
    -h|--help) sed -n '2,26p' "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done

log() { printf '[port-capture] %s\n' "$*" >&2; }

[ -f "$JAR" ] || { log "FATAL: missing $JAR"; exit 1; }

if [ -z "$BINARY" ]; then
  log "building stalker-linux (release)"
  ( cd "$REPO_ROOT" && cargo build --release -p stalker-linux >/dev/null )
  BINARY="$REPO_ROOT/target/release/stalker-linux"
fi
[ -x "$BINARY" ] || { log "FATAL: $BINARY is not executable"; exit 1; }

routes=()
for file in "$ROUTE_DIR"/*.txt; do
  stem="$(basename "$file" .txt)"
  if [ -n "$ROUTE_FILTER" ]; then
    case ",$ROUTE_FILTER," in *",$stem,"*) ;; *) continue ;; esac
  fi
  routes+=("$stem")
done
[ "${#routes[@]}" -gt 0 ] || { log "FATAL: no routes selected"; exit 1; }
log "routes: ${routes[*]}"

# Do not let a scoped or lower-pass rerun inherit stale selected-route frames
# from a pass it will not rewrite. Unselected routes in the same root survive.
for pass_dir in "$OUT_DIR"/pass-*; do
  [ -d "$pass_dir" ] || continue
  for stem in "${routes[@]}"; do
    rm -rf "$pass_dir/$stem"
  done
  rmdir "$pass_dir" 2>/dev/null || true
done

mkdir -p "$OUT_DIR"
for pass in $(seq 1 "$PASSES"); do
  log "pass $pass of $PASSES"
  for stem in "${routes[@]}"; do
    dir="$OUT_DIR/pass-$pass/$stem"
    rm -rf "$dir"; mkdir -p "$dir"
    if ! "$BINARY" --jar "$JAR" --renderer=cpu \
      --script="$ROUTE_DIR/$stem.txt" --capture-dir="$dir" \
      > "$dir/run.log" 2>&1; then
      log "FATAL: $stem failed; see $dir/run.log"
      exit 1
    fi
    # Stamp the route beside the frames it produced, so a partial re-run cannot
    # date one route's keystrokes by another route's capture. The stamp shares
    # this directory's fate: deleting the frames deletes the claim.
    sha256sum "$ROUTE_DIR/$stem.txt" | cut -d' ' -f1 > "$dir/route.sha256"
    log "  $stem: $(find "$dir" -name '*.png' | wc -l) frames"
  done
done

row() { printf '%s\t%s\n' "$1" "$2"; }
{
  echo "# Rust port capture provenance. Regenerate with tools/transliteration/capture_port_frames.sh."
  echo "# Read by tools/transliteration/compare_java_me_frames.py, which refuses to"
  echo "# compare frames whose recorded routes or archive no longer match the tree."
  row captured_utc "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  row repo_head "$(git -C "$REPO_ROOT" rev-parse --short HEAD)"
  row jar "$(basename "$JAR")"
  row jar_sha256 "$(sha256sum "$JAR" | cut -d' ' -f1)"
  row binary_sha256 "$(sha256sum "$BINARY" | cut -d' ' -f1)"
  row renderer cpu
  row passes "$PASSES"
  row routes_captured "${routes[*]}"
  # The keystrokes this side was actually driven with, read from the stamp each
  # route's own capture left behind. The emulator manifest records the same
  # rows; the comparison is only "the same route into both runtimes" if both
  # hashes still match the route file on disk, and until this side recorded
  # them nothing on the port half could be checked at all.
  for stamp in "$OUT_DIR"/pass-1/*/route.sha256; do
    [ -f "$stamp" ] || continue
    printf 'route_sha256\t%s\t%s\n' "$(basename "$(dirname "$stamp")")" "$(cat "$stamp")"
  done
} > "$OUT_DIR/manifest.tsv"

log "captures written to $OUT_DIR"
