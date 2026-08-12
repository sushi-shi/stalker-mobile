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

```sh
just game /path/to/Stalker_ru_nokn70.jar
just website
just test
just check
```

`just game` runs the native port and reads the supplied JAR directly. `just
website` serves already-generated museum data. `just test` runs the Python,
Java, and Rust test suites. `just check` is the complete handoff gate, including
formatting, lints, WASM compilation, site validation, and browser tests.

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
