#!/usr/bin/env bash
set -euo pipefail

project_root="$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)"
database="$project_root/_reference/resources.sqlite3"
output="$project_root/_reference/render-snapshots"
renderer=(cargo run --quiet -p stalker-render --bin stalker-snapshot --)

cd "$project_root/port"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4 \
  --archive Stalker_en_nok6630.jar \
  --output "$output/industry-standard.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4 \
  --archive Stalker_en_nok6230i.jar \
  --output "$output/industry-6230i.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 7ce450c1579113705a458658309757e33550536baeea2a598fc4f3fb3cb96de4 \
  --archive Stalker_ru_nokn70.jar \
  --output "$output/industry-n70.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 f7fd1669aa982b7df07cb49e69dfc08ede014edd1d2ef8b83f914b33aaad0dda \
  --archive Stalker_en_nok6630.jar \
  --output "$output/green-acid-additive.png"

"${renderer[@]}" \
  --database "$database" \
  --model-sha256 e5298305bf96301e845b64f63f626acced3f3d546e600215f983ddef950f81d4 \
  --archive Stalker_en_nok6630.jar \
  --output "$output/barrel-culling.png"

cd "$output"
sha256sum --check checksums.sha256
