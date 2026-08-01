set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

# Show the available project workflows.
default:
    @just --list

# Rebuild build fingerprints and lineage classifications.
classify:
    python3 tools/classify.py > reference/builds.tsv

# Rebuild the deduplicated resource database and flat index.
catalog:
    python3 tools/catalog_resources.py

# Decompile the representative Java ME variants.
decompile:
    tools/decompile.sh

# Run all native parser and scene tests.
test:
    python3 -m unittest discover -s tools/tests
    just java-preservation-check
    cd port && cargo test --workspace

# Rebuild bytecode-level Java symbol fingerprints and match candidates.
java-symbols:
    python3 tools/catalog_java_symbols.py

# Verify every reviewed semantic name against archive/class hashes.
java-symbols-check:
    python3 tools/validate_symbol_map.py

# Compare every class tree with its declared lineage representative.
java-variants:
    python3 tools/analyze_java_variants.py

# Verify complete multi-build provenance and source-layer composition.
java-builds-check:
    python3 tools/validate_java_builds.py

# Compile and execute dependency-free units from the named Java reconstruction.
java-preservation-check:
    bash preservation/java/shared/m3g-mascot/test/run-corpus.sh

# Regenerate and verify deterministic textured scene reference snapshots.
render-snapshots:
    tools/render_snapshots.sh

# Verify the checked native snapshot artifacts without regenerating them.
render-snapshots-check:
    cd reference/render-snapshots && sha256sum -c checksums.sha256

# Check Rust formatting, lints, the WASM target, and the Astro application.
check:
    python3 -m unittest discover -s tools/tests
    python3 tools/validate_symbol_map.py
    python3 tools/validate_java_builds.py
    just java-preservation-check
    just render-snapshots-check
    cd port && cargo fmt --all --check
    cd port && cargo clippy --workspace --all-targets -- -D warnings
    cd port && cargo check -p stalker-web --target wasm32-unknown-unknown
    cd web && pnpm check
    nix flake check path:. --no-build --all-systems

# Compile the shared Rust scene viewer to browser WebAssembly.
site-wasm:
    cd web && pnpm wasm

# Export a local research dataset including source blobs and derived media.
site-data-full:
    cd web && pnpm data:full

# Export metadata-only deployable data; no source blobs or derived game media.
site-data-safe:
    cd web && pnpm data:safe

# Build the complete local research museum.
site-build:
    cd web && pnpm build:full

# Build the metadata-only publication profile.
site-build-safe:
    cd web && pnpm build:safe

# Serve existing generated data with Astro's live development server.
site-dev:
    cd web && pnpm dev
