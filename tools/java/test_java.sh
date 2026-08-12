#!/usr/bin/env bash
# Compile and run the reconstructed Java behavior and cross-build corpus tests.
set -euo pipefail

project_root=$(cd "$(dirname "$0")/../.." && pwd)
test_work=$(mktemp -d)
trap 'rm -rf -- "$test_work"' EXIT

classes_dir="$test_work/classes"
mkdir -p "$classes_dir"
mapfile -t stub_sources < <(find "$project_root/java/api-stubs" -name '*.java' -print | sort)
mapfile -t main_sources < <(find "$project_root/java/src/main/java" -name '*.java' -print | sort)
mapfile -t test_sources < <(find "$project_root/java/src/test/java" -name '*.java' -print | sort)

javac --release 8 -nowarn -encoding UTF-8 -d "$classes_dir" \
    "${stub_sources[@]}" "${main_sources[@]}" "${test_sources[@]}"

java -cp "$classes_dir" defpackage.CanonicalBehaviorTest
java -cp "$classes_dir" org.stalkermobile.preserved.GameStateTest

for reference_jar in \
    "$project_root/_originals/Stalker_ru_nokn70.jar" \
    "$project_root/_originals/Stalker_en_nok6630.jar" \
    "$project_root/_originals/Stalker_en_SerK300.jar"; do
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
        unzip -q -j "$project_root/_originals/$download" "$member" -d "$extract_dir"
        original_jar="$extract_dir/$member"
    else
        original_jar="$project_root/_originals/$archive"
    fi

    balance_profile=m3g
    if [[ "$lineage" == "custom-se" ]]; then
        balance_profile=mascot
    elif [[ "$archive" == "Stalker_cz_nokn70.jar" ]]; then
        balance_profile=m3g-czech-n70
    fi

    java -cp "$classes_dir:$original_jar" \
        org.stalkermobile.preserved.GameStateTest \
        compare-original-balance "$balance_profile"
    java -cp "$classes_dir:$original_jar" \
        org.stalkermobile.preserved.GameStateTest compare-original-armor
    checked=$((checked + 1))
done < "$project_root/_reference/builds.tsv"

if [[ "$checked" -ne 29 ]]; then
    echo "expected 29 M3G/Mascot payloads, checked $checked" >&2
    exit 1
fi
echo "validated Java behavior and cross-build policies against $checked original payloads"
