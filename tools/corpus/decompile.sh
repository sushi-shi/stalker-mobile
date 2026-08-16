#!/usr/bin/env bash
set -euo pipefail

root_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
output_root="$root_dir/_reference/decompiled"

decompile() {
    local label=$1
    local archive=$2
    local output="$output_root/$label"

    mkdir -p "$output"
    cfr "$archive" \
        --outputdir "$output" \
        --renamedupmembers true \
        --caseinsensitivefs true \
        --silent true
}

decompile m3g-en-nokia6630 "$root_dir/_originals/nokia-6630_en.jar"
decompile m3g-ru-n70 "$root_dir/_originals/nokia-n70_ru.jar"
decompile m3g-ru-e61 "$root_dir/_originals/nokia-e61_ru.jar"
decompile custom-general-en-v3x "$root_dir/_originals/motorola-razr-v3x_en.jar"
decompile custom-general-legacy-l6 "$root_dir/_originals/motorola-l6_en.jar"
decompile custom-general-ru-l6 "$root_dir/_originals/motorola-l6_ru.jar"
decompile custom-se-en-k300 "$root_dir/_originals/sony-ericsson-k300_en.jar"
decompile custom-low-en-lgc1100 "$root_dir/_originals/lg-c1100_en.jar"

echo "Decompiled representative builds into $output_root"
