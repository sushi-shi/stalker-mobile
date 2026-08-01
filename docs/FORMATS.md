# Resource formats

The generated catalog is `reference/resources.sqlite3`; the searchable flat
index is `reference/resources.tsv`. Run `tools/catalog_resources.py` to rebuild
both from the original downloads.

## Catalog schema

- `builds`: one row per direct or ZIP-contained JAR payload.
- `resources`: content-addressed unique non-class entries, including raw bytes.
- `occurrences`: every logical path/build where a resource appears.
- `jads`: installer descriptors and their parsed fields.

The catalog deliberately stores duplicate occurrences but only one copy of each
unique resource blob. This lets us answer both “which builds contain this?” and
“which differently named files are actually identical?”

## Standard or documented formats

| Kind | Handling plan |
|---|---|
| PNG | Decode with a maintained Rust image library. |
| MIDI / AMR | Convert during asset preparation or decode through an audio library. |
| MMF / SMAF | Bounded Rust structure/event parser and labeled MIDI/Opus/MP3 approximation implemented; faithful Yamaha MA synthesis remains separate work. |
| M3G (`*.m3g`) | Rust container and typed scene/animation decoder implemented; mesh-bearing files convert to animated SceneV1 and render natively and in WASM. |
| JAD / manifest | Simple key/value parser; metadata only. |

## Custom formats requiring Rust parsers

| Resource | Current evidence | Parser status |
|---|---|---|
| `d` | Monolithic bootstrap pack with one or two bitmap-font atlases, glyph-index text, sprite atlas records, and composition tables. | Structural Rust parser implemented |
| `g2d` | Seven PNG images stored without repeated PNG signatures/chunk identifiers. Each chunk keeps its payload and CRC. | Rust parser and lossless PNG reconstruction implemented |
| `objects` | Length-prefixed registry of object type/subtype, model path, texture path, two render flags, and fixed-point scale. Shared by M3G and Mascot branches. | Structural Rust parser implemented |
| `*.z1` | Custom indexed mesh: materials, signed-byte positions/normals, texture coordinates, triangles, and strip metadata. | Parser, SceneV1 converter, and textured interactive renderer implemented |
| `l0`-`l16` | Length-prefixed level/room graph shared by M3G and Mascot branches. Seven record groups per section plus indices and an optional link. | Bounded parser, semantic LevelMapV1 conversion, same-build object resolution, SVG preview, and interactive top-down viewer implemented |
| `*.mbac` / `*.mtra` | Mascot Capsule Micro3D model/action formats, identified by `MB`/`MT` version-5 headers. | Bounded Rust parsers, SceneV1 conversion, native rendering, and interactive WASM animation implemented |

Corpus validation on 2026-08-01: the Rust parsers consumed all 63 unique Z1
meshes, both object registries, all 34 unique level blobs, all 10 G2D packs, all
37 unique `d` packs, all three unique M3G containers, all three unique SMAF
files, all 164 unique MBAC
models, all three unique MTRA action tables, and all six unique Mascot BMP
atlases without trailing data or truncation errors.

## Confirmed level and room-graph semantics

The M3G and Mascot loaders consume the seven per-section record groups in the
same order and with the same roles. Cross-lineage evidence supports the
following names:

| Group | Recovered role |
|---|---|
| A | Viewpoints and room-entry links, including destination section/viewpoint and yaw limits |
| B | Transition-path control points and timing codes |
| C | Scenery instances with object-registry index, yaw, and scale |
| D | Light instances with object-registry index and yaw |
| E | Fully oriented prop instances with object-registry index and scale |
| F | Interactive or quest instances with mutable state and two still-raw controls |
| G | Enemy spawns with two alternate positions, heading, navigation flags, and archetype |

Runtime coordinates divide stored fixed-point X/Y/Z by 100 and negate Z. The
section header supplies the anchor, heading, tag, ambient color/intensity, and
background color. The file header identifies the initial section and viewpoint.
`stalker-scene::from_level_with_objects` retains those semantics, validates all
cross-section destinations and registry indices, and embeds the same-build
object definitions while preserving uncertain controls explicitly.

Placement is runtime-specific even though the serialized records are shared.
`LevelMap::placement_graph` now makes that choice explicit: M3G reproduces the
oriented-prop X, Z, Y `preRotate` sequence, while Mascot reproduces X, negative
Y, Z, remaps `(x, y, z)` to `(x, -z, y)`, and applies its recovered `0.0245`
world-to-model factor. Mascot light records remain present in the archive graph
but have no render transform because that Java loader intentionally skips them.
All 34 level/registry pairs produce finite placement graphs without losing a
placed record; placeholder registry slots remain explicitly unresolved.
Full exports materialize all 136 build/resource variants as
`placement-set-*-v2.json`. Each placed record carries its exact model and
texture resource hash/URL, transform, runtime profile, registry hash, build
provenance, registry type/render fields, and Java parallel-array index. Version
2 also preserves each section's ambient color/intensity and background color,
plus explicit scaled-Sprite3D sheet/frame timing. Safe exports retain only
aggregate relationships: they emit no placement files, placement URLs, or
model/texture asset URLs.

The WASM museum can consume one manifest section at a time. Shared Rust scene
assembly evaluates ordinary source models at frame zero, applies the parent
placement before its local node transform, bakes skeletal vertices/normals,
preserves per-material culling/blending, and frames the resulting bounds. M3G
scaled sprites use camera-facing unit quads and the Java record scale (which
replaces, rather than multiplies, the registry scale). The `sfire1.png` sheet
uses its recovered eight-column crop, five displayed frames, 200 ms cadence,
and Java per-instance phase. Room ambient and M3G registry lights are evaluated
live, including light animation. Placeholders, enemy loader groups, special
loaders, live animation of placed geometry, and linked-section traversal remain
outside this composition boundary.

The 34 unique level blobs contain 182 sections, 338 viewpoints, 186 transition
paths, 1,428 scenery instances, 310 lights, 1,034 oriented props, 128
interactive records, and 432 enemies. The 17 M3G levels use a 99-definition
registry; the 17 Mascot levels use an 89-definition registry. Every placed
object index is in range. Full website exports group the model/texture
relationships into 136 exact build-aware resource sets (six variants for each
M3G level and two for each Mascot level). The safe profile keeps hashes and
relationships and aggregate bounds but emits no detailed coordinate map, blobs,
derivative media, or asset URLs.

## Confirmed M3G container structure

`stalker-formats::m3g` validates the 12-byte JSR-184 signature, little-endian
section lengths, uncompressed and zlib sections, Adler-32 section checksums,
object type/length framing, the version/file header, and NUL-terminated external
references. `stalker-formats::m3g_objects` then decodes the corpus-used scene
and animation layouts with bounded little-endian reads and resolves reference
indices.

All 20 M3G build occurrences deduplicate to the same three blobs:

| Resource | Bytes | Sections | Objects | External resources |
|---|---:|---:|---:|---|
| `Lights.m3g` | 777 | 3 | 24 | none |
| `ForestDecors.m3g` | 5,505 | 4 | 60 | `texobj2.png`, `texforest1.png` |
| `pers.m3g` | 19,519 | 4 | 200 | `null.png`, `texobj2.png` |

They declare M3G 1.0 and `H3T Export Plugin Ver.1.2`. The observed object
subset is Header, ExternalReference, AnimationController, AnimationTrack,
Appearance, Background, Camera, CompositingMode, PolygonMode, Light, Material,
KeyframeSequence, VertexArray, VertexBuffer, TriangleStripArray, Texture2D,
Mesh, and World. The parser names the full standard type-ID range but preserves
unknown IDs instead of rejecting future corpus additions. Controllers, tracks,
keyframe sequences, and `Light` are typed. Light decoding retains the inherited
node, constant/linear/quadratic attenuation, RGB color, mode, intensity, spot
angle, and spot exponent with domain validation.

## Confirmed M3G scene conversion

`stalker-scene::from_m3g` converts `ForestDecors.m3g` (7 meshes) and `pers.m3g`
(20 meshes) through the same SceneV1 boundary as Z1. It retains component and
general node transforms for per-frame evaluation and applies vertex scale/bias,
texture-coordinate scale/bias and texture transforms, alternating strip
winding, culling, alpha thresholds, blending, and external image references.
All geometry-bearing corpus files rasterize non-empty with their same-build
original textures. The meshless `Lights.m3g` now converts to a zero-primitive,
ten-light SceneV1 asset so room placement can select a light by its M3G user ID;
its standalone resource remains marked partial because it has no visual
geometry or fallback snapshot.

The corpus has 37 controllers, 37 tracks, and 37 keyframe sequences. `pers.m3g`
contains 16 linear translation tracks, 16 SLERP orientation tracks, and one
light translation track over a 2,800 ms loop; its 16 referenced mesh nodes now
animate in native and WASM renderers. `Lights.m3g` has four decoded tracks over
1,000 ms for orientation, intensity, color, and intensity. Its ten registry
lights use user IDs 1-10: nine omni lights and one spot light. Two additional
model-local lights occur elsewhere in the corpus, including the animated omni
light in `pers`. SceneV1 evaluates orientation/translation, color, and intensity
channels per frame. `ForestDecors.m3g` has a controller but no mesh tracks. No
file contains a `SkinnedMesh`: `pers` is an assembly of 20
ordinary mesh nodes, so no skeletal deformation should be inferred. JSR-184
orientation interpolation follows the specified general SLERP path rather than
silently forcing the shortest quaternion path.

## Confirmed Z1 rendering semantics

`stalker-scene::from_z1` mirrors the M3G construction in the decompiled loader
(`reference/decompiled/m3g-en-nokia6630/ac.java`):

- signed-byte positions receive the mesh node's final `0.1` scale;
- normals are normalized before lighting;
- unsigned texture coordinates add the stored UV bias and use the stored scale
  divided by `1,000,000`;
- each record currently describes a three-index triangle strip, matching every
  corpus fixture;
- texture name, alpha threshold, blend mode, the raw material render flag, and
  the loader-created diffuse/emissive colors survive in SceneV1 and drive both
  renderers;
- the loader maps first-material flag `1` to JSR-184 `CULL_NONE` (162), and
  other observed values to `CULL_BACK` (160); it also enables two-sided lighting
  when any material flag is `1`. SceneV1 retains those recovered Java semantics
  instead of inventing per-material culling.

A corpus-domain regression test locks the only observed Z1 values: render flags
`0`/`1`, blend values `0`/`65` (`ALPHA_ADD`), alpha thresholds `0`/`50`/`100`,
and three-index strips. Each mesh uses one uniform render flag across all of its
materials. The three threshold-zero sky meshes receive the loader's white
emissive color; all Z1 materials retain the JSR-184 default diffuse color of
`0.8`. M3G tests lock the exact observed cull, winding, shading, depth/write,
blend, wrap, filter, and vertex-color-tracking state rather than merely accepting
the surrounding JSR-184 constant domains. The
native and WASM renderers both flip back-face normals when two-sided lighting is
enabled; this is separate from disabling culling and must not be conflated with it.
Z1 textures use nearest-neighbor sampling because the Java loader explicitly
calls `setFiltering(FILTER_BASE_LEVEL, FILTER_NEAREST)`; M3G materials retain
their individual Texture2D image-filter choice and decoded diffuse/emissive
colors in SceneV1. M3G vertex-buffer color arrays/defaults are used only for a
null material or enabled vertex-color tracking, as required by JSR-184; every
geometry appearance in this corpus has a material and disables tracking.

All 63 unique Z1 blobs convert successfully, and every texture name resolves
case-insensitively against resources from the same build. Shared model hashes
produce 127 distinct build/device texture sets. The renderer samples textures,
applies alpha thresholds, and supports opaque, alpha-blended, and additive
materials. Coordinate-bias fields read next to positions are retained by the
structural parser but were not applied by the observed Java loader, so the
converter does not invent a use for them.

`stalker-render` supplies a fixed-camera CPU rasterizer matching the museum
shader's current lighting, repeat and per-material nearest/linear sampling, alpha threshold, opaque/alpha/
additive blending, depth writes, and mesh-wide culling. It rasterizes all 63
models in corpus tests. Five 320×240 baselines under
`reference/render-snapshots/` lock model hashes, texture hashes, raw-pixel FNV
digests, foreground coverage, and PNG SHA-256. They are implementation baselines,
not evidence of pixel equivalence to an original handset; matched Java ME
captures are still required for that claim.

The typed M3G graph also preserves ambient/specular colors, shininess, exact
compositing write masks, and depth offsets. The current SceneV1 renderer does not
yet reproduce scene-light evaluation, ambient/specular lighting, or alpha-only
write masking. This corpus has uniform zero depth offsets and always enables RGB
and depth writes, so those omissions do not change visible RGB/depth behavior;
reference-runtime captures are still needed to calibrate lighting.

## Confirmed Mascot model and animation subset

The Sony Ericsson lineage uses Mascot Capsule Micro3D version 3 runtime files.
`stalker-formats::mascot` implements bounded version-5 MBAC and MTRA readers,
including the LSB-first packed vertex/normal representation, polygon patterns,
triangles/quads, pixel-space UVs, bones, all action transform types 0–6,
keyframes, dynamic pattern masks, and the unexplained 20-byte footer. The
layout was cross-checked against the Apache-2.0 JL-Mod Mascot implementation
and then constrained by every matching catalog blob.

The 164 unique MBAC models contain 9,990 vertices and normals and 8,820 textured
polygons. Every model uses vertex/normal format 2, polygon format 3, bone format
1, one texture, no colored polygons, and either one or 12 bones. Models have one
or six visibility patterns. The only material flag words are `0x20`, `0x31`,
`0x34`, `0x120`, `0x124`, `0x130`, `0x134`, `0x135`, `0x220`, `0x221`,
`0x231`, `0x234`, and `0x235`. SceneV1 retains the complete raw word while
applying the confirmed observed low-bit meanings: palette-zero transparency,
half/add/reverse-subtract blending, double-sided polygons, and lighting. The
vendor source also names bit 6 as specular, but no corpus material sets it.
Nearest-neighbor filtering matches the vendor runtime.

The three MTRA blobs each contain one action. They use one or 12 bones, 140 or
280 frames, type-6 translation/direction/roll tracks, and one dynamic pattern
entry. Bind and action matrices use 12-value row-major affine transforms;
rotation/scale fixed-point values divide by 4,096, roll values multiply by
π/2,048, and translations remain in model units. Parent transforms propagate
through the bone hierarchy. Quads triangulate as `(a,b,c), (c,b,d)`, matching
the recovered loader.

Exact model-to-atlas binding comes from each build's `objects` registry. The
Java-only special paths bind `pers_*` to `t3.bmp`/`anim_pers.mtra`, `weap_*` to
`t2.bmp`/`anim_weap.mtra`, and `flash.mbac` to `t3.bmp`/`flash.mtra`. The
unregistered surviving `Sky3_00.mbac` uses the same `t3.bmp` atlas as its sky
siblings. All six unique indexed atlases decode to top-down RGBA with palette
index zero transparent, as requested by the Java `Texture(path, true)` calls;
materials without the polygon transparency bit deliberately ignore that alpha.

MTRA key times are abstract frames: game code passes fixed-point frame numbers
at context-dependent gameplay rates. SceneV1 therefore records an explicit
30 fps museum-preview rate instead of claiming it is original timing. Native
and WASM renderers evaluate bones, action interpolation, dynamic visibility,
per-material culling, and the three Mascot blend equations. Reference handset
captures are still needed to calibrate preview timing and lighting.

## Confirmed SMAF/MMF subset and browser audio derivation

The corpus has three unique Yamaha SMAF files (158, 201, and 3,475 bytes). All
use an `MMMD` root with a big-endian 32-bit declared payload length. The final
two bytes inside that payload are a file-wide CRC using polynomial `0x1021`,
initial value `0xffff`, and a complemented result. Every corpus file validates
and then carries the same preserved `1d0f` two-byte carrier trailer outside the
declared root payload.

Each file contains `CNTI` metadata and one or four `MTRn` score chunks. `CNTI`
has five fixed fields followed by comma-delimited tags; all three identify
PsmPlayer 5.0 and retain the raw option bytes as well as decoded `ST`, `CR`, and
`VN` values. The six score tracks are Handy Phone Standard format/stream
sequence type zero, use 4 ms duration and gate-time bases, and all contain
`Mtsq` event data; one track per file also contains `Mtsu` setup. Their setup
data has 18 Yamaha system-exclusive messages. The score parser covers notes/
gates, program and bank
selection, octave shifts, modulation, volume, pan, expression, pitch bend,
SysEx, supported meta events, no-ops, and end markers. Handy Phone durations
use Yamaha's one/two-byte encoding rather than Standard MIDI VLQ. Unknown root
and track subchunks, raw setup/sequence chunks, reserved short controls, and the
carrier trailer remain represented instead of being discarded.

Corpus guards lock the three files to 6 tracks, 920 events, 465 notes, 18 setup
SysEx messages, and maximum recovered durations of 0.372, 0.448, and 29.564
seconds. Every prefix ending before the stored CRC is rejected. The parser also
exposes `stalker-inspect smaf`; `stalker-extract smaf-midi` writes a deterministic
Standard MIDI format-1 transcription.

That transcription uses a fixed one-tick-per-millisecond tempo, recovered note
and controller timing, the Handy Phone `+36` melodic pitch base and octave
shifts, channel-status and bank-selected rhythm mappings, and a General MIDI
percussion approximation. It carries the Yamaha
setup SysEx but does **not** emulate the MA FM/wavetable engine or its custom
voices. The limitation is embedded as MIDI text and repeated on every website
page and derivative label. TiMidity independently accepts all three generated
files; the largest plays with zero cut or lost notes.

The full site exporter decodes AMR with FFmpeg, synthesizes original MIDI and
the approximate SMAF transcriptions with TiMidity, then writes Ogg Opus and MP3
fallbacks with metadata stripped. All 29 AMR/MIDI/MMF resources now have
playable previews. The original MMF, approximate `.mid`, format analysis, and
build/path/hash provenance remain downloadable separately.

Parsers live in the Rust `stalker-formats` crate. Each parser should:

- reject truncated and inconsistent input without panicking;
- preserve unknown fields;
- expose byte offsets for reverse-engineering notes;
- have fixtures selected by SHA-256 from the catalog;
- gain a round-trip or cross-build consistency test once its structure is known.

Do not guess field meanings in public APIs. Temporary structural names such as
`field_04` are preferable until cross-build evidence establishes semantics.

`stalker-extract` reconstructs the PNGs from `g2d` or `d` and exports the
glyph-index string table from `d` for localization analysis. Glyphs 0-77 and
the space/line-break controls are decoded; unmapped localized glyphs are kept as
`{NN}` placeholders.

Generated language references live under `reference/localization/`. Each has
395 indexed strings plus the reconstructed bitmap fonts and glyph rectangles.
