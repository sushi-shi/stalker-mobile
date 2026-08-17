#!/usr/bin/env bash
#
# Capture Java ME reference frames for Stalker from a real J2ME runtime.
#
# This is an *independent witness* for what the phone platform did. The game's
# 35 .class files contain no javax.* classes -- the handset firmware was never
# shipped in the JAR -- so MIDP/LCDUI/RMS/MMAPI/JSR-184 can only ever be
# reimplemented. Our Rust port reimplements them; so does FreeJ2ME-Plus. Running
# the *original bytecode* on a *different* reimplementation is the only way to
# get a second opinion on the platform half of the port.
#
# An emulator is NOT the handset. Treat every capture as a second opinion, never
# as ground truth. See docs/RENDERING_TESTS.md.
#
# Nothing third-party is vendored into this repository. This script clones and
# builds FreeJ2ME-Plus into a scratch directory outside the repo, applies every
# local patch in tools/transliteration/java-me/*.patch (see below), and writes only PNGs plus a
# manifest into _reference/java-me-captures/.
#
# The routes are in tools/transliteration/java-me/routes/. They are *shared* with the port --
# `stalker-linux --script` reads the same files -- so that the comparison is
# "the same keystrokes into both runtimes" rather than two hand-matched runs.
#
# Usage:
#   tools/transliteration/capture_java_me_reference.sh [options]
#
#     --scratch DIR    where to clone/build the emulator (default $TMPDIR/stalker-java-me)
#     --out DIR        capture root (default _reference/java-me-captures/emulator)
#     --routes A,B     only these routes, by file stem
#     --route-dir DIR  read routes from here instead of tools/transliteration/java-me/routes
#     --passes N       run the whole matrix N times (default 2, for flakiness)
#     --build-only     build the emulator and stop
#     --debug-modes    additionally capture the world route with FreeJ2ME's
#                      wireframe and untextured M3G switches (emulator-only
#                      diagnostics; the port has no counterpart, so these are
#                      never compared)
#
# Environment:
#   JAVA_HOME  a *non-headless* JDK. The nix devshell's openjdk-headless has no
#              libfontmanager and FreeJ2ME's PlatformFont needs AWT font metrics.
#              GraalVM 25 has the library but no usable fontconfig here; nixpkgs
#              openjdk-21 works. Autodetected if unset.
#
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SCRATCH="${TMPDIR:-/tmp}/stalker-java-me"
OUT_DIR="$REPO_ROOT/_reference/java-me-captures/emulator"
ROUTE_DIR="$REPO_ROOT/tools/transliteration/java-me/routes"
JAR="$REPO_ROOT/_originals/nokia-n70_ru.jar"
ROUTE_FILTER=""
PASSES=2
BUILD_ONLY=0
DEBUG_MODES=0

# Pinned so a rerun reproduces these captures. Bump deliberately, never silently.
EMU_REPO="https://github.com/TASEmulators/freej2me-plus.git"
EMU_COMMIT="373c3636042a5ae80c745647e08d3633d08a95eb"

# Russian Nokia N70 canvas, from java/reconstruction/builds.toml.
CANVAS_W=176
CANVAS_H=208

while [ $# -gt 0 ]; do
  case "$1" in
    --scratch) SCRATCH="$2"; shift 2 ;;
    --out) OUT_DIR="$2"; shift 2 ;;
    --routes) ROUTE_FILTER="$2"; shift 2 ;;
    --route-dir) ROUTE_DIR="$2"; shift 2 ;;
    --passes) PASSES="$2"; shift 2 ;;
    --build-only) BUILD_ONLY=1; shift ;;
    --debug-modes) DEBUG_MODES=1; shift ;;
    -h|--help) sed -n '2,40p' "$0"; exit 0 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done

log() { printf '[capture] %s\n' "$*" >&2; }

find_java() {
  # Probe every candidate JDK for headless AWT font metrics, which FreeJ2ME
  # needs before it can even construct MobilePlatform.
  #
  # JAVA_HOME is *probed like any other candidate* rather than trusted: the nix
  # devshell exports the headless openjdk-17, which has no libfontmanager, and
  # taking it on trust fails at `PlatformFont.<init>` with an UnsatisfiedLinkError
  # after the whole emulator has been compiled.
  local probe_dir="$SCRATCH/probe"
  mkdir -p "$probe_dir"
  cat > "$probe_dir/FontProbe.java" <<'EOF'
public class FontProbe { public static void main(String[] a) throws Exception {
  java.awt.image.BufferedImage i = new java.awt.image.BufferedImage(8,8,2);
  System.out.println(i.createGraphics().getFontMetrics(new java.awt.Font("Monospace",0,12)).getHeight());
}}
EOF
  local candidate
  for candidate in ${JAVA_HOME:+"$JAVA_HOME/bin"} \
      $(ls -d /nix/store/*openjdk-2[0-9].*/bin /nix/store/*openjdk-1[7-9]*/bin 2>/dev/null | grep -v headless) ; do
    [ -x "$candidate/javac" ] || continue
    "$candidate/javac" -d "$probe_dir" "$probe_dir/FontProbe.java" >/dev/null 2>&1 || continue
    if "$candidate/java" -Djava.awt.headless=true -cp "$probe_dir" FontProbe >/dev/null 2>&1; then
      echo "$candidate"; return
    fi
  done
  log "FATAL: no JDK with working headless AWT font metrics found. Set JAVA_HOME."
  exit 1
}

JAVA_BIN="$(find_java)"
JAVA_VERSION="$("$JAVA_BIN/java" -version 2>&1 | head -1)"
log "using JDK at $JAVA_BIN ($JAVA_VERSION)"

[ -f "$JAR" ] || { log "FATAL: missing $JAR"; exit 1; }

# ---------------------------------------------------------------- build emulator
EMU="$SCRATCH/freej2me-plus"
CLASSES="$EMU/build-patched/classes"
DRIVER="$SCRATCH/driver"
# A stamp over everything that decides what gets built, so repeated capture runs
# do not pay for a full recompile. Any change to the pin, the patch, the driver
# or the JDK invalidates it.
PATCHES=("$REPO_ROOT"/tools/transliteration/java-me/*.patch)
STAMP_WANT="$EMU_COMMIT $(sha256sum "${PATCHES[@]}" | cut -d' ' -f1 | tr '\n' ' ')$(sha256sum "$REPO_ROOT/tools/transliteration/java-me/HeadlessCapture.java" | cut -d' ' -f1) $JAVA_BIN"
STAMP_FILE="$SCRATCH/build.stamp"
if [ -f "$STAMP_FILE" ] && [ "$(cat "$STAMP_FILE")" = "$STAMP_WANT" ] && [ -d "$CLASSES" ] && [ -d "$DRIVER" ]; then
  log "emulator and driver already built for this pin; skipping rebuild"
  [ "$BUILD_ONLY" = "1" ] && exit 0
else
if [ ! -d "$EMU/.git" ]; then
  log "cloning FreeJ2ME-Plus into $EMU"
  mkdir -p "$SCRATCH"
  git clone "$EMU_REPO" "$EMU"
fi
git -C "$EMU" fetch --depth 200 origin >/dev/null 2>&1 || true
git -C "$EMU" checkout -q --force "$EMU_COMMIT"
git -C "$EMU" clean -qfd -e build -e build-patched

# The local patches, applied in name order. Each fixes a defect that stops the
# emulator RUNNING this bytecode; none of them is tuned to make the emulator
# agree with this port. Captures made with them are labelled as such in the
# manifest.
#
#   freej2me-plus-group-duplicate.patch
#     Without it the game hangs the moment it builds an enemy or third-person
#     player model: CharacterModelFactory/World do
#     `(Group) enemyModelGroups[0].duplicate()`, and upstream
#     Group.duplicateImpl() duplicates only firstChild without rebuilding the
#     sibling ring, so the copy's ring still points into the ORIGINAL graph.
#     Every do{...}while(child != firstChild) walk -- including
#     Graphics3D.render(Group) -- then never terminates.
#
#   freej2me-plus-deterministic-clock.patch
#     Adds a disabled-by-default clock hook used only by HeadlessCapture. The
#     original bytecode's System.currentTimeMillis calls are already routed
#     through MIDletEnhancements by FreeJ2ME; the hook lets a gated comparison
#     advance that substituted clock by each shared route command's exact time.
#
#   freej2me-plus-deterministic-input.patch
#     Adds a disabled-by-default Display hook used only after the capture driver
#     gates the event thread inside a completed paint. It drains the ordinary
#     Canvas key callback at the route boundary, eliminating host-thread races
#     without bypassing the original game's InputState delivery path. In that
#     mode repaint publication uses Display's existing atomic paint slot, so a
#     non-gameplay key callback cannot wait on the serial monitor still held by
#     the gated previous paint.
#
#   freej2me-plus-node-composite-transform.patch
#     Without it the world is drawn from the origin looking down -Z whatever the
#     game does with the camera. Node.getTransformTo() accumulated
#     getTransform(), which is only the `matrix` component; this game poses every
#     node with setTranslation()/setOrientation(), which live in the separate
#     translate/rotate components. Graphics3D.render(World) gets the camera pose
#     through exactly that call, so it always got the identity. Symptoms: every
#     world pose in a route renders identically, and any level transition or
#     viewpoint change leaves a flat clear colour under a live HUD because the
#     destination geometry is outside an origin camera's frustum. The game also
#     calls getTransformTo() itself, to place the enemy target marker and the
#     muzzle flash.
for patch in "${PATCHES[@]}"; do
  log "applying $(basename "$patch")"
  # Upstream mixes LF and CRLF source files. Ignore only whitespace differences
  # while retaining the pinned-revision context and ordinary hunk checks.
  git -C "$EMU" apply --ignore-space-change "$patch"
done

log "compiling emulator"
rm -rf "$EMU/build-patched"; mkdir -p "$CLASSES"
find "$EMU/src" -name '*.java' -not -path "$EMU/src/libretro/*" > "$SCRATCH/srcs.txt"
"$JAVA_BIN/javac" -g -nowarn -source 8 -target 8 -encoding utf-8 \
  -d "$CLASSES" "@$SCRATCH/srcs.txt" 2>&1 | grep -vE 'warning|^Note:' || true
cp -r "$EMU/resources/." "$CLASSES/" 2>/dev/null || true

log "compiling headless capture driver"
rm -rf "$DRIVER"; mkdir -p "$DRIVER"
"$JAVA_BIN/javac" -cp "$CLASSES" -d "$DRIVER" "$REPO_ROOT/tools/transliteration/java-me/HeadlessCapture.java"

printf '%s' "$STAMP_WANT" > "$STAMP_FILE"
fi

[ "$BUILD_ONLY" = "1" ] && { log "build only; stopping"; exit 0; }

# ---------------------------------------------------------------- routes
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

# A scoped or lower-pass rerun must not inherit an older selected route from a
# pass it will not rewrite. Preserve unrelated routes, but remove this run's
# route directories from every existing pass before recording anything.
for pass_dir in "$OUT_DIR"/pass-*; do
  [ -d "$pass_dir" ] || continue
  for stem in "${routes[@]}"; do
    rm -rf "$pass_dir/$stem"
  done
  rmdir "$pass_dir" 2>/dev/null || true
done

run_route() { # run_route <out-dir> <route-stem> [extra emulator flags...]
  local dir="$1" stem="$2"; shift 2
  rm -rf "$dir"; mkdir -p "$dir"
  # A per-run working directory: FreeJ2ME writes its RMS record store beside the
  # process, so a fresh directory is what makes every route a fresh install.
  local work="$SCRATCH/work/$$-$RANDOM"
  rm -rf "$work"; mkdir -p "$work"
  if ! ( cd "$work" && "$JAVA_BIN/java" \
      --add-opens=java.base/java.lang=ALL-UNNAMED \
      --add-opens=java.base/java.util=ALL-UNNAMED \
      -Djava.awt.headless=true -Dfile.encoding=ISO_8859_1 \
      -cp "$CLASSES:$DRIVER" HeadlessCapture \
      --jar "$JAR" --width "$CANVAS_W" --height "$CANVAS_H" \
      --out "$dir" --script "$ROUTE_DIR/$stem.txt" --log 3 --backlight 0 "$@" \
      > "$dir/run.log" 2>&1 ); then
    log "FATAL: $stem failed; see $dir/run.log"
    rm -rf "$work"
    return 1
  fi
  rm -rf "$work"
  local shots
  shots="$(find "$dir" -name '*.png' | wc -l)"
  if [ "$shots" -eq 0 ]; then
    log "FATAL: $stem exited cleanly but wrote no frames; see $dir/run.log"
    return 1
  fi
  # Stamp the route beside the frames it produced. A partial re-run rewrites the
  # top-level manifest, and without a per-route stamp it would date every
  # route's keystrokes by this run -- vouching for captures it never made.
  sha256sum "$ROUTE_DIR/$stem.txt" | cut -d' ' -f1 > "$dir/route.sha256"
  log "  $stem: $shots frames"
}

mkdir -p "$OUT_DIR"
for pass in $(seq 1 "$PASSES"); do
  log "pass $pass of $PASSES"
  for stem in "${routes[@]}"; do
    run_route "$OUT_DIR/pass-$pass/$stem" "$stem"
  done
done

if [ "$DEBUG_MODES" = "1" ]; then
  log "emulator-only debug modes"
  run_route "$OUT_DIR/debug-wireframe/04-world-poses" 04-world-poses --m3g-wireframe
  run_route "$OUT_DIR/debug-untextured/04-world-poses" 04-world-poses --m3g-untextured
fi

# ---------------------------------------------------------------- manifest
row() { printf '%s\t%s\n' "$1" "$2"; }
{
  echo "# Java ME reference captures -- machine-readable provenance."
  echo "# Regenerate with tools/transliteration/capture_java_me_reference.sh."
  row captured_utc "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  row repo_head "$(git -C "$REPO_ROOT" rev-parse --short HEAD)"
  row jar "$(basename "$JAR")"
  row jar_sha256 "$(sha256sum "$JAR" | cut -d' ' -f1)"
  row canvas "${CANVAS_W}x${CANVAS_H}"
  row emulator_repo "$EMU_REPO"
  row emulator_commit "$EMU_COMMIT"
  for patch in "${PATCHES[@]}"; do
    printf 'emulator_patch\t%s\t%s\n' "tools/transliteration/java-me/$(basename "$patch")" \
      "$(sha256sum "$patch" | cut -d' ' -f1)"
  done
  row jvm "$JAVA_VERSION"
  row passes "$PASSES"
  row routes_captured "${routes[*]}"
  # Every route whose frames are in this root, not only the ones this
  # invocation captured: a partial re-run rewrites this file, and a hash list
  # that shrank would look like routes had disappeared. The hash comes from the
  # stamp each route's own capture left behind, so a partial re-run cannot
  # vouch for a route it did not run -- which is what hashing the whole route
  # directory here used to do.
  for stamp in "$OUT_DIR"/pass-1/*/route.sha256; do
    [ -f "$stamp" ] || continue
    printf 'route_sha256\t%s\t%s\n' "$(basename "$(dirname "$stamp")")" "$(cat "$stamp")"
  done
} > "$OUT_DIR/manifest.tsv"

log "captures written to $OUT_DIR"
