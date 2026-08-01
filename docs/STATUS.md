# Status

Last updated: 2026-08-01

## Completed

- Collected all 41 JARs, 41 JADs, and five ZIP distributions under
  `originals/`; the inventory, catalog, and decompiler tools read from there.
- Added a reproducible Nix development shell for Java analysis, Rust/native
  port development, archive inspection, and resource/database work.
- Inventoried the initial E60 ZIP, E61 JAR, and E61 JAD.
- Confirmed all archives identify the game as `Stalker`, vendor `Qplaze`,
  version `1.1.0`, CLDC 1.0/MIDP 1.0.
- Confirmed Java class format 45.3 and heavy identifier obfuscation.
- Successfully decompiled all 35 classes of the E61 build with CFR 0.152.
- Identified Java ME dependencies: LCDUI, RMS, MMAPI audio/vibration, and (for
  the Nokia/high-end lineage) JSR-184 Mobile 3D Graphics.
- Classified 47 discovered payload instances as 45 unique JAR payloads before
  duplicate cleanup.
- Moved the accidental byte-for-byte copy `Stalker_ru_nokn70(1).jar` out of the
  workspace after verifying it matched `Stalker_ru_nokn70.jar` by SHA-256.
- Kept `Stalker_ru_mote1000.jar` and `Stalker_ru_motrazrv3x.jar`: the JAR bytes
  are identical, but they are intentional device aliases with separate JADs.

## Important findings

- There is one game with many ports, not many distinct games.
- Four implementation lineages are present; see `VARIANTS.md`.
- The M3G builds contain 35 classes, three `*.m3g` scene/model files, 63 custom
  `*.z1` object files, PNG textures/UI, MIDI/AMR audio, and opaque level data.
- E60 is 352x416 portrait with half-resolution world textures; E61 is 320x240
  landscape with higher-resolution world textures and separate character skins.
- N70 is the largest M3G package and contains the richest high-resolution asset
  set. English Nokia 6630 is the best semantic reference because its bytecode
  lineage closely matches the Russian/Czech M3G versions and its user-facing
  strings are readable.
- The non-M3G variants appear to carry a custom low-resource renderer adapted
  into several device-specific codebases, except for the 42-class Sony Ericsson
  branch, which uses Mascot Capsule Micro3D v3.
- The opaque resource `d` changes between language variants and is a priority
  target for decoding.
- Built `reference/resources.sqlite3`: 46 build payloads, 41 JADs, 4,303
  resource occurrences, and 616 unique blobs (about 3.0 MB of deduplicated raw
  resource data).
- Implemented Rust structural parsers for `*.z1`, `objects`, `l0`-`l16`, `g2d`,
  `d`, and the standard M3G container/object framing plus its scene and
  animation subset.
- Validated those parsers against every matching unique catalog blob: 63 Z1
  meshes, two object tables, 34 level files, 10 G2D packs, and 37 data packs.
- Validated all three unique M3G files across their 60 build occurrences,
  including section lengths, zlib streams, Adler-32 checksums, object framing,
  header metadata, and external references. `Lights.m3g`, `ForestDecors.m3g`,
  and `pers.m3g` contain 24, 60, and 200 objects respectively.
- The M3G files are version 1.0 output from `H3T Export Plugin Ver.1.2`. The
  typed decoder resolves their object references and the mesh/light path:
  transforms, appearances, materials, external textures, vertex arrays and
  buffers, triangle strips, meshes, worlds, animation controllers/tracks/
  keyframes, typed light attenuation/color/mode/intensity/spot fields, and
  relevant render state. Unknown object types remain preserved.
- Reconstructed the G2D payload as seven valid standalone PNG streams.
- Identified the L6 `d` variant as a one-font pack; other parsed builds store two
  fonts before the shared text/sprite tables.
- Added a provisional high-confidence class map in `CLASS_MAP.md`.
- Recovered the compact Latin glyph code page, including its deliberate `o`/`0`
  and `s`/`5` glyph reuse, and decoded all 395 English string-table entries.
- Added a Rust extractor for packed PNGs, font metrics, and localized string
  tables.
- Added `stalker-scene`, a renderer-neutral serializable scene model. Its Z1
  converter follows the recovered Java loader semantics and converts all 63
  unique meshes in the corpus. Its M3G converter renders the 7-mesh
  `ForestDecors` and 20-mesh `pers` graphs and converts meshless `Lights.m3g`
  to a ten-light SceneV1. `pers` evaluates 32 mesh-node tracks and its embedded
  light translation over 2,800 ms; `Lights` evaluates orientation, RGB, and
  intensity tracks over 1,000 ms.
- Added `stalker-site-export`, which reads the catalog read-only and emits a
  versioned content-addressed static dataset. The `full` profile includes source
  blobs and derived media; `safe` emits metadata and provenance only.
- Full exports update media directories in place so a running Astro development
  server does not lose its static-file watch. Viewer asset loads also retry
  transient 404s and report the resolved URL; safe exports still remove all
  blob and derivative media explicitly.
- The full exporter reconstructs G2D images and bitmap-font atlases, converts
  BMP to PNG, normalizes Z1 to SceneV1 JSON, and produces Ogg Opus plus MP3
  browser previews for all five AMR, 21 MIDI, and three MMF resources.
- Added a static Astro museum with faceted archive search, 46 build pages, 616
  resource pages, provenance, image controls, playable audio, and exhibits. The
  production build generates 1,268 pages.
- Split the website presentation into a restrained, Wikipedia-like light
  encyclopedia and a separate dark museum mode. Archive images are static and
  non-museum pages avoid decorative motion; artifact-driven texture, animation,
  3D camera, and audio controls remain in the museum. Resource catalogs,
  indexes, build listings, and exhibit navigation sort first by media type and
  then by canonical filename, with stable filename/hash tie-breakers.
- Added an explicit museum inspection pass for open or one-sided 3D assets.
  Recovered front faces render first and mark stencil; correctly lit back faces
  then fill only untouched silhouette pixels. This keeps Stone1 visible from
  below and fills missing barrel sides without exposing interiors over valid
  surfaces, which had made `IndustryBuild6_00.z1` and
  `IndustryBuildA2_00.z1` appear noisy under a global unculled pass. The toolbar
  can disable gap filling and restore strict game culling. Normalized scenes
  and deterministic snapshots remain game-accurate, and a bottom-camera
  Stone1 corpus regression guards the original disappearance failure.
- Added `stalker-web`, a Rust/WASM wgpu Z1/M3G viewer with WebGPU/WebGL2 support,
  high-DPI rendering, orbit/pan/zoom, pointer-lock fly controls, and M3G
  animation play/pause/scrubbing.
- High-DPI canvas backing sizes are clamped, with aspect ratio preserved, to
  `max_texture_dimension_2d`. This fixes wgpu surface configuration failures on
  WebGL adapters capped at 2048 pixels (including the reported 2220×1290 case).
- Added same-build Z1 texture resolution and device-variant selection. All 63
  models resolve without missing material textures into 127 texture sets; the
  renderer implements texture sampling, alpha thresholds, alpha/additive blend
  modes, and the mesh-wide culling behavior recovered from Java.
- Audited every corpus Z1 render constant against the Java loader and official
  JSR-184 values. This corrected an inverted flag: value `1` means `CULL_NONE`,
  not back-face culling, for `Barrel1`, `Barrel2`, and `ConcreteTube1`. It also
  restored the loader's nearest texture filtering and made both renderers apply
  the associated two-sided lighting by flipping back-face normals.
- Extended that audit to material and compositing state. SceneV1 now preserves
  diffuse/emissive color, unlit material selection, and M3G vertex color when
  the specification says it is active. The Z1 loader's default `0.8` diffuse
  material and white-emissive rule for `Sky1_00`, `Sky2_00`, and `Sky3_00` now
  drive both native and WASM output. M3G appearances use their decoded white or
  gray diffuse colors instead of an invented viewer palette.
- Corpus regressions lock the complete observed M3G state rather than broad
  constant ranges: back culling, smooth shading, CCW winding, depth test/write,
  RGB-only writes, `REPLACE`/`ALPHA` blending, zero alpha threshold/offset,
  texture `MODULATE`, repeat wrapping, base-level nearest filtering, and no
  vertex-color tracking. Every Z1 mesh also has one uniform culling flag across
  all its materials, validating the current scene-wide culling representation.
- Decoded all 37 M3G animation controllers, tracks, and keyframe sequences.
  `pers` contains 16 linear mesh-translation and 16 general-path SLERP
  mesh-orientation tracks plus one light track; `Lights` has four light-property
  tracks. No M3G contains `SkinnedMesh`, so `pers` requires node animation but
  not skeletal skinning. Native and WASM renderers evaluate the mesh tracks,
  and exact native 0/700 ms pose digests guard the result.
- Implemented bounded Rust parsers for Mascot Capsule Micro3D version-5 MBAC
  models, MTRA action tables, and indexed BMP atlases. Corpus validation covers
  all 164 unique models, all three unique action tables, and all six unique
  `t1`/`t2`/`t3` atlases. The models total 9,990 vertices/normals and 8,820
  textured polygons; observed bone counts are one/12 and pattern counts are
  one/six.
- Added Mascot-to-SceneV1 conversion with bind hierarchies, per-vertex bone
  ownership, all recovered action transform types, linear keyframe evaluation,
  dynamic pattern masks, quad winding, pixel-space atlas UV normalization,
  nearest filtering, palette-zero transparency, per-polygon culling, and exact
  half/add/reverse-subtract blend equations. The native renderer proves that a
  12-bone character changes pose between frame 0 and frame 90.
- Recovered build-aware Mascot resource binding. Environment models use the
  shared `objects` registry; Java call sites bind `pers_*` to `t3` plus
  `anim_pers`, `weap_*` to `t2` plus `anim_weap`, and `flash` to `t3` plus its
  own action. `Sky3_00` is the only surviving unregistered model and shares the
  `t3` sky atlas with its siblings. Every one of the 164 model blobs now loads
  with a texture from an actual containing build.
- Exercised a production WASM build in headless Firefox through the WebGL
  fallback with multiple texture-set selections and validated the emitted WASM.
- Added `stalker-render`, a deterministic fixed-camera CPU rasterizer mirroring
  the current museum scene/material semantics. Corpus tests rasterize all 63 Z1
  meshes with same-build textures.
- Added five provenance-locked 320×240 reference snapshots: three texture sets
  for identical `IndustryBuild2` geometry, additive-alpha acid, and the barrel's
  Java-verified `CULL_NONE` behavior. Regeneration verifies both raw-pixel
  digests and PNG SHA-256.
- The full site exporter now emits 297 native fallback snapshots: 127 for Z1
  texture sets, 164 for Mascot, and three each for `ForestDecors.m3g` and
  `pers.m3g`. The museum shows one while WASM loads. The safe profile was
  verified to contain no blobs, derived snapshots, or texture URLs.
- Full and safe website catalogs expose M3G and Mascot structure. The full
  profile exports all 164 MBAC files as normalized SceneV1 with exact PNG atlas
  derivatives; 16 character/weapon/flash model variants include playable MTRA
  animation. The Rust/WASM viewer performs bone deformation and pattern
  visibility updates per frame with play/pause/scrubbing. MTRA stores abstract
  frames, so the current 30 fps museum preview rate is explicit and awaits
  reference-runtime timing calibration.
- Implemented a bounded Rust SMAF/MMF parser for the three unique corpus files.
  It validates the file-wide complemented `0x1021` CRC, parses/preserves CNTI,
  MTR/Mtsu/Mtsq framing and the `1d0f` carrier trailer, and decodes all 920
  Handy Phone events: 465 notes across six tracks plus 18 Yamaha setup SysEx
  messages. Corpus tests reject every truncation before the declared checksum.
- Added a deterministic, explicitly approximate SMAF-to-Standard-MIDI
  conversion and `stalker-extract smaf-midi`. It preserves millisecond timing,
  note/controller events, octave shifts, percussion state, and setup SysEx but
  clearly states that Yamaha MA synthesis and custom voices are not emulated.
  TiMidity accepts all three transcriptions; the largest reports zero cut/lost
  notes. Full exports now include downloadable MIDI plus playable Ogg/MP3,
  structured per-track analysis, metadata tags, and the warning in both archive
  and museum pages.
- Website catalogs expose M3G version, authoring tool, external
  dependencies, section compression, and object-type counts. The full profile
  marks the two mesh-bearing files rendered and exposes SceneV1, snapshots, and
  interactive WASM views. Meshless `Lights.m3g` now exports its typed SceneV1
  for room composition but remains a partial standalone exhibit. Current totals
  are 599 rendered/playable, one partial, and 16 metadata-only resources.
- Recovered the shared level semantics from matching M3G and Mascot consumers.
  The 34 unique maps total 182 sections, 338 viewpoints, 186 transition paths,
  1,428 scenery instances, 310 lights, 1,034 oriented props, 128 interactive
  records, and 432 enemies. LevelMapV1 applies the runtime coordinate system,
  validates initial/destination viewpoints, preserves uncertain controls, and
  embeds the matching 99-entry M3G or 89-entry Mascot object registry. Every
  placed object index resolves in range.
- Added static SVG map figures to encyclopedia pages and a minimal interactive
  museum map with pan, zoom, route/object/enemy layers, and named object hover
  labels. Exported level records now carry 136 exact build-aware model/texture
  relationship sets and direct resource hashes. A fresh safe-profile audit
  produced exactly 617 JSON files, no blob/derived directories or asset URLs,
  while retaining aggregate map analysis and provenance relationships.
- Added a renderer-neutral placement graph for 3D room assembly. It resolves
  every placed record through its same-build registry and reproduces the two
  proven Java conventions instead of sharing a guessed Euler order: M3G uses
  X/Z/Y pre-rotation, while Mascot uses X/-Y/Z plus its axis conversion and
  `0.0245` world-to-model scale. All 34 corpus maps pass finite-transform and
  no-record-loss checks; skipped Mascot lights and placeholders stay explicit.
- Exported 136 exact build-bound placement-v2 manifests, one per level resource
  variant. Every instance points to the matching SceneV1 model and texture hash
  rather than a filename guess; v2 adds registry/render metadata, Java
  parallel-array indices, Sprite3D timing, and section ambient/background data.
  The safe profile was re-audited at 617 metadata JSON files with zero placement
  files, blob/derived directories, or placement/model/texture asset URLs.
- Extended every full-profile level room with the recovered M3G Sprite3D path.
  The 136 manifests contain 726 build-expanded sprites: static sprites and 60
  fire-sheet instances render as camera-facing unit quads with exact textures,
  Java record scale, eight-column/five-frame crop, 200 ms cadence, and
  per-instance phase. All referenced sprite/model/texture assets exist.
- Added typed runtime lights to SceneV1 and the WASM room shader. All 728
  build-expanded sections retain header ambient/background data; 930 M3G light
  placements resolve `Lights.m3g` user IDs 1-10 and evaluate ambient,
  directional, omni, and spot color/intensity/attenuation/cone state per frame.
  The 310 Mascot light records remain explicitly skipped because that Java
  loader skips them. Specular material response and native reference-renderer
  lighting remain pending.
- Users can switch minimally between the static map and one 3D section, select
  the exact build variant, and use Rust/WASM orbit or fly controls. Static
  geometry composition preserves parent/local transform order and material
  culling. Enemy groups, special loaders, cross-room traversal, and live
  animation of placed geometry remain explicit follow-up work.
- Added canonical `just` workflows. `just site-build` completes the full
  exporter/WASM/static-site pipeline; the safe build keeps raw resources out of
  publication output.
- Added an original-bytecode symbol catalog covering all 46 builds: 1,578 class
  occurrences, 24,700 fields, and 18,198 methods. It records exact and normalized
  hashes, descriptors, constants, API calls, field references, and resource
  strings without treating CFR output as identity.
- Generated 1,429 same-lineage and 341 cross-lineage class match candidates.
  Same-lineage matching has 1,424 mutual-best results; every candidate remains
  unreviewed until behavioral evidence promotes it to the manual symbol map.
- Expanded the hash-validated reviewed map to 9 semantic classes/27 class
  occurrences, 24 semantic fields/75 field occurrences, and 32 semantic
  methods/105 method occurrences. Reviewed behavior now covers lifecycle and
  screen routing, Canvas input/visibility, persistence, sprite tables, core
  health/carry state, item rules, and the gameplay update entry point.
- Chose Russian Nokia N70 as the quality-based canonical Java preservation
  baseline and retained English Nokia 6630 as the semantic naming reference.
  `preservation/builds.toml` now accounts for all 46 payload occurrences with
  exact hashes, four lineage roots, language/device policy, and source-layer
  composition. Validation finds 44 exact and 44 normalized class-tree variants:
  only the intentional Russian E1000/V3x aliases and the English/Russian LG
  C1100 class trees coincide.
- Moved the named `GameState` item economy into an explicit M3G/Mascot shared
  layer because both software-renderer families use different item IDs and
  layouts. `ItemType` gives provenance-backed names to 23 of IDs 101-126 and
  leaves three blank-text entries unresolved. Six raw armor arrays are now
  typed bullet/radiation/anomaly defense and price records. Tests compare every
  enum/raw ID plus boundary values with original N70, English 6630, and K300
  bytecode.

## Next

1. Continue method/field review from the N70 baseline, using English 6630 for
   names and the per-build class-delta report to promote only proven shared
   behavior. Reconstruct `Application`/`GameCanvas` routing and
   `ResourceManager` persistence with explicit lineage/device policies and
   original-bytecode behavioral tests; resolve item IDs 104-106 only if new
   evidence appears.
2. Capture matching camera poses from a Java ME reference runtime or original
   footage and compare them with the deterministic Z1 baselines. Validate the
   recovered ambient/omni/spot light result and add the remaining M3G specular
   material term; the current diffuse room lighting is evidence-backed but not
   yet reference-image matched.
3. Capture matched Mascot vendor-runtime poses and timing to validate skeletal
   transforms, visibility patterns, blend equations, and the explicit 30 fps
   museum preview rate.
4. Investigate faithful Yamaha MA/FM synthesis separately from the available,
   explicitly labeled SMAF-to-MIDI approximation.
5. Decode localized glyph tables; extend the build-bound 3D room viewer with
   enemy/special-loader cases, live placed-geometry animation, and seamless
   section transitions while retaining top-down maps as the static encyclopedia
   view.
6. Validate rendering behavior against a Java ME reference runtime or captured
   gameplay.
7. Scaffold the Rust game-state and desktop-renderer crates around the mapped
   `Application`, `GameState`, `World`, `Hud`, and `AudioManager` boundaries.

## Open questions

- What language is used by the unprefixed legacy downloads? Their device assets
  often match Russian releases, but filenames and payload comparisons alone do
  not prove the localized text language.
- Which remaining Z1 blend, lighting, and color-space details differ from a
  Java ME reference renderer, especially on translucent materials?
- How closely does the recovered M3G light setup match a reference runtime, and
  what remaining difference comes from the unimplemented specular term?
- Which non-M3G lineage best preserves behavior missing from the M3G builds?
- Can an existing JSR-184 implementation run these builds accurately enough to
  serve as a live reference on Linux?
