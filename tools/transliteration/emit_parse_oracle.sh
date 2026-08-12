#!/usr/bin/env bash
# Emit the retail parse dump for one build's `/d` data pack.
#
# Runs the recovered N70 parsers over the original bytes and prints every table
# they produce. The Rust port emits the same dump from its transliteration; the
# two must be byte-identical. See docs/PORT_PROGRESS.md.
#
# The JAR's non-class entries are placed on the classpath so that
# `getResourceAsStream("/d")` resolves exactly as it does on a device, and
# ResourceManager's class initialiser opens the real pack. Nothing on the parse
# path is stubbed.
#
# Usage: tools/transliteration/emit_parse_oracle.sh [scenario] [archive.jar] [output-file]
set -euo pipefail

scenario="${1:-data-pack}"
shift || true

root="$(cd "$(dirname "$0")/../.." && pwd)"
# Resolve before any `cd`, so a relative argument still works.
archive="$(realpath "${1:-$root/_originals/Stalker_ru_nokn70.jar}")"
output="${2:-/dev/stdout}"
source_root="$root/java/src/main/java/defpackage"
test_root="$root/java/src/test/java/defpackage"

temporary="$(mktemp -d)"
trap 'rm -rf -- "$temporary"' EXIT

javac --release 8 -nowarn -d "$temporary/classes" \
  $(find "$root/java/api-stubs" -name '*.java') \
  "$source_root"/*.java 2>/dev/null

javac --release 8 -nowarn -cp "$temporary/classes" -d "$temporary/classes" \
  "$test_root/OracleDump.java" "$test_root/ParseOracle.java" 2>/dev/null

# Extract only the resources. Class entries would shadow the recovered classes.
mkdir -p "$temporary/resources"
(cd "$temporary/resources" && unzip -oq "$archive" -x '*.class' 'META-INF/*')

java_arguments=()
descriptor="${archive%.*}.jad"
if [[ -f "$descriptor" ]]; then
  site_url="$(awk 'index($0, ":") { colon = index($0, ":"); key = substr($0, 1, colon - 1); if (tolower(key) == "siteurl") { value = substr($0, colon + 1); sub(/^[[:space:]]*/, "", value); sub(/\r$/, "", value); print value; exit } }' "$descriptor")"
  if [[ -n "$site_url" ]]; then
    java_arguments+=("-Dmidlet.SiteURL=$site_url")
  fi
fi

java "${java_arguments[@]}" -cp "$temporary/classes:$temporary/resources" \
  defpackage.ParseOracle "$scenario" > "$output"
