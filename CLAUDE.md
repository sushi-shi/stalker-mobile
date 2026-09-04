# Project handoff

## Mission

Recover Qplaze's 2007 Java ME game `Stalker` 1.1.0 from its surviving builds,
document its behavior and formats, and produce:

1. a maintainable native Rust game for Linux and WASM; and
2. a searchable resource encyclopedia whose museum uses the shared Rust scene
   and rendering code.

Treat original bytecode as the authority, named Java as the reviewed behavioral
specification, and the strict Rust transliteration as an executable spec—not as
the architecture of the future game.

## Environment and gates

Enter the complete environment with `nix develop`. Do not use `path:.` with
Nix; ignored research/build data is intentionally excluded by Git filtering.

A fresh clone has no binary resources: run
`just bootstrap` (download the pinned public release, verify, classify, catalog,
install web dependencies) before anything that builds or bakes. `just build`
runs bootstrap and builds native, Java, and web outputs. Local resource
checkouts or git URLs remain optional overrides.

```sh
just java-check
just port-oracle-check
just port-call-graph-check
just port-method-audit-check
just port-reachability-check
just render-snapshots-check
just test
just site-build
just check
```

Before handing off Rust edits, run `cargo fmt --all`,
`cargo clippy --workspace --all-targets`, and the relevant tests. Follow
`docs/RENDERING_TESTS.md` for any renderer, camera, texture, depth, culling,
blend, animation, or canvas change; native snapshots and WASM compilation alone
do not prove browser pixels.

## Repository boundaries

```text
java/                  buildable named N70 Java application and tests
java/reconstruction/   reviewed mappings, variants, and policies
transliteration/       strict Rust behavioral translation and audit ledgers
crates/                reusable Rust parsers, scenes, GPU, and CPU renderer
apps/                  museum WASM viewer, desktop host, and exporters
web/                   Astro encyclopedia and museum UI
tools/                 active workflows plus tools/archive/ history
_originals/            surviving distributions, materialized by fetch-resources
_reference/            generated catalogs and captured evidence; ignored
target/                shared build output
```

This repository is CC0 and resource-free: literal copied binaries (the
surviving archives, the shipped WAVs, the recovered parser fixtures) live in
the public `resources-v1` GitHub release on `sushi-shi/stalker-mobile` and are
materialized into git-ignored paths by `nix run .#fetch-resources`. The URL,
bundle SHA-256, and per-file hashes are pinned in `tools/originals/resources.json`.
See `docs/REPOSITORY_STRUCTURE.md` for the storage contract and architectural
intent. Repository-owned ignored directories begin with `_`.

The Java command surface is `just java-typecheck`, `just java-build` (target/
java/stalker-java.jar; API stubs excluded), `just java-test`, `just
java-check`. `java/api-stubs/` contains compile-time Java ME declarations
only; a phone or emulator must supply MIDP/LCDUI/RMS/MMAPI/JSR-184 behavior
at runtime.

## Evidence model

- Russian Nokia N70 is the quality-based code/content baseline used by the
  named Java source and strict Rust transliteration.
- English Nokia 6630 is the semantic naming reference. No trustworthy build
  chronology survives.
- `java/reconstruction/builds.toml` accounts for every payload occurrence and
  is the provenance authority (`just originals-verify` reconciles the
  materialized archives against it).
- `java/reconstruction/symbols.toml` contains accepted cross-build identities;
  `mappings/m3g-n70/` binds the named Java source to N70 bytecode;
  `variants/` and `content/` record reviewed behavioral policies.
- Generated CFR snapshots and catalogs live under ignored `_reference/`;
  regenerate them through tools and never hand-edit them. Human-reviewed
  source belongs in `java/`, never in decompiler output.
- `docs/BEHAVIORAL_DIFFERENCES.md` defines verified differences from N70 and
  states the remaining coverage limits. Do not claim all variants are closed
  while those limits remain.

## Non-negotiable rules

- Never modify the *contents* of the surviving archives: no repackaging,
  recompressing, or editing, and no deletions except a cryptographically
  proven accidental duplicate. Preserve meaningful aliases even when payload
  bytes match. Filenames are curatorial (`<device>_<language>`); each build's
  previous name and payload `sha256` live in `builds.toml`.
- Preserve provenance and unknown fields. Assign semantics only when bytecode,
  consumers, or cross-build evidence supports them.
- Parsers must reject malformed/truncated input without panicking and be tested
  against every applicable unique corpus blob.
- Keep custom format, scene, animation, and rendering logic in Rust and
  reusable by native and WASM clients. No parallel JavaScript game engine.
- Do not split one original static/global into unsynchronized local mirrors.
  Derive secondary views from one owner and keep the ownership audit green.
- Oracle tests must exercise the live production path. Seed nondeterminism; do
  not disable the code under test or adapt the reference to candidate gaps.
- Every translated production function needs a reachable caller or an explicit
  reviewed classification. A correct orphan is still a defect.
- Preserve distinct M3G, Mascot, custom-general, and custom-low behavior unless
  evidence proves a shared abstraction.
- Keep local research assets out of deployable site profiles. The safe profile
  must not expose source blobs, coordinates, models, textures, or placement
  manifests.

## Focused documents

Recovered rendering contracts every renderer change must honor:
`docs/RENDERING_CONTRACTS.md`. Current status and detailed discoveries:
`docs/STATUS.md`. Format and architecture contracts: the focused documents
under `docs/`, not this handoff file.
