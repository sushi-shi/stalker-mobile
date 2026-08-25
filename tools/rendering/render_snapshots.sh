#!/usr/bin/env bash
set -euo pipefail

project_root="$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)"
database="$project_root/_reference/resources.sqlite3"
output="$project_root/_reference/render-snapshots"
renderer=(cargo run --quiet -p stalker-render --bin stalker-snapshot --)

# shellcheck source=tools/rendering/checksums.sh
source "$project_root/tools/rendering/checksums.sh"

# The workspace root. This used to be `$project_root/port`, a directory that no
# longer exists, so the only regeneration path for the checked snapshots had
# been failing at its first line while `render-snapshots-check` went on hashing
# the PNGs it could no longer reproduce.
cd "$project_root"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4 \
  --archive nokia-6630_en.jar \
  --output "$output/industry-standard.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4 \
  --archive nokia-6230i_en.jar \
  --output "$output/industry-6230i.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4 \
  --archive nokia-n70_ru.jar \
  --output "$output/industry-n70.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 f7fd1669aa982b7df07cb49e69dfc08ede014edd1d2ef8b83f914b33aaad0dda \
  --archive nokia-6630_en.jar \
  --output "$output/green-acid-additive.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4 \
  --archive nokia-6630_en.jar \
  --output "$output/barrel-culling.png"

cd "$output"
if [ "${STALKER_RENDER_SNAPSHOTS_UPDATE:-}" = 1 ]; then
  # Re-recording is deliberate and reviewed: look at every regenerated image
  # first and say in the commit what moved and why. The verification below then
  # runs over the file just written, so a re-record that produced the wrong
  # number of snapshots still fails.
  sha256sum -- *.png > "$CHECKSUMS_MANIFEST"
fi
verify_checksums
