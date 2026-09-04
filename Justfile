set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

python := if os() == "windows" { "python" } else { "python3" }
pnpm := if os() == "windows" { "pnpm.cmd" } else { "pnpm" }

default:
    @just --list

# --- Fresh clone -------------------------------------------------------------

# Fresh clone to buildable: fetch resources, classify builds, catalog assets.
bootstrap resources="":
    {{python}} tools/originals/fetch.py {{quote(resources)}}
    just classify
    just catalog
    just web-install

[private]
[working-directory: "web"]
web-install:
    {{pnpm}} install --frozen-lockfile

# Fresh clone to native executables, named Java JAR, and complete local website.
build resources="": (bootstrap resources)
    cargo build --locked --workspace
    just java-build
    just site-build

# Fresh clone to the browser game and museum, without native or Java builds.
build-web resources="": (bootstrap resources) site-build

# Reproduce the pinned release asset from a resources checkout (no upload).
resources-package source:
    {{python}} tools/originals/package.py {{quote(source)}}

# Rebuild build fingerprints and lineage classifications.
classify:
    {{python}} tools/corpus/classify.py --output _reference/builds.tsv

# Rebuild the deduplicated resource database and flat index.
catalog:
    {{python}} tools/corpus/catalog_resources.py

# Verify the evidence directory against builds.toml's payload hashes.
originals-verify:
    {{python}} tools/originals/verify.py

# Decompile the representative Java ME variants.
decompile:
    tools/corpus/decompile.sh

# --- Test batteries ----------------------------------------------------------

# Run all native parser, engine, and scene tests plus the Java battery.
test:
    python3 -m unittest discover -s tools/tests
    just java-check
    just amr-oracle-check
    cargo test --workspace

# Check the platform-neutral modern runtime and its browser target.
modern-check:
    cargo test -p stalker-content -p stalker-engine -p stalker-present
    cargo test -p stalker-dialogue-oracle
    cargo check -p stalker-web --target wasm32-unknown-unknown
    cd web && pnpm check

# Every gate the project has. See CLAUDE.md for the contract.
check:
    python3 -m unittest discover -s tools/tests
    python3 tools/corpus/validate_symbol_map.py
    just java-builds-check
    just build-shapes
    just localization-check
    just java-check
    just port-oracle-check
    just port-call-graph-check
    just port-method-audit-check
    just port-reachability-check
    just render-snapshots-check
    just rust-semantic-literals-check
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo check -p stalker-web --target wasm32-unknown-unknown
    cd web && pnpm check
    just site-browser-test
    nix flake check --no-build --all-systems

# --- Corpus and reconstruction evidence --------------------------------------

# Decode every recovered .amr through the bit-exact 3GPP reference and compare.
amr-oracle-check:
    python3 tools/audio/check_amr_reference.py

# Reprint the AMR pin table for crates/stalker-audio/tests/n70_audio.rs.
amr-oracle-pins:
    python3 tools/audio/check_amr_reference.py --print-pins

# Rebuild bytecode-level Java symbol fingerprints and match candidates.
java-symbols:
    python3 tools/corpus/catalog_java_symbols.py

# Verify every reviewed semantic name against archive/class hashes.
java-symbols-check:
    python3 tools/corpus/validate_symbol_map.py

# Compare every class tree with its declared lineage representative.
java-variants:
    python3 tools/corpus/analyze_java_variants.py

# Report what differs between two builds, by name rather than by count.
build-diff a b:
    python3 tools/corpus/report_build_variation.py --pair {{a}} {{b}} --methods

# Summarise what varies along one axis with the others held fixed.
build-axis axis="language":
    python3 tools/corpus/report_build_variation.py --axis {{axis}}

# Expand every reviewed shape group and verify its membership digests.
build-shapes:
    #!/usr/bin/env bash
    set -euo pipefail
    for ledger in java/reconstruction/variants/*.toml; do
        python3 tools/corpus/report_build_variation.py --expand-shapes "$ledger"
    done

# Re-extract the localized font/text tables from their recorded source packs.
localization:
    python3 tools/corpus/extract_localization.py

# Verify the localization extract and the checked-in ru.ftl catalog reproduce.
localization-check:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -d _reference/localization ]; then
        python3 tools/corpus/extract_localization.py --check
    else
        python3 tools/corpus/extract_localization.py
    fi
    python3 tools/corpus/decode_localization.py --check

# --- Named Java reconstruction ----------------------------------------------

# Verify reviewed per-build method policies against every reviewed ledger.
java-method-variants-check:
    python3 tools/java/validate_java_method_variants.py
    python3 tools/java/validate_java_method_variants.py --ledger java/reconstruction/variants/world-m3g.toml
    python3 tools/java/validate_java_method_variants.py --ledger java/reconstruction/variants/loading-screen-m3g.toml
    python3 tools/java/validate_java_method_variants.py --ledger java/reconstruction/variants/loading-screen-mascot.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/resource-manager-m3g.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/resource-manager-mascot.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/application-m3g.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/application-mascot.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/application-custom-general.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/application-custom-low.toml
    python3 tools/java/validate_java_method_variants.py --ledger java/reconstruction/variants/game-canvas-m3g.toml
    python3 tools/java/validate_java_method_variants.py --ledger java/reconstruction/variants/game-canvas-mascot.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/game-canvas-custom-general.toml
    python3 tools/java/validate_java_signature_variants.py --ledger java/reconstruction/variants/game-canvas-custom-low.toml

# Verify the typed shared dialogue database matches canonical recovered data.
java-dialogue-check:
    python3 tools/java/generate_dialogue_scripts.py --check

# Verify complete multi-build provenance and source-layer composition.
java-builds-check:
    python3 tools/corpus/validate_java_builds.py
    python3 tools/corpus/validate_content_policies.py

# Verify the complete semantically named canonical N70 working source.
java-named-check:
    python3 tools/java/validate_named_java.py

# Regenerate the evidence-backed semantic constant sources.
java-constants:
    python3 tools/java/generate_semantic_constants.py

# Verify generated constants and that no unexplained literals were introduced.
java-literals-check:
    python3 tools/java/generate_semantic_constants.py --check
    python3 tools/java/validate_named_java_literals.py

# Compare recovered arithmetic/conversion opcodes with the original classes.
java-numeric-shape-check:
    python3 tools/java/validate_java_numeric_shape.py

# Type-check the complete application source against the Java ME API surface.
java-typecheck:
    python3 tools/java/compile_named_java.py

# Compile the application classes and package a deterministic, stub-free JAR.
java-build:
    python3 tools/java/compile_named_java.py --jar target/java/stalker-java.jar

# Run canonical behavior tests and cross-build conformance tests.
java-test:
    bash tools/java/test_java.sh

# Validate the named source, its evidence, its build, and its behavior.
java-check:
    just java-named-check
    just java-literals-check
    just java-method-variants-check
    just java-dialogue-check
    just java-numeric-shape-check
    just ownership-ledger-check
    just port-state-ownership-check
    just game-state-fields-check
    python3 tools/java/report_named_java_coverage.py --summary-only
    just java-build
    just java-test

# --- Transliteration gates ---------------------------------------------------

# Regenerate the Rust transliteration's field-ownership ledger.
ownership-ledger:
    python3 tools/transliteration/generate_ownership_ledger.py

# Verify the ownership ledger matches the current symbol map.
ownership-ledger-check:
    python3 tools/transliteration/generate_ownership_ledger.py --check

# Compare all 667 Java fields with persistent Rust structures; reject mirrors.
port-state-ownership-check:
    python3 tools/transliteration/validate_port_state_ownership.py

# Regenerate the transliterated GameState field block from the recovered Java.
game-state-fields:
    python3 tools/transliteration/generate_game_state_rust.py

# Verify the generated GameState field block is current.
game-state-fields-check:
    python3 tools/transliteration/generate_game_state_rust.py --check

# Compare retail (recovered Java) and candidate (Rust port) state, field by field.
port-oracle-check:
    python3 tools/transliteration/compare_parse_oracle.py --all
    python3 tools/transliteration/compare_parse_oracle.py --lineages

# Record improved retail-vs-candidate coverage after reviewing it.
port-oracle-update scenario="data-pack":
    python3 tools/transliteration/compare_parse_oracle.py --scenario {{scenario}} --update-ratchet

# Compare original-bytecode semantic call edges with the Rust production path.
port-call-graph-check:
    python3 tools/transliteration/validate_port_call_graphs.py

# Prove translated callable targets are connected to the native executable.
port-reachability-check:
    python3 tools/transliteration/validate_port_reachability.py

# Compare reviewed Java/Rust bodies through complete AST node crosswalks.
port-method-audit-check:
    python3 tools/transliteration/validate_port_method_audit.py

# List stalker-game-xlat functions not yet covered by a semantic crosswalk.
port-rust-function-audit:
    python3 tools/transliteration/validate_port_method_audit.py --list-unmapped-rust

# Capture FreeJ2ME-Plus and this port on the same routes, compare the frames
# (~25 min; see tools/transliteration/compare_java_me_frames.py for the metric).
java-me-frames:
    tools/transliteration/capture_java_me_reference.sh --passes 2
    tools/transliteration/capture_port_frames.sh --passes 2
    python3 tools/transliteration/compare_java_me_frames.py --json _reference/java-me-captures/diff/report.json

# Compare the frames already captured, without re-running either runtime.
java-me-frames-check:
    python3 tools/transliteration/compare_java_me_frames.py --json _reference/java-me-captures/diff/report.json

# Record new per-label agreement after reviewing every diff image.
java-me-frames-update:
    python3 tools/transliteration/compare_java_me_frames.py --update-ratchet

# --- Rendering gates ---------------------------------------------------------

# Regenerate and verify deterministic textured scene reference snapshots.
render-snapshots:
    tools/rendering/render_snapshots.sh

# Verify the checked snapshots are unmodified AND the renderer reproduces them.
render-snapshots-check:
    just render-snapshots-verify-artifacts
    cargo test -p stalker-render --test catalog_snapshots

# Re-record the checked snapshots after reviewing every regenerated image.
render-snapshots-update:
    STALKER_RENDER_SNAPSHOTS_UPDATE=1 tools/rendering/render_snapshots.sh

# Verify only that the checked snapshot artifacts are unmodified.
render-snapshots-verify-artifacts:
    #!/usr/bin/env bash
    set -euo pipefail
    source tools/rendering/checksums.sh
    cd _reference/render-snapshots && verify_checksums

# Render one scene through both the CPU reference and the GPU shader; compare.
render-differential-check:
    cargo test -p stalker-render --test differential_gpu -- --nocapture

# Verify semantic-literal hygiene in the Rust tree.
rust-semantic-literals-check:
    python3 tools/rust/validate_semantic_literals.py

# --- Site and packaging ------------------------------------------------------

# Compile the shared Rust scene viewer to browser WebAssembly.
site-wasm:
    cd web && pnpm wasm

# Export the local research dataset including source blobs and derived media.
site-data-full:
    cd web && pnpm data:full

# Export metadata-only deployable data; no source blobs or derived game media.
site-data-safe:
    cd web && pnpm data:safe

# Write the deployable play content tree (languages from crates/stalker-content).
site-data-play:
    cd web && pnpm data:play

# Build the complete local research museum.
[working-directory: "web"]
site-build:
    {{pnpm}} build:full

# Build the metadata-only publication profile.
[working-directory: "web"]
site-build-safe:
    {{pnpm}} build:safe

# Rebuild the full museum and compare real WASM browser pixels/UI with goldens.
site-browser-test: site-build
    cd web && node tests/browser/firefox-goldens.mjs
    cd web && node tests/browser/resident-memory.mjs
    cd web && pnpm test:browser

# Deliberately replace browser goldens after reviewing the rendered changes.
site-browser-update: site-build
    cd web && node tests/browser/firefox-goldens.mjs --update
    cd web && pnpm test:browser:update

# Compare the pinned Firefox/WebGL2 multi-angle Room1 canary only.
site-browser-firefox-test:
    cd web && node tests/browser/firefox-goldens.mjs

# Deliberately replace the pinned Firefox/WebGL2 Room1 canary after review.
site-browser-firefox-update:
    cd web && node tests/browser/firefox-goldens.mjs --update

# Package the native desktop app (no game content; see fetch-resources).
package-desktop:
    cargo build --release -p stalker-desktop
    rm -rf target/package/stalker-desktop
    mkdir -p target/package/stalker-desktop
    cp target/release/stalker-desktop target/package/stalker-desktop/
    printf '%s\n' \
        'Stalker (2007, Qplaze) — recovered native runtime' \
        '' \
        'Run the museum inspection viewer:' \
        '    ./stalker-desktop --jar <path-to-original-archive>' \
        'Play the recovered campaign:' \
        '    ./stalker-desktop --jar <path-to-original-archive> --play' \
        'Play over an unpacked content tree, languages included:' \
        '    ./stalker-desktop --content <play-export>/content --play' \
        '' \
        'The original game archive is not included; supply your own copy.' \
        'A raw archive carries one language and no way to say which, so the' \
        'settings screen has no language row on the --jar route. An unpacked' \
        'content tree carries a languages/ directory, and the row then offers' \
        'whatever that directory holds - which is what the website ships.' \
        > target/package/stalker-desktop/README.txt
    tar -C target/package -czf target/package/stalker-desktop-linux-x86_64.tar.gz stalker-desktop
    @echo "packaged target/package/stalker-desktop-linux-x86_64.tar.gz"

# Build and verify the deployable web play tree on the safe profile.
package-web-play: site-build-safe
    python3 tools/package/verify_web_play_profile.py web/_dist
    @echo "deployable safe play tree: web/_dist"

# Run the native Linux game with the canonical N70 archive by default.
game jar="_originals/nokia-n70_ru.jar":
    cargo run --manifest-path Cargo.toml -p stalker-linux -- --jar {{quote(jar)}}

# Serve existing generated data with Astro's live development server.
# Serve the built site from web/_dist -- run `just site-build` first.
[working-directory: "web"]
website:
    {{pnpm}} preview

# Astro's live dev server, for encyclopedia/styling work only. The play page
# and museum canvases dynamically import the built WASM from _public, which
# Vite's dev transform refuses -- they only work on the built site
# (`just site-build` then `just website`).
website-dev:
    cd web && pnpm dev
