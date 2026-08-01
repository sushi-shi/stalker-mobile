#!/usr/bin/env bash
set -euo pipefail

project_root=$(cd "$(dirname "$0")/../../../../.." && pwd)
test_work=$(mktemp -d)
trap 'rm -rf "$test_work"' EXIT

classes_dir="$test_work/classes"
mkdir -p "$classes_dir"
javac -d "$classes_dir" \
    "$project_root/preservation/java/shared/m3g-mascot/src/ItemType.java" \
    "$project_root/preservation/java/shared/m3g-mascot/src/GameState.java" \
    "$project_root/preservation/java/shared/m3g-mascot/test/GameStateTest.java"
java -cp "$classes_dir" org.stalkermobile.preserved.GameStateTest

for reference_jar in \
    "$project_root/originals/Stalker_ru_nokn70.jar" \
    "$project_root/originals/Stalker_en_nok6630.jar" \
    "$project_root/originals/Stalker_en_SerK300.jar"; do
    java -cp "$classes_dir:$reference_jar" \
        org.stalkermobile.preserved.GameStateTest compare-original
done

checked=0
while IFS=$'\t' read -r archive _sha _bytes _classes lineage _rest; do
    if [[ "$archive" == "archive" ]]; then
        continue
    fi
    if [[ "$lineage" != "m3g" && "$lineage" != "custom-se" ]]; then
        continue
    fi

    if [[ "$archive" == *::* ]]; then
        download=${archive%%::*}
        member=${archive#*::}
        extract_dir="$test_work/extracted/$checked"
        mkdir -p "$extract_dir"
        unzip -q -j "$project_root/originals/$download" "$member" -d "$extract_dir"
        original_jar="$extract_dir/$member"
    else
        original_jar="$project_root/originals/$archive"
    fi

    if ! java -cp "$classes_dir:$original_jar" \
        org.stalkermobile.preserved.GameStateTest compare-original-armor; then
        echo "original armor comparison failed for $archive" >&2
        exit 1
    fi
    checked=$((checked + 1))
done < "$project_root/reference/builds.tsv"

if [[ "$checked" -ne 29 ]]; then
    echo "expected 29 M3G/Mascot payloads, checked $checked" >&2
    exit 1
fi
echo "validated named armor records against $checked original payloads"
