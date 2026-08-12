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

decompile m3g-en-nokia6630 "$root_dir/_originals/Stalker_en_nok6630.jar"
decompile m3g-ru-n70 "$root_dir/_originals/Stalker_ru_nokn70.jar"
decompile m3g-ru-e61 "$root_dir/_originals/Stalker_ru_noke61.jar"
decompile custom-general-en-v3x "$root_dir/_originals/Stalker_en_motrazrv3x.jar"
decompile custom-general-legacy-l6 "$root_dir/_originals/Stalker_L6.jar"
decompile custom-general-ru-l6 "$root_dir/_originals/Stalker_ru_motl6.jar"
decompile custom-se-en-k300 "$root_dir/_originals/Stalker_en_SerK300.jar"
decompile custom-low-en-lgc1100 "$root_dir/_originals/Stalker_en_lgc1100.jar"

echo "Decompiled representative builds into $output_root"
