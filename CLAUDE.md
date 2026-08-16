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
apps/                  museum WASM viewer and site exporter
web/                   Astro encyclopedia and museum UI
tools/                 active workflows plus tools/archive/ history
_originals/            immutable surviving distributions; ignored
_reference/            generated catalogs and captured evidence; ignored
target/                 shared build output
```

Repository-owned ignored directories begin with `_`; conventional tool outputs
such as `target/`, `node_modules/`, and `.astro/` keep their standard names.
See `docs/REPOSITORY_STRUCTURE.md` for architectural intent.

The Java command surface is:

```sh
just java-typecheck
just java-build       # target/java/stalker-java.jar; API stubs excluded
just java-test
just java-check
```

`java/api-stubs/` contains compile-time Java ME declarations only. A phone or
emulator must supply MIDP/LCDUI/RMS/MMAPI/JSR-184 behavior at runtime.

## Evidence model

- Russian Nokia N70 is the quality-based code/content baseline used by the
  named Java source and strict Rust transliteration.
- English Nokia 6630 is the semantic naming reference. No trustworthy build
  chronology survives.
- `java/reconstruction/builds.toml` accounts for every payload occurrence.
- `java/reconstruction/symbols.toml` contains accepted cross-build identities.
- `java/reconstruction/mappings/m3g-n70/` binds the named Java source to N70 bytecode.
- Generated CFR snapshots and focused deltas live under ignored
  `_reference/java-reconstruction/`; they are reproducible intermediates, never
  clean source.
- `java/reconstruction/variants/` and `content/` record reviewed behavioral policies.
- `docs/BEHAVIORAL_DIFFERENCES.md` defines verified differences from N70 and
  states the remaining coverage limits. Do not claim all variants are closed
  while those limits remain.

Generated catalogs live under `_reference/`; regenerate them through tools and
never hand-edit them. Human-reviewed source belongs in `java/`, not in generated
decompiler output.

## Non-negotiable rules

- Never modify the *contents* of `_originals/`: no repackaging, recompressing,
  or editing archives, and no deletions except a cryptographically proven
  accidental duplicate. Preserve meaningful aliases even when payload bytes
  match. Filenames there are curatorial rather than as-distributed, and are
  normalized to `<device>_<language>`; every build's previous name and its
  payload `sha256` are recorded in `java/reconstruction/builds.toml`, which
  remains the provenance authority since `_originals/` is Git-ignored.
- Preserve provenance and unknown fields. Assign semantics only when bytecode,
  consumers, or cross-build evidence supports them.
- Parsers must reject malformed/truncated input without panicking and be tested
  against every applicable unique corpus blob.
- Keep custom format, scene, animation, and rendering logic in Rust and reusable
  by native and WASM clients. Do not create a parallel JavaScript game engine.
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

## Important rendering facts

- SceneV1 explicitly declares its up axis; never infer it from filenames.
- Z1 flag `1` means `CULL_NONE` plus two-sided lighting, filtering is nearest,
  and threshold-zero sky meshes are white-emissive.
- Mascot fixed-point vertices and translations share a 4096 scale; conversion
  reverses winding and applies the recovered presentation rotation.
- The museum inspection pipeline is single-pass, two-sided `Depth32Float`.
- JSR-184 fixed-function lighting clamps to [0,1] before texture modulation
  (matching the transliteration's `pack_argb`); native surfaces and headless
  targets are explicitly non-sRGB because the shader outputs display-encoded
  values.
- Alpha-blended geometry must never write depth: a transparent texel would
  stamp depth and erase whatever is drawn behind it, view-dependently. Draw
  opaque geometry first in recovered order, then blended geometry sorted
  back-to-front, with depth testing still enabled. `render_flag` is not a
  depth bit in any format — it is M3G polygon culling, the Z1 material flag
  byte, and the Mascot material word. The JSR-184 control is
  `CompositingMode.depth_write_enabled`; every corpus value is `true`, the
  game never calls `setDepthWriteEnable`, and every shipped
  `Appearance.layer` is `0`, so no recovered depth or ordering policy exists
  to honor. Corpus tests pin both facts.
- Mascot has no reference implementation anywhere in the project, so its
  raster rules are inference, not oracle-backed: additive modes are treated
  as non-occluders because `dst + src` is order-independent, while
  alpha-tested cutouts keep their depth write because the shader discards
  them. Label such rules as inferred.
- Level museum scenes are archival reconstruction, not complete game emulation;
  collision and combat visibility remain pending. The museum's free camera
  reaches viewpoints the game's fixed cameras never had, so `CULL_BACK`
  geometry can appear to intrude; confirm against the recovered content
  before treating it as a rendering defect.

Current status and detailed discoveries belong in `docs/STATUS.md`; format and
architecture contracts belong in the focused documents under `docs/`, not in
this handoff file.
