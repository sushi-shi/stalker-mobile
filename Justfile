set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

# Show the available project workflows.
default:
    @just --list

# Rebuild build fingerprints and lineage classifications.
classify:
    python3 tools/corpus/classify.py > _reference/builds.tsv

# Rebuild the deduplicated resource database and flat index.
catalog:
    python3 tools/corpus/catalog_resources.py

# Decompile the representative Java ME variants.
decompile:
    tools/corpus/decompile.sh

# Compare the AMR-NB decoder against the 3GPP fixed-point reference.
#
# AMR-NB is specified as bit-exact integer arithmetic, so the reference is an
# exact oracle rather than an approximate one: this decodes every recovered
# `.amr` payload through both `stalker-amr-decode` and opencore-amrnb and
# fails on the first differing sample. It also re-derives the sha256 pins the
# corpus test carries, so those pins cannot silently drift away from the
# reference they claim to come from. Skips when `_originals/` is absent;
# missing tools are an error, since the dev shell supplies them.
amr-oracle-check:
    python3 tools/audio/check_amr_reference.py

# Reprint the AMR pin table for crates/stalker-audio/tests/n70_audio.rs.
#
# Re-pinning is a reviewed act: the digests change only when the corpus gains
# a payload, never because the decoder changed.
amr-oracle-pins:
    python3 tools/audio/check_amr_reference.py --print-pins

# Run all native parser and scene tests.
test:
    python3 -m unittest discover -s tools/tests
    just java-check
    just amr-oracle-check
    cargo test --workspace

# Check the platform-neutral modern runtime and its real-JAR vertical slice.
modern-check:
    cargo test -p stalker-content -p stalker-engine -p stalker-present
    cargo test -p stalker-dialogue-oracle
    cargo check -p stalker-web --target wasm32-unknown-unknown
    cd web && pnpm check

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

# Expand every reviewed shape group into readable archive names and verify
# each declared membership digest against the bytecode catalog.
build-shapes:
    #!/usr/bin/env bash
    set -euo pipefail
    for ledger in java/reconstruction/variants/*.toml; do
        python3 tools/corpus/report_build_variation.py --expand-shapes "$ledger"
    done

# Re-extract the localized font/text tables from their recorded source packs.
localization:
    python3 tools/corpus/extract_localization.py

# Verify the checked localization extract still reproduces from its provenance.
localization-check:
    python3 tools/corpus/extract_localization.py --check

# Verify reviewed per-build method policies against every rich GameState class.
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

# Report exact reviewed-vs-total member-name coverage for the canonical tree.
java-named-coverage:
    python3 tools/java/report_named_java_coverage.py

# Regenerate the evidence-backed semantic constant sources.
java-constants:
    python3 tools/java/generate_semantic_constants.py

# Verify generated constants and that no unexplained literals were introduced.
java-literals-check:
    python3 tools/java/generate_semantic_constants.py --check
    python3 tools/java/validate_named_java_literals.py

# Regenerate the Rust transliteration's field-ownership ledger.
ownership-ledger:
    python3 tools/transliteration/generate_ownership_ledger.py

# Verify the ownership ledger matches the current symbol map.
ownership-ledger-check:
    python3 tools/transliteration/generate_ownership_ledger.py --check

# Compare all 667 Java fields with persistent Rust structures and reject mirrors.
port-state-ownership-check:
    python3 tools/transliteration/validate_port_state_ownership.py

# Regenerate the transliterated GameState field block from the recovered Java.
game-state-fields:
    python3 tools/transliteration/generate_game_state_rust.py

# Verify the generated GameState field block is current.
game-state-fields-check:
    python3 tools/transliteration/generate_game_state_rust.py --check

# Compare recovered arithmetic/conversion opcodes with the original class files.
java-numeric-shape-check:
    python3 tools/java/validate_java_numeric_shape.py

# Compare retail (recovered Java) and candidate (Rust port) state, field by field.
#
# The scenario list is read from ParseOracle.java, not written here: a scenario
# that exists but is not compared would otherwise look like coverage.
port-oracle-check:
    python3 tools/transliteration/compare_parse_oracle.py --all
    python3 tools/transliteration/compare_parse_oracle.py --lineages

# Compare original-bytecode semantic call edges with the Rust production path.
# State equality cannot detect a correct transliteration with no live caller.
port-call-graph-check:
    python3 tools/transliteration/validate_port_call_graphs.py

# Prove translated callable targets are connected to the native executable.
# Java uses a conservative MIDlet/Canvas-rooted class-hierarchy closure; Rust
# uses compiler/linker-resolved references from main plus registered Bevy
# callback roots. Explicit exceptions are AST-hash locked and separately
# classified rather than hidden in a coverage percentage.
port-reachability-check:
    python3 tools/transliteration/validate_port_reachability.py

# Compare manually reviewed Java/Rust bodies and declarations through complete
# AST node crosswalks and lock both trees to the original evidence. The two
# denominators include constructors/class initializers and every canonical
# field/global/constant declaration, including items in nested Rust modules.
port-method-audit-check:
    python3 tools/transliteration/validate_port_method_audit.py

# Inventory the other direction: every non-test stalker-game-xlat function
# that is not fully covered by a semantic Java/Rust AST crosswalk. This is a
# report until every candidate-only helper/adapter has been reviewed.
port-rust-function-audit:
    python3 tools/transliteration/validate_port_method_audit.py --list-unmapped-rust

# Compare the archive-reading scenarios across one build per engine lineage.
#
# The port models the N70 build's *code*, but its parsers are meant to read any
# build's *data*. Sweeping only N70 left that untested for 45 of 46 payloads.
port-oracle-lineages:
    python3 tools/transliteration/compare_parse_oracle.py --lineages

# Record improved retail-vs-candidate coverage after reviewing it.
port-oracle-update scenario="data-pack":
    python3 tools/transliteration/compare_parse_oracle.py --scenario {{scenario}} --update-ratchet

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

# Drive the same route scripts into FreeJ2ME-Plus and this port, then compare
# the frames layer by layer.
#
# Two runtimes, one set of keystrokes. The emulator is a *second opinion*, never
# the handset: the JAR ships no `javax`, so MIDP/LCDUI/RMS/MMAPI/JSR-184 can only
# be reimplemented, and agreement means two independent reimplementations of the
# same original bytecode reached the same place.
#
# 2D frames are compared exactly. 3D frames are compared **structurally**,
# because FreeJ2ME-Plus implements no lighting at all -- an exact 3D comparison
# would be green only if our recovered lighting were deleted. See the module
# docstring of tools/transliteration/compare_java_me_frames.py for the metric and its controls.
#
# Costs about 25 minutes: the opening narrative is a timed 60 s auto-scroll and
# every one of the six world routes pays it, twice, once per capture pass.
java-me-frames:
    tools/transliteration/capture_java_me_reference.sh --passes 2
    tools/transliteration/capture_port_frames.sh --passes 2
    python3 tools/transliteration/compare_java_me_frames.py --json _reference/java-me-captures/diff/report.json

# Compare the frames already captured, without re-running either runtime.
java-me-frames-check:
    python3 tools/transliteration/compare_java_me_frames.py --json _reference/java-me-captures/diff/report.json

# Re-capture only this port's frames and compare against the existing reference.
java-me-frames-port:
    tools/transliteration/capture_port_frames.sh --passes 2
    python3 tools/transliteration/compare_java_me_frames.py --json _reference/java-me-captures/diff/report.json

# Record new per-label agreement. Only after looking at every diff image the
# comparison wrote; the ratchet fails on improvement as well as regression
# precisely so that this stays a deliberate act.
java-me-frames-update:
    python3 tools/transliteration/compare_java_me_frames.py --update-ratchet

# Regenerate and verify deterministic textured scene reference snapshots.
render-snapshots:
    tools/rendering/render_snapshots.sh

# Verify the checked native snapshots -- both that the files are unmodified
# **and** that the renderer still produces them.
#
# The hash check alone is not a renderer gate: it proves five PNGs on disk have
# not been edited, which stays green while the rasteriser is gutted. The
# corpus test is the half that actually renders and compares pixels.
render-snapshots-check:
    just render-snapshots-verify-artifacts
    cargo test -p stalker-render --test catalog_snapshots

# Re-record the checked snapshots after a reviewed visual change. Look at every
# regenerated image first and say in the commit what moved and why; the check
# above is what stops shading drifting unnoticed, so re-recording is deliberate.
render-snapshots-update:
    STALKER_RENDER_SNAPSHOTS_UPDATE=1 tools/rendering/render_snapshots.sh

# Verify only that the checked artifacts are unmodified. Not a renderer gate;
# see `render-snapshots-check`.
#
# `--strict` and the line count are both load-bearing: plain `sha256sum -c`
# exits 0 over a mangled line, and it never notices a line that was deleted
# along with its snapshot.
render-snapshots-verify-artifacts:
    #!/usr/bin/env bash
    set -euo pipefail
    source tools/rendering/checksums.sh
    cd _reference/render-snapshots && verify_checksums

# Compare the CPU reference renderer against the GPU shader on the same scenes.
#
# The encyclopedia's preview images and the museum's live canvas are two
# different rasterisers; this is the only thing that renders one scene through
# both. It needs a real adapter and prints a capitalised SKIPPED line when the
# machine has none -- a skip is not a pass. `cargo test --workspace` runs it too.
render-differential-check:
    cargo test -p stalker-render --test differential_gpu -- --nocapture

# Check Rust formatting, lints, the WASM target, and the Astro application.
rust-semantic-literals-check:
    python3 tools/rust/validate_semantic_literals.py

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

# Compile the shared Rust scene viewer to browser WebAssembly.
site-wasm:
    cd web && pnpm wasm

# Export a local research dataset including source blobs and derived media.
site-data-full:
    cd web && pnpm data:full

# Export metadata-only deployable data; no source blobs or derived game media.
site-data-safe:
    cd web && pnpm data:safe

# Write the deployable play content as an unpacked tree: exactly the members
# the engine reads to run the game, plus one directory per language holding
# its manifest and its `d` pack - recovered where the original shipped one,
# cut from recovered pixels where it did not. Which languages there are comes
# from the authored tree in `crates/stalker-content/languages/`.
site-data-play:
    cd web && pnpm data:play

# Build the complete local research museum.
site-build:
    cd web && pnpm build:full

# Verify the evidence directory against builds.toml's payload hashes.
originals-verify:
    python3 tools/originals/verify.py

# Pack the evidence directory as the deterministic release asset. Upload the
# result to the `originals-v1` GitHub release; `nix run .#fetch-originals`
# brings it back down and verifies it.
originals-pack:
    tar --sort=name --owner=0 --group=0 --numeric-owner \
        --mtime='2007-01-01 00:00:00Z' -cf - -C . _originals \
        | gzip -n > _temp/stalker-originals-v1.tar.gz
    sha256sum _temp/stalker-originals-v1.tar.gz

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

# Measure what the level exhibits actually keep resident on the GPU, with
# every build of each level held at once, and hold them to written budgets.
site-resident-memory-test:
    cd web && node tests/browser/resident-memory.mjs

# Deliberately replace the pinned Firefox/WebGL2 Room1 canary after review.
site-browser-firefox-update:
    cd web && node tests/browser/firefox-goldens.mjs --update

# Build the metadata-only publication profile.
site-build-safe:
    cd web && pnpm build:safe

# Package the native desktop app: a runnable bundle with the release
# binary and usage notes. The bundle itself ships no game content; the
# archive is git-supplied — fetched from the repository's originals
# release (`nix run .#fetch-originals`) and passed with --jar.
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

# Build and verify the deployable web play tree on the safe profile: the play
# page, the WASM engine and the unpacked content ship; the research corpus
# does not.
package-web-play: site-build-safe
    python3 tools/package/verify_web_play_profile.py web/_dist
    @echo "deployable safe play tree: web/_dist"

# Run the native Linux game with the canonical N70 archive by default.
game jar="_originals/nokia-n70_ru.jar":
    cargo run --manifest-path Cargo.toml -p stalker-linux -- --jar {{quote(jar)}}

# Start the local encyclopedia website.
website: site-dev

# Serve existing generated data with Astro's live development server.
site-dev:
    cd web && pnpm dev
