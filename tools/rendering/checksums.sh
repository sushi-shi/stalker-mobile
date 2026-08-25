#!/usr/bin/env bash
#
# Shared verification for the checked render snapshots. Sourced by
# tools/rendering/render_snapshots.sh and by the `render-snapshots-*` Justfile
# recipes so the two cannot drift apart.
#
# `sha256sum --check` alone is not a verification of this directory, because
# every way of losing an entry from the manifest is a way of losing it from the
# check while the check still succeeds:
#
#   * a *deleted* line is not an error and not even a warning. The checker only
#     verifies the lines it is given, so removing a snapshot together with its
#     line leaves a green run over a smaller subject.
#   * a *mangled* line without `--strict` prints "WARNING: n lines are
#     improperly formatted" and still exits 0.
#   * a line that acquires a leading `#` becomes a **comment**. coreutils then
#     ignores it silently, with no warning, and `--strict` does not change that.
#     Measured: `--strict` exits 0 over such a file.
#
# So the floor counts well-formed checksum rows specifically, rather than lines,
# and only then hands the file to `sha256sum --strict`.

# One snapshot per renderer invocation in render_snapshots.sh.
SNAPSHOT_COUNT=5

# The manifest is tracked in the repository (the PNGs themselves are derived
# from fetched resources and stay ignored), so a fresh clone still has the
# baseline to verify a regeneration against.
CHECKSUMS_MANIFEST="${CHECKSUMS_MANIFEST:-$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/render-snapshots.sha256}"

verify_checksums() {
  local recorded
  recorded="$(grep -cE '^[0-9a-f]{64} [ *].+' "$CHECKSUMS_MANIFEST" || true)"
  if [ "$recorded" -ne "$SNAPSHOT_COUNT" ]; then
    echo "$CHECKSUMS_MANIFEST carries $recorded well-formed rows, expected $SNAPSHOT_COUNT" >&2
    return 1
  fi
  sha256sum --check --strict "$CHECKSUMS_MANIFEST"
}
