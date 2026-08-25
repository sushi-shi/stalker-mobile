# Goals and working rules

> **Historical charter (2026-06, retained as record).** The goals below are
> largely delivered: the Rust engine, the native and browser game, and the
> museum migration exist. Current status lives in `STATUS.md`; the shipping
> architecture in `MODERN_ENGINE_PLAN.md`.

## Goal

Recover the Java codebase of Qplaze's 2007 `Stalker` 1.1.0 and produce a
maintainable native Linux version plus a browser resource encyclopedia, with
behavior and content matching the best available Java ME builds.

## Definition of done

- Every downloaded build is classified by language, device, screen geometry,
  implementation lineage, and content differences.
- Representative bytecode is decompiled reproducibly and checked against the
  original class files when decompiler output is suspicious.
- Obfuscated classes, fields, and methods receive stable semantic names.
- A separate named reconstruction preserves the common Java program plus
  documented device/engine variations. Every reconstructed symbol and behavior
  remains traceable to original class files and build hashes.
- Proprietary resources (`d`, `g2d`, `l0`-`l16`, `objects`, `*.z1`, `*.mbac`,
  and `*.mtra`) have documented parsers or converters implemented in Rust.
- Every non-class resource from every surviving build is represented in a
  deduplicated catalog with its raw bytes and provenance.
- A Linux executable can load the original assets, render gameplay, accept
  keyboard/gamepad input, play audio, and persist saves.
- A generated website provides a searchable, provenance-aware encyclopedia of
  every cataloged build and resource, with rendered maps and resource previews.
- Rust parsers and renderers compile to WebAssembly so supported 3D scenes can
  be inspected interactively in the browser without server-side execution.
- The finished Linux game and browser museum consume one shared Rust engine
  core for asset loading, scene construction, animation, and GPU rendering;
  WASM is a platform frontend, not a separate renderer implementation.
- Differences between the English, Russian, Czech, portrait, landscape, and
  low-end builds are either supported or explicitly documented.

## Chosen strategy

Use the decompiled Java as a behavioral specification, not as trusted source.
The Rust reimplementation started once the formats and game-state model were
understood and is now the shipped runtime. Java-native compilation stayed a
fallback experiment, not the main architecture.

Reasons:

- The bytecode itself is ordinary CLDC-era Java and decompiles well.
- The hard dependency is the missing device runtime, especially JSR-184/M3G;
  ahead-of-time compilation does not replace that runtime.
- A Rust port can model the compact game data directly and use maintained Linux
  graphics, audio, input, and persistence libraries.
- Multiple vendor builds give us differential evidence for reconstructing
  intent without preserving vendor-specific branches forever.

## Java preservation workflow

Generated decompiler trees are evidence and remain unedited. Preservation does
not mean concatenating CFR output or choosing one device build as the complete
source: variants contain equivalent obfuscated logic as well as real renderer,
resolution, input, and localization forks.

The reconstruction proceeds in four layers:

1. fingerprint classes and methods by bytecode shape, constants, call graph,
   interfaces, and resource references across every representative build;
2. assign stable semantic identifiers with evidence and confidence in a
   cross-version symbol map;
3. classify implementations as common behavior, engine adapters, device policy,
   or language/content variations;
4. write a clean named reconstruction outside `_reference/decompiled/`, retaining
   source-build/method provenance and bytecode checks for disputed behavior.

That named model is the specification for the Rust port. A compilable cleaned
Java edition may also be produced as a preservation artifact, but it must not
erase variant behavior or imply that recovered names are original names.

The complete runtime replacement and its browser reuse were staged in
`RUST_PORT.md` and are delivered: native Linux and the browser play page are
co-equal ship targets, and the museum runs on the same Rust engine crates as
the game.

## Workspace rules

- Do not modify the surviving original archives.
- Delete only cryptographically proven accidental duplicates; retain meaningful
  device aliases and document them.
- Generated output is disposable and must be reproducible by scripts.
- Record important discoveries in `docs/STATUS.md` or a focused format document.
- Keep the native tools and browser viewer on the same Rust parsing model; do
  not maintain a second JavaScript implementation of custom binary formats.
