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
