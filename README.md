# S.T.A.L.K.E.R. Mobile decompilation and Linux port

Scratch workspace for classifying the surviving Java ME builds of Qplaze's
`Stalker` 1.1.0, recovering readable source, documenting the game formats, and
building a native Linux port and browser-based resource encyclopedia.

The downloads are not separate games. They are device, resolution, language,
and engine variants of the same game. See [docs/VARIANTS.md](docs/VARIANTS.md)
for the current classification and [docs/STATUS.md](docs/STATUS.md) for the
working log. New contributors and agents should start with
[AGENTS.md](AGENTS.md); the browser viewer plan is in
[docs/WEBSITE.md](docs/WEBSITE.md).

## Direction

1. Preserve and fingerprint the original distributions.
2. Decompile representative builds from every engine lineage.
3. Rename and document the obfuscated classes by behavior.
4. Decode the map, object, sprite, save, audio, and M3G asset formats.
5. Reimplement the game in Rust for Linux, using the Java decompilation as the
   behavioral specification.

The original Java ME/M3G version remains useful as a reference oracle. A direct
Java-to-native compilation is not currently the primary route because it would
still require replacements for MIDP, LCDUI, RMS, MMAPI, and JSR-184.

## The Rust workspace

The root `Cargo.toml` owns one workspace. The existing code is grouped by role:

```text
transliteration/
  crates/          strict game translation and Java/Java ME compatibility
  apps/            native executable for the translated game
  tools/           Java/Rust AST comparison
  audits/          reviewed mappings, call graphs, and ownership evidence

crates/
  stalker-formats  bounded original-resource parsers
  stalker-scene    renderer-neutral archival scene and level model
  stalker-gpu      shared wgpu rendering primitives
  stalker-render   deterministic CPU reference renderer

apps/
  stalker-museum-wasm  current Rust/WASM museum viewer
  stalker-site-export  SQLite-to-static-site data exporter

web/               Astro encyclopedia and museum UI

java/              buildable named N70 Java application and tests
java/reconstruction/  reviewed mappings and variant policies

tools/
  corpus/          archive catalogs, decompilation, and build variation
  java/            named Java build and validation
  transliteration/ Java↔Rust and Java ME runtime comparisons
  rendering/       renderer snapshot workflows
  archive/         retired tooling; never imported by active workflows
```

This split records what exists today; it does not pretend that the planned
modern game runtime already exists. `transliteration/` is an executable
behavioral specification and regression oracle. The current `crates/` and
`apps/` code remains the resource-analysis and museum implementation from which
reusable pieces can later be extracted. The modern Rust game, desktop host, and
runtime-backed museum will be designed only after this structure is reviewed.
The exact boundary rules and deliberately deferred decisions are recorded in
[docs/REPOSITORY_STRUCTURE.md](docs/REPOSITORY_STRUCTURE.md).

Cargo package names have deliberately not changed during the move. For example,
the native executable directory is `transliteration/apps/stalker-xlat-runner/`
while its existing package remains `stalker-linux`. This keeps the
reorganization behavior-neutral and avoids invalidating audit symbols and
generated WASM names.

### The verification flow

```
  original bytecode                  recovered Java                 Rust port
  (_originals/*.jar)             (java/reconstruction + java/)       (transliteration/)
        |                                  |                            |
        |   java-numeric-shape-check       |    tools/compare_          |
        |   variants ledgers               |    parse_oracle.py         |
        +--------------------------------->+--------------------------->+
             verified reconstruction          reviewed semantic crosswalk

        Two separate claims. Neither implies the other.
```

`just port-oracle-check` runs every scenario the retail oracle declares: both
sides execute the same operation over the same original bytes and dump their
state in one deterministic format, compared key by key. A key only the retail
side emits is *unmodelled* and counted against a one-way ratchet in
`_reference/parse-oracle/coverage.toml`, so "compared 0 fields, 0 differences"
cannot look like success.

## Useful commands

```sh
nix develop
just game
just website
just classify
just catalog
just decompile
just java-symbols
just java-symbols-check
just java-build
just java-test
just java-check
just render-snapshots
just site-browser-firefox-test
just test
just check
just site-build
```

`just game` runs the native Linux port with the canonical N70 archive; pass a
different JAR path as its optional argument when needed. `just website` starts
the Astro development server over the existing generated site data. They are
independent commands and can be run in separate terminals.

The native game is also a standalone flake package. It deliberately contains
no original Qplaze assets: supply your own Russian Nokia N70 JAR when running
it. No extraction or conversion step is required.

```sh
nix build .#stalker-linux
./result/bin/stalker-linux --jar /path/to/Stalker_ru_nokn70.jar

# Or build and run in one command:
nix run .#stalker-linux -- --jar /path/to/Stalker_ru_nokn70.jar
```

The N70 JAR is the supported fidelity baseline. Other surviving M3G archives
can be useful research inputs, but their device and content policies are not
silently treated as equivalent to N70.

The Qplaze startup splash advances automatically just after three seconds; it
has no skip key. Afterwards, Q/Backspace and E/Escape are the phone's left and
right soft keys, Enter/Space is the centre key, and arrows or WASD navigate.

`just site-build` compiles the shared Rust Z1/M3G renderer to WebAssembly, exports
the full local research catalog, and builds the static Astro museum in
`web/_dist/`. Use `just site-build-safe` for a metadata-only publication build
that omits source blobs and derived game media. After generating either profile,
`just website` (or the lower-level `just site-dev`) starts the development server.

`just java-symbols` rebuilds the bytecode-level class, field, and method catalog
plus conservative cross-version match candidates. Human-reviewed mappings live
under `java/reconstruction/`; the buildable named N70 source lives under `java/`.
`just java-build` writes a stub-free application JAR to
`target/java/stalker-java.jar`, `just java-test` executes behavior and
cross-build conformance tests, and `just java-check` validates both source and
evidence. See [the Java README](java/README.md) and the
[behavioral-differences ledger](docs/BEHAVIORAL_DIFFERENCES.md).

`just render-snapshots` regenerates provenance-locked native Z1 baselines for
the standard, Nokia 6230i, and N70 texture sets plus additive-alpha and culling
cases. These are deterministic implementation references; Java ME captures
remain a separate fidelity milestone.

`just site-browser-firefox-test` compares four fixed `Room1_00.z1` camera
angles against checked Firefox/WebGL2 canvas goldens and exercises same-name
model/build selection. Use the corresponding `-update` target only after
visually reviewing intentional renderer changes.

The Rust format crate validates every M3G, Mascot MBAC, and Mascot MTRA blob in
the catalog. Its CLI can inspect M3G containers/object graphs and the recovered
Mascot model/action layouts. `ForestDecors.m3g`, animated `pers.m3g`, and all
164 unique MBAC models convert to SceneV1 and render natively or in WASM.
Mascot character, weapon, and flash actions play with bone deformation,
visibility patterns, and their same-build indexed BMP atlas; the museum offers
play/pause and timeline scrubbing for both animation systems.

Original JAR/JAD/ZIP distributions belong under `_originals/`, generated
decompiler output under `_reference/decompiled/`, and the strict Rust translation
under `transliteration/`. Reusable Rust libraries live under `crates/`; runnable
research and museum applications live under `apps/`. The static museum frontend
lives under `web/`; its generated data, WASM package, and production output are
disposable and ignored.

## Legal note

This workspace contains third-party game binaries and extracted material. Keep
redistribution and publication separate from the technical work unless the
necessary rights are confirmed.
