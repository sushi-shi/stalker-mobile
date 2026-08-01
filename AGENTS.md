# Project handoff

## Mission

Recover Qplaze's 2007 Java ME game `Stalker` 1.1.0 from its surviving
device/language distributions, document its behavior and formats, and build:

1. a maintainable native Rust port for Linux; and
2. a searchable resource encyclopedia with Rust/WASM map and 3D viewers.

Treat decompiled Java as a behavioral specification. The preferred end state is
a Rust reimplementation; ahead-of-time Java is only a fallback experiment
because MIDP, LCDUI, RMS, MMAPI, and JSR-184 still need replacement runtimes.

## Start here

Enter the complete development environment with `nix develop path:.`. The
explicit path form also works before this scratch workspace becomes a Git
repository. Then run:

```sh
just classify
just catalog
just java-symbols
just java-symbols-check
just java-builds-check
just java-preservation-check
just render-snapshots
just test
just site-build
just check
```

Use `nix fmt` for `flake.nix`, `cargo fmt --all` for Rust, and
`cargo clippy --workspace --all-targets` before handing off Rust changes.

## Verified state (2026-08-01)

- `originals/` holds 41 JARs, 41 JADs, and five ZIPs. They are variants of one
  game, not separate games.
- The corpus contains 46 payload occurrences and 45 unique JAR byte streams in
  four implementation lineages: M3G, custom-general, custom-SE/Mascot, and
  custom-low. See `docs/VARIANTS.md`.
- The accidental exact duplicate `Stalker_ru_nokn70(1).jar` was removed after
  hash verification. The identical `Stalker_ru_mote1000.jar` and
  `Stalker_ru_motrazrv3x.jar` are intentional aliases and must remain.
- Eight representative builds are decompiled under `reference/decompiled/`.
  English Nokia 6630 is the main semantic M3G reference; Russian N70 has the
  richest M3G assets; Russian E61 covers landscape behavior.
- `reference/resources.sqlite3` catalogs 46 builds, 41 JADs, 4,303 resource
  occurrences, and 616 unique blobs. `reference/resources.tsv` is its flat
  occurrence index.
- `stalker-formats` has structural parsers for `d`, `g2d`, `objects`,
  `l0`-`l16`, `*.z1`, M3G containers/objects, and Mascot `*.mbac`/`*.mtra`
  models/actions plus indexed BMP atlases and SMAF/MMF. Corpus tests cover 63
  Z1 meshes, two object tables, 34 levels, 10 G2D packs, 37 data packs, all
  three unique M3G files, all 164 unique MBAC models, all three unique MTRA
  tables, all six unique Mascot atlases, and all three unique MMFs (920 events/
  465 notes across six Handy Phone score tracks).
- The three M3G blobs are shared across all 20 M3G builds. Their validated
  graphs contain 24 (`Lights`), 60 (`ForestDecors`), and 200 (`pers`) objects.
  `ForestDecors` has 7 static meshes and `pers` has 20; both convert to SceneV1
  and render. `pers` has 33 tracks: 16 mesh translation tracks, 16 mesh
  orientation tracks, and one light track. Sixteen meshes animate over a
  2,800 ms loop. No corpus file contains `SkinnedMesh`, so this model does not
  require skeletal skinning. Meshless `Lights` converts to a ten-light SceneV1;
  its nine omni/one spot definitions use user IDs 1-10 and four decoded
  orientation/color/intensity tracks. Two additional model-local Light objects
  are corpus-guarded too.
- G2D reconstruction and data-pack PNG/font/text extraction work. English text
  has 395 decoded entries; localized glyph mapping remains incomplete.
- `stalker-scene` converts all 63 Z1 meshes, both geometry-bearing M3G files,
  and all 164 MBAC models to a renderer-neutral `SceneV1` model. The M3G path
  resolves object references, transforms, animation controllers/tracks/keyframes,
  typed lights, vertex arrays, strips, appearances, and external textures.
  Native and WASM renderers evaluate the observed linear-translation,
  general-path SLERP, light color, and light intensity channels. The
  Mascot path preserves bones, bind transforms, action keyframes, visibility
  patterns, per-polygon render flags, pixel-space atlas UVs, and
  palette-index-zero transparency.
- `stalker-render` is a deterministic native CPU reference rasterizer for the
  same scene semantics. Corpus tests load every Z1 and Mascot model with its
  same-build texture; five checked 320×240 baselines cover three device texture
  sets, additive alpha, and back-face
  culling/`CULL_NONE` selection under `reference/render-snapshots/`.
- `stalker-site-export` exports full local-research or safe metadata-only site
  profiles from SQLite. The full profile includes reconstructed images/fonts,
  normalized Z1/M3G/Mascot scenes, 297 native texture-set fallback snapshots,
  34 normalized LevelMapV1 maps with SVG previews, 136 build-aware level object
  relationship sets, and Ogg/MP3 audio previews. MMF exports add a
  deterministic, explicitly approximate MIDI transcription; Yamaha MA
  synthesis is not claimed.
- `stalker-web` is a Rust/WASM wgpu viewer for textured Z1, animated M3G, and
  static/skeletal Mascot geometry with WebGPU/WebGL2, orbit/pan/zoom,
  pointer-lock fly controls, and
  animation play/pause/scrubbing. All 63 Z1 models resolve their same-build
  material textures into 127 device-specific texture sets; all 164 Mascot
  models resolve to 164 build-aware sets, and both geometry M3Gs add three sets
  each. Surface dimensions are
  aspect-preservingly clamped to the adapter's maximum 2D texture extent, which
  prevents high-DPI canvases from exceeding the common 2048 WebGL limit. The
  Firefox/WebGL fallback has been exercised in a production build.
- Z1 render constants have a corpus-wide semantic guard: flags are only `0/1`,
  blend is only default or `ALPHA_ADD`, thresholds are `0/50/100`, and strips
  are length 3. Flag `1` is Java/JSR-184 `CULL_NONE` plus two-sided lighting;
  Z1 filtering is nearest. Do not reinterpret these raw values by intuition.
- SceneV1 preserves diffuse/emissive/unlit and conditional vertex-color state.
  Z1 materials use JSR-184's default `0.8` diffuse color; the three threshold-zero
  sky meshes are white-emissive exactly as the Java loader constructs them. M3G
  geometry uses decoded white/gray diffuse colors, with vertex defaults ignored
  because every appearance has a material and color tracking is disabled.
- Exact M3G corpus guards lock back culling, smooth/CCW polygons, depth test/write,
  RGB-only writes, zero thresholds/offsets, replace/alpha blending, modulate/repeat/
  base-level-nearest textures, and disabled vertex-color tracking. Ambient and
  diffuse runtime light evaluation is active in assembled WASM rooms; specular
  material response and reference-runtime image matching remain fidelity gaps.
- Exact animation guards lock the corpus to 37 controllers, tracks, and
  keyframe sequences: 33 tracks in `pers`, four light-property tracks in
  `Lights`, and no tracks in `ForestDecors`. Checked native poses at 0 and
  700 ms prevent transform evaluation from silently regressing.
- Mascot corpus guards lock all 164 MBAC and three MTRA layouts. The 164 models
  contain 9,990 vertices and 8,820 textured polygons, use one or 12 bones and
  one or six visibility patterns, and resolve to their exact `t1`/`t2`/`t3`
  atlas from the same build. The three one-action MTRA tables use 140/280-frame
  type-6 translation/direction/roll tracks; native frame-0/frame-90 digests
  prove that skeletal evaluation changes the rendered pose.
- All 34 level blobs convert to the shared LevelMapV1 representation. Their
  recovered record groups total 182 sections, 338 viewpoints, 186 transition
  paths, 1,428 scenery instances, 310 lights, 1,034 oriented props, 128
  interactives, and 432 enemies. Same-build resolution attaches the 99-entry
  M3G or 89-entry Mascot `objects` registry; every placed index is in range.
- The Astro site builds 1,268 pages for 46 builds and 616 resources, including
  archive search, provenance, image controls, playable AMR/MIDI/MMF conversions,
  build/resource pages, static map articles, interactive top-down map exhibits,
  and 3D museum exhibits.
- The default website is a restrained light encyclopedia with static article
  media; only `/museum/` uses the dark interactive presentation. Museum motion
  must remain artifact-driven (camera, animation, texture inspection, or audio),
  not decorative. Resource data and every listing are ordered by media type,
  then canonical filename, with exact name and SHA-256 tie-breakers.
- The museum's free-camera viewer uses a stencil-backed back-face gap fill by
  default because many game assets are open shells and disappear from camera
  positions unavailable in gameplay. Recovered front-facing geometry is drawn
  first; back faces can only fill untouched silhouette pixels, so interiors do
  not contaminate correctly rendered IndustryBuild/Stone surfaces. Its `back
  faces` control disables the fill and restores strict game culling. Never bake
  this inspection override into SceneV1 or deterministic reference snapshots.
- `reference/java-symbols.sqlite3` catalogs all 1,578 class occurrences, 24,700
  fields, and 18,198 methods directly from original bytecode. Normalized class
  matching yields 1,429 same-lineage and 341 cross-lineage candidates; these are
  evidence for review, never automatic semantic decisions.
- `preservation/symbols.toml` contains 9 reviewed semantic classes/27 class
  occurrences, 24 reviewed fields/75 field occurrences, and 32 reviewed
  methods/105 method occurrences.
- `preservation/builds.toml` accounts for all 46 payload occurrences, selecting
  Russian Nokia N70 as the quality-based code/content baseline and English
  Nokia 6630 as the semantic reference. It composes universal, M3G/Mascot,
  four-lineage, device, and content layers. Corpus validation finds 44 exact
  and 44 normalized class trees, so non-alias builds remain explicit variants.
- `preservation/java/common/src/Screen.java` preserves the identical screen
  contract from all four lineages. The M3G/Mascot shared `ItemType`/`GameState`
  reconstruction names 23 item IDs, preserves three unresolved blank-text IDs,
  and replaces six raw armor arrays with typed defense/price records. It is
  regression-tested against N70, English 6630, and K300 original bytecode with
  `just java-preservation-check`.
- `LevelMap::placement_graph` is the reviewed bridge to assembled 3D rooms. It
  resolves same-build object definitions and preserves the distinct M3G X/Z/Y
  and Mascot X/-Y/Z placement orders, Mascot axis/scale conversion, skipped
  light records, and placeholder slots. Do not collapse these into one Euler
  convention when binding SceneV1 assets.
- Full site data contains 136 `placement-set-*-v2.json` manifests under level
  derivative directories. They are the exact build-bound input for the room
  renderer. Version 2 includes registry/render fields, Java parallel-array
  indices, Sprite3D timing, and section ambient/background values. The safe
  profile must keep `placement_url` null and must never emit those coordinate
  manifests or any model/texture asset URLs.
- Full-profile level museum pages now consume those manifests one section at a
  time in Rust/WASM. `assemble_static_scene_instances` bakes ordinary source
  poses at frame zero in parent-then-local order and preserves material flags.
  Camera-facing sprites retain exact textures and recovered fire-sheet timing;
  ambient and M3G omni/spot lights evaluate live. The corpus currently expands
  to 726 sprite records (60 animated fire), 930 M3G light placements, and 310
  explicitly skipped Mascot lights across 728 sections. Do not present this as
  complete level emulation: enemy/special loaders, live placed-geometry
  animation, and seamless section traversal are pending.

## Workspace map

- `originals/`: immutable downloaded JAR/JAD/ZIP distributions.
- `tools/classify.py`: fingerprints payloads and classifies engine lineages.
- `tools/catalog_resources.py`: rebuilds the deduplicated SQLite/TSV resource
  catalog from `originals/`.
- `tools/decompile.sh`: reproducibly decompiles representative archives with
  CFR into `reference/decompiled/`.
- `reference/`: generated catalogs, decompiled Java, and localization extracts.
- `reference/java-symbols.sqlite3`, `java-methods.tsv`, and `java-matches.tsv`:
  generated bytecode identities, method inventory, and unreviewed candidates.
- `preservation/`: reviewed semantic/build maps and layered named Java
  reconstruction.
- `port/`: Rust workspace containing format parsers/CLI, the common scene model,
  deterministic native renderer, site exporter, and browser WASM renderer.
- `web/`: Astro encyclopedia. `public/generated/`, `public/wasm/`, and `dist/`
  are regenerated outputs and must not be hand-edited.
- `Justfile`: canonical classification, catalog, test, check, and site workflows.
- `docs/GOALS.md`: definition of done and working rules.
- `docs/STATUS.md`: discoveries, completed work, next tasks, and open questions.
- `docs/VARIANTS.md`: build families, reference choices, and duplicate policy.
- `docs/FORMATS.md`: catalog schema and format/parser findings.
- `docs/CLASS_MAP.md`: provisional semantic names for obfuscated Java classes.
- `docs/JAVA_PRESERVATION.md`: bytecode catalog schema, matching rules, and
  reconstruction workflow.
- `docs/WEBSITE.md`: resource encyclopedia and WASM renderer plan.

## Non-negotiable working rules

- Never modify files in `originals/`.
- Delete only a cryptographically proven accidental duplicate. Preserve
  meaningful device/language aliases even when their payload bytes match.
- Preserve provenance and unknown fields. Do not assign semantic names to binary
  fields until decompiled consumers or cross-build evidence justify them.
- Parsers must reject malformed/truncated data without panicking and should be
  validated against every matching unique catalog blob, not one hand-picked
  file.
- Generated outputs must be reproducible by scripts. Do not manually patch
  decompiled Java or generated catalog/localization files.
- Keep custom format logic in Rust and reusable from native binaries and WASM;
  do not create an independent JavaScript parser implementation.
- Do not publicly redistribute third-party archives or extracted assets unless
  rights are confirmed. Keep local research data separate from deployable site
  output.
- Update `docs/STATUS.md` for material discoveries and the relevant focused doc
  whenever a format, class, variant, or architecture conclusion changes.

## Research and implementation approach

Use the original bytecode and resources as the ground truth. Compare multiple
lineages to separate core behavior from device adaptations. When CFR output is
ambiguous, inspect bytecode with `javap` and compare sibling builds. Record
stable renames in `docs/CLASS_MAP.md`; do not rewrite generated sources merely
to make them prettier.

For format work, select fixtures by SHA-256 from the catalog, add bounded cursor
parsing and structural validation, run the full corpus tests, and document both
confirmed semantics and remaining unknowns in `docs/FORMATS.md`.

For the Linux port, prefer a common intermediate model for maps, meshes,
materials, animation, and localization. Keep game state independent from the
desktop renderer so the same parsed representation can power tests, exporters,
and the browser viewer.

For Java preservation, leave regenerated decompiler output untouched. Build a
method/field-level cross-version symbol map, classify common versus platform
behavior, and write any named reconstruction in a separate tree with links to
build hashes and bytecode evidence. “Combine versions” means a traceable common
model plus explicit variant adapters, not a textual merge of CFR output.

For the website, export deterministic, versioned, web-safe metadata from SQLite.
Use native tooling for thumbnails/fallback renders and compile the shared Rust
parsers/renderers to WASM for interactive scenes. Every displayed artifact must
link back to its build/path/hash provenance. Preserve the encyclopedia/museum
split documented in `docs/WEBSITE.md`, and keep the exporter plus frontend on
the same type-then-name resource ordering.

## Highest-value next work

1. Capture matched Java ME/emulator views for the checked native Z1/room poses
   and document remaining specular, blend, winding, and color-space differences.
2. Extend the reviewed N70/English-6630 map to high-value methods and fields,
   beginning with `Application`, `GameCanvas`, and `ResourceManager`; use
   `just java-variants` to retain genuine lineage/device deltas.
3. Capture Mascot reference-runtime poses and timing so the explicit 30 fps
   museum preview rate, lighting, blend modes, and bone evaluation can be
   compared with the original vendor runtime.
4. Investigate faithful Yamaha MA/FM synthesis beyond the labeled SMAF-to-MIDI
   approximation already available.
5. Finish Unicode mappings, enemy/special level loaders, live placed-object
   animation, and linked-section room navigation.
6. Scaffold separate Rust crates for game state, platform I/O, and rendering
   around the recovered boundaries in `docs/CLASS_MAP.md`.

If counts or conclusions drift, regenerate the catalog/tests first and update
this file and `docs/STATUS.md` together rather than preserving stale numbers.
