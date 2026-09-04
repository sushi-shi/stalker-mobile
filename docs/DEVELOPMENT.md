# Development workflows

This document is the command reference for the preservation project, strict
transliteration, native game, and museum. The public installation path is in
the root `README.md`; contributor constraints are in `AGENTS.md`.

## Environment

Enter the pinned development environment before running repository workflows:

```sh
nix develop
```

Use the Git-backed flake directly. Do not evaluate it through `path:.`, which
would include ignored build and research outputs in the Nix source.

Run `just` without arguments to list every available recipe and its current
description.

## Everyday workflows

A fresh clone must fetch resources first — the repository is resource-free:

```sh
just build       # bootstrap + native executables + Java JAR + complete website
```

Alternatively run `nix develop --command just build` directly after cloning.
For the browser game and metadata-only encyclopedia, run `just build-web`; it bootstraps
resources and dependencies. This route runs on native Windows without WSL or
Nix: install the Python, Rust/MSVC, Node, pnpm, just, wasm-pack, and FFmpeg prerequisites
listed in the root README, run `just build-web`, then `just website` and visit
`http://localhost:4321/play/`. Bootstrap uses Python directly; `nix run
.#fetch-resources` remains available as a convenience for Nix users. The full
museum (`just site-build`) additionally needs TiMidity++ and a MIDI soundbank.
`just bootstrap` only downloads/verifies resources, regenerates the catalogs,
and installs the locked web dependencies. The default source is the public,
SHA-256-pinned release; no GitHub login is required. All 97 resource files are
verified, including JAD companions, WAVs, and parser fixtures. A repeat bootstrap
works offline once the resources and package dependencies are cached. Conflicting
local resource files are preserved and reported as errors.

Use `just bootstrap ../_resources/stalker-resources` (or `$STALKER_RESOURCES`)
for a local checkout override; a git URL or downloaded release `.tar.xz` also
works. Overrides must match the checked-in inventory.

Then:

```sh
just game /path/to/nokia-n70_ru.jar
just website
just test
just modern-check
just check
```

`just game` runs the native port and reads the supplied JAR directly. `just
website` serves already-generated museum data (`just site-build` regenerates
it, and `just site-data-play` bakes only the play tree). `just test` runs the
Python, Java, and Rust test suites and `just modern-check` the modern engine
and its browser target. `just check` is the complete handoff gate, including
formatting, lints, WASM compilation, site validation, and browser tests.
`just package-web-play` and `just package-desktop` build the deployable
artifacts.

## Corpus and reconstruction

```sh
just classify
just catalog
just decompile
just java-symbols
just java-symbols-check
just java-variants
just localization
just localization-check
```

These commands classify surviving distributions, rebuild resource and bytecode
catalogs, decompile representatives, validate reviewed symbol mappings, compare
variant class trees, and reproduce localization extracts.

## Named Java

```sh
just java-typecheck
just java-build
just java-test
just java-check
```

`java-build` creates `target/java/stalker-java.jar`. It contains the reconstructed
application classes but not the declaration-only Java ME API stubs. `java-check`
validates source provenance, constants, variants, arithmetic shape, generated
state, compilation, and behavior.

## Transliteration verification

```sh
just port-state-ownership-check
just port-oracle-check
just port-call-graph-check
just port-method-audit-check
just port-reachability-check
```

These are separate claims: state agreement does not prove production wiring;
call-graph agreement does not prove field ownership; AST coverage does not prove
rendered or host behavior. The rationale and language-level rules are described
in [TRANSLITERATION.md](TRANSLITERATION.md).

## Rendering and museum

```sh
just render-snapshots-check
just site-build
just site-build-safe
just site-browser-firefox-test
just site-browser-test
```

The full site profile is for local research. The safe profile omits source blobs
and derived media. Renderer changes must follow
[RENDERING_TESTS.md](RENDERING_TESTS.md); snapshot files, WASM compilation, and
browser pixels guard different failure modes.

## Formatting and focused checks

```sh
nix fmt
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Prefer the smallest relevant focused check while developing, then run `just
check` before handoff.

## Verification model

The evidence chain has two independently reviewed relationships:

```text
original bytecode  →  recovered Java  →  strict Rust transliteration
```

Original bytecode is the authority for the Java reconstruction. The Java and
Rust trees then use manually reviewed, hash-locked semantic AST crosswalks,
alongside runtime oracles and production-path audits. Neither relationship is a
claim of literal source-tree identity. See [TRANSLITERATION.md](TRANSLITERATION.md)
and [JAVA_PRESERVATION.md](JAVA_PRESERVATION.md) for the full contracts.

## What a passing gate is worth

Four gates in this repository have been found asserting nothing, so a green run
is evidence only once the gate has been shown able to go red. Perturb the input,
watch it fail, restore, watch it pass — and put that transcript beside the
change. The ones that were caught share a shape worth recognising:

- **A comparison against a quantity the tool does not return.** `magick compare
  -metric AE` reports scientific notation, so a `parseInt` turned `3.5848e+09`
  into `3`; underneath that, `AE` is not a pixel count at all, so a budget
  expressed in pixels could never have meant anything.
- **A subject that can vanish while the assertion still holds.** A native test
  claimed whole-level scope draws the neighbouring sections a section frame
  culls; with the sky hidden in both scopes the two captures differed by 0 of
  585,728 bytes. A browser test counts alpha rather than ink, and the recovered
  chrome fills the frame, so its threshold is a constant.
- **A skip that reads as a pass.** `compare_parse_oracle.py --lineages`
  announced that every lineage representative agreed after comparing none of
  them, because the archives live in Git-ignored `_originals`. Absence must be
  a failure or an explicit, printed opt-out; never silence.
- **A ratio of a set against itself.** A coverage summary divided a collection
  by its own length, printed 100%, and returned zero with 40 reviewed names
  deleted.

Three practical rules fell out of the same sweep:

- `sha256sum -c` needs `--strict` **and** a count of well-formed rows.
  Commenting a line, mangling it, or deleting it all pass otherwise, because
  coreutils treats a leading `#` as a comment rather than as damage.
- Parses of external tool output need a stated floor. A `readelf` table that
  stops parsing yields a thinner call graph, and the documented repair for the
  lowered numbers is to record them — which launders the breakage into a
  permanently weaker gate.
- Provenance files must be read by something. The Java ME frame-capture
  manifests were written and never checked; wiring them in immediately showed
  every route's hash had drifted and one route had never been captured, so
  **those captures need regenerating with `just java-me-frames`.**

## Resource releases

The binary distribution is the `resources-v1` release asset
`stalker-mobile-resources.tar.xz` on `sushi-shi/stalker-mobile`. The separate
resources GitHub repository has been retired. The download URL, bundle hash,
and all file hashes live in `tools/originals/resources.json`.

`just resources-package <resource-checkout>` reproduces the pinned tarball and
its `.sha256` sidecar under `target/resources/`; it verifies all inputs and the
resulting bundle digest. Only the `originals/`, `audio/`, and `fixtures/` files
listed in the manifest are bundled. Original JAR/ZIP bytes are never rewritten.
The archive metadata is normalized, so packaging the same bytes reproduces the
release. Uploads are separate from this local packaging command. Publish future
resource changes under a new tag and update the manifest; do not replace an
existing pinned release asset.
