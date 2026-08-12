#!/usr/bin/env bash
set -euo pipefail

root_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
output=${1:?usage: tools/java/decompile_named_java.sh OUTPUT_DIRECTORY}

if [[ -e "$output" ]]; then
    echo "refusing to overwrite existing named source: $output" >&2
    exit 1
fi

work_dir=$(mktemp -d)
trap 'rm -rf "$work_dir"' EXIT

jadx --quiet \
    -r \
    --respect-bytecode-access-modifiers \
    --no-inline-methods \
    --mappings-path "$root_dir/java/reconstruction/mappings/m3g-n70/mappings.tiny" \
    --mappings-mode read \
    -d "$work_dir/jadx" \
    "$root_dir/_originals/Stalker_ru_nokn70.jar"

mkdir -p "$output"
cp "$work_dir"/jadx/sources/defpackage/*.java "$output"/
echo "wrote named N70 baseline to $output"
