# Repository structure

## Current checked-in layout

The root `Cargo.toml` is the only Rust workspace manifest. Existing packages are
grouped by their present role:

```text
apps/
  stalker-museum-wasm/       current WASM museum viewer
  stalker-desktop/           native inspection and game host
  stalker-play-export/       deployable browser-game content exporter
  stalker-site-export/       static catalog exporter

crates/
  stalker-audio/             shared audio policy, decoding, and synthesis
  stalker-content/           repo-owned levels, imported content, dialogue, localization
  stalker-engine/            modern game and inspection sessions
  stalker-formats/           original-resource parsers
  stalker-gpu/               shared wgpu primitives
  stalker-present/           shared chrome, camera, and render extraction
  stalker-render/            deterministic CPU reference renderer
  stalker-scene/             archival scene and level representation

transliteration/
  apps/stalker-xlat-runner/  native executable for the strict translation
  crates/                    game translation plus JVM/Java ME compatibility
  tools/stalker-ast-audit/   structural comparison executable
  audits/                    reviewed mappings and generated audit evidence

web/                         Astro encyclopedia and museum UI
java/                        buildable named N70 Java application
java/reconstruction/         reviewed mappings, variants, and policies
tools/                       active workflows grouped by subsystem
  archive/                   retired tooling; never imported
_reference/                  generated catalogs and captured evidence
_originals/                  immutable surviving distributions
```

The complete transformation and runtime ownership graph is maintained in
[`DATA_FLOW.md`](DATA_FLOW.md).

Directory names describe architectural roles; existing Cargo package names are
unchanged. This keeps audit symbols, scripts, generated WASM imports, and user
commands stable while the layout is reviewed.

## Boundary rules

- `transliteration/` is an executable behavioral specification, not the future
  production engine. Modern runtime code must not depend on it at runtime.
- Tests and comparison tools may depend on or launch the transliteration. That
  is how a new implementation can be checked against the recovered behavior.
- `crates/` contains current Rust libraries, not an assertion that all their
  APIs are final. In particular, `stalker-render` currently consumes recovered
  JSR-184 coverage semantics from `stalker-me` for its reference rasterizer.
- `apps/` contains current non-specification applications. The museum still
  reconstructs archival scenes rather than loading a complete game runtime.
- `web/` owns page composition and browser UI. Custom resource parsing,
  animation evaluation, camera math, and rendering belong in Rust.
- There is one root build cache (`target/`) and one root lockfile.
- `java/` contains one coherent application source set. Cross-build bytecode
  evidence and policies do not masquerade as linkable application modules.
- Repository-owned ignored directories begin with `_`; conventional tool
  outputs such as `target/`, `node_modules/`, and `.astro/` keep their expected
  names.
- Active tools are grouped into `corpus`, `java`, `transliteration`, and
  `rendering`. Archived tools have no active callers and never participate in
  normal test discovery.

## Resource storage contract and licensing

This repository is dedicated to the public domain under CC0 (`LICENSE`)
and is deliberately **resource-free**: it contains only recovered-by-hand
reconstruction (code, transcribed data, ledgers) and our own additions,
never literal copied binaries. Resources live in exactly three layers:

1. **Recovered and authored sources, in this repo** — the engine and site
   code, the level TOMLs, language trees, dialogue graphs, and definitions
   under `crates/stalker-content`, the named Java reconstruction, the
   transliteration, and the reconstruction ledgers.
2. **Binary resources, in the private `stalker-resources` repo** — the
   surviving distributions (`originals/`: 46 payload occurrences across 41
   jars, 5 zip wrappers, and 41 jad companions), the four shipped WAV
   assets `stalker-audio` embeds, and the recovered parser fixtures
   `stalker-formats`' corpus tests embed.
   `nix run .#fetch-resources -- <checkout-path-or-git-url>` (or the same
   value in `$STALKER_RESOURCES`) copies them from the externally named
   source into their git-ignored working locations — no resources
   location is ever baked into this repository — — `_originals/`,
   `crates/stalker-audio/assets/`,
   `crates/stalker-formats/tests/fixtures/` — and
   `tools/originals/verify.py` (also `just originals-verify`) reconciles
   every evidence payload against `builds.toml`'s sha256 table, which
   remains the provenance authority. `_originals` must be a real
   directory, never a symlink. A clone without the resources cannot build:
   the audio and fixture embeds are compile-time, and the play exporter
   reads the per-language baseline archives plus the Sony K750 archive for
   the ported character models.
3. **Derived, regenerable** — `_reference` (catalogs, the resources
   database, decompiles) and the web outputs (`web/_public`, `web/_dist`)
   are rebuilt from layers 1 and 2 through the tools and are never backed
   up or committed.

## Deliberately deferred until review

This reorganization does not create or select names for a modern game-domain
crate, engine/runtime crate, desktop application, or runtime-backed museum
application. It also does not move existing museum logic into a claimed shared
engine merely because both future frontends may need it.

Phase two should first agree on the smallest runtime API that can support:

1. the modern desktop game;
2. a WASM game runtime;
3. museum scenes backed by the same world, animation, camera, and renderer; and
4. museum-only inspection controls such as free camera and cross-map travel.

Only then should code be extracted from the current viewer or rewritten behind
those contracts.
