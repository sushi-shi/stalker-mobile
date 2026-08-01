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

## Useful commands

```sh
nix develop path:.
just classify
just catalog
just decompile
just java-symbols
just java-symbols-check
just java-preservation-check
just render-snapshots
just test
just check
just site-build
```

`just site-build` compiles the shared Rust Z1/M3G renderer to WebAssembly, exports
the full local research catalog, and builds the static Astro museum in
`web/dist/`. Use `just site-build-safe` for a metadata-only publication build
that omits source blobs and derived game media. After generating either profile,
`just site-dev` starts the development server.

`just java-symbols` rebuilds the bytecode-level class, field, and method catalog
plus conservative cross-version match candidates. Human-reviewed semantic names
live separately under `preservation/` and are checked against exact class hashes
with `just java-symbols-check`. `just java-preservation-check` compiles recovered
dependency-free Java units and compares their behavior directly with original
class files from representative JARs.

`just render-snapshots` regenerates provenance-locked native Z1 baselines for
the standard, Nokia 6230i, and N70 texture sets plus additive-alpha and culling
cases. These are deterministic implementation references; Java ME captures
remain a separate fidelity milestone.

The Rust format crate validates every M3G, Mascot MBAC, and Mascot MTRA blob in
the catalog. Its CLI can inspect M3G containers/object graphs and the recovered
Mascot model/action layouts. `ForestDecors.m3g`, animated `pers.m3g`, and all
164 unique MBAC models convert to SceneV1 and render natively or in WASM.
Mascot character, weapon, and flash actions play with bone deformation,
visibility patterns, and their same-build indexed BMP atlas; the museum offers
play/pause and timeline scrubbing for both animation systems.

Original JAR/JAD/ZIP distributions belong under `originals/`, generated
decompiler output under `reference/decompiled/`, and new native code under
`port/`. The static museum frontend lives under `web/`; its generated data,
WASM package, and production output are disposable and ignored.

## Legal note

This workspace contains third-party game binaries and extracted material. Keep
redistribution and publication separate from the technical work unless the
necessary rights are confirmed.
