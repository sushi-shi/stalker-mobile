# Resource formats

The generated catalog is `_reference/resources.sqlite3`; the searchable flat
index is `_reference/resources.tsv`. Run `tools/corpus/catalog_resources.py` to rebuild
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

## Recovered bootstrap sprite and persistence schemas

The complete N70 `ResourceManager` recovery fixes the sprite-table portion of
`/d` to this big-endian order:

1. unsigned 16-bit primitive count;
2. one byte per primitive selecting an image slot;
3. signed 16-bit arrays for source X, source Y, width, and height;
4. one byte per primitive containing the MIDP `drawRegion` transform;
5. unsigned 16-bit composite-boundary count followed by signed 16-bit boundary
   entries;
6. unsigned 16-bit composite-part count followed by signed 16-bit reference,
   X-offset, and Y-offset arrays.

Negative part references recursively select another composite. The draw path
masks them with `0x7fff`, while the recovered bounds path masks them with
`0x007f`; the archive preserves that bytecode-level discrepancy until runtime
evidence proves whether it is intentional or a dormant bug.

The M3G/Mascot Record Management System layouts are also now separated from the
software-renderer lineages. In the N70 baseline, `qpset` is exactly three bytes
(sound, vibration, player count), `qppla` is a one-byte count followed by
one-byte-length-prefixed raw player-name records, and `qpmrsp` is an unversioned
fixed-order game-state stream whose array lengths come from the running build.
It therefore requires a build-aware decoder. V3x, L6, and LG C1100 retain
different per-player inventory/stat widths, name/elapsed-time prefixes, and
settings fields; these are variants, not compatible revisions of one record
schema.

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
`placement-set-*-v5.json`. Each placed record carries its exact model and
texture resource hash/URL, transform, runtime profile, registry hash, build
provenance, registry type/render fields, and Java parallel-array index. Version
4 also preserves each section's ambient color/intensity and background color,
explicit scaled-Sprite3D sheet/frame timing, exact M3G source-node IDs and
per-material textures, composed type-4 special characters, and enemy
archetypes/spawns. Version 5 adds all 338 viewpoint records with their raw
position/yaw limits and a camera pose in the selected runtime's SceneV1 basis.
The initial yaw is the signed angle from local -Z toward the section anchor,
the closed-form equivalent of the cosine-law and cross-product calculation in
both recovered Java loaders. It retains validated viewpoint destinations and
explicit section-link navigation records. Safe exports retain only
aggregate relationships: they emit no placement files, placement URLs, or
model/texture asset URLs.

The WASM museum uploads every manifest section as one partitioned exact-build
scene. Shared Rust scene assembly applies the parent placement before each local node transform,
preserves per-material culling/blending, and frames the resulting bounds. A
live primitive map reevaluates placed M3G node channels and Mascot skeletal
vertices/normals/pattern visibility on every animation frame. M3G
scaled sprites use camera-facing unit quads and the Java record scale (which
replaces, rather than multiplies, the registry scale). The `sfire1.png` sheet
uses its recovered eight-column crop, five displayed frames, 200 ms cadence,
and Java per-instance phase. Room ambient and M3G registry lights are evaluated
live, including light animation. M3G enemy composition selects one body mesh
with user ID 1-12 and its archetype accessory (22-24) from `pers.m3g`, applying
the exact bandit/killer/stalker/soldier skin only to the body. Mascot composition
binds the recovered `pers_*` body and optional AK74/Groza/L85 weapon to their
`t3.bmp`/`t2.bmp` atlases. Type-4 registry objects use the corresponding Java
special-character loader and preserve its initial animation position. Every
spawn is visible in the archival room overlay; viewpoint/direction state remains
in the manifest because combat visibility is not simulated. Placeholders and
combat-driven visibility remain outside this composition boundary. Navigation
controls switch resident primitive/light partitions without reloading. Each
viewpoint route stays distinct and applies its recovered destination position
and yaw; section-only links and the generic room dropdown frame section bounds.
The section/viewpoint pair is retained in the URL for reproducible deep links.

Standalone museum views of `sfire1.png` and `sglare1.png` use the in-game
crossed-effect construction: two fixed sprite planes intersecting at 90
degrees. They keep the registry's blending mode; Fire1 retains its recovered
five-frame, 200 ms crop clock while glare remains static. Their source-PNG
cards and upright native card snapshots remain still images. The snapshot is
rendered from the same shared scene at time zero and respects each plane's
explicit non-billboard policy. `sredglare1.png`
has no recovered bytecode consumer, object-registry entry, or level placement;
its museum-only crossed-sprite view borrows the recovered sibling
glare's additive presentation and makes no usage claim. Likewise, the four
leading images in `g2d` are presented with the shared Rust HUD weapon-layer
renderer, while the remaining three retain their recovered reticle identities.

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
(`_reference/decompiled/m3g-en-nokia6630/ac.java`):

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

The recovered level path keeps that native Y-up basis. Standalone museum
previews call `from_z1_presentation`, which maps `(x, y, z)` to the equivalent
Mascot `(x, -z, y) * 100 / 4096` Z-up coordinates and applies the same reviewed
useful-facing turn as an MBAC exhibit. The exact `100 / 4096` model-unit ratio
comes from Z1's `0.1` position scale and the equivalent MBAC coordinates' tenfold
integer precision; it is not the recovered `0.0245` level-placement
approximation. This is a presentation conversion only; it is never composed
into M3G level placements.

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
`_reference/render-snapshots/` lock model hashes, texture hashes, raw-pixel FNV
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
model vertices and every affine/animation spatial component divide by 4,096,
roll values multiply by π/2,048, and directions are normalized. Parent transforms propagate
through the bone hierarchy. The recovered loader expands source quads as
`(a,b,c), (c,b,d)`. Mascot's projection looks down +Z (`w = z`), while
SceneV1 uses a right-handed camera looking down -Z, so normalization reverses
those triangles to `(c,b,a), (d,b,c)`. This preserves the source front face and
makes geometric face normals agree with decoded vertex normals across all 164
MBAC models. A 180-degree rotation around the declared Z-up axis then normalizes
the runtime presentation direction for standalone museum/native views without
changing handedness or winding.

Exact model-to-atlas binding comes from each build's `objects` registry. The
Java-only special paths bind `pers_*` to `t3.bmp`/`anim_pers.mtra`, `weap_*` to
`t2.bmp`/`anim_weap.mtra`, and `flash.mbac` to `t3.bmp`/`flash.mtra`.
`Sky3_00.mbac` is unregistered and has no surviving Mascot texture binding:
its 196px UV rectangle is x=0..97, y=98..146, which selects the fire/foliage
slots of `t3.bmp`, and no Sony Ericsson build packages `texsky3.png`. The
standalone museum scene therefore keeps its geometry but deliberately leaves
its material untextured rather than presenting those unrelated atlas cells as
a third sky. All six unique indexed atlases decode to top-down RGBA with palette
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

## Byte-exact round-trips

Every format `stalker-formats` parses now has a writer beside its parser, and
`crates/stalker-formats/tests/roundtrip.rs` asserts `write(parse(blob)) ==
blob` over **every** unique blob the catalog holds for that format. This is a
much stronger claim than "it parses": a parser that silently drops a padding
bit, a stale count, or a field still named `field_04` parses fine but cannot
reproduce the file.

| Format | Unique blobs | Byte-exact | Notes |
|---|---|---|---|
| `*.z1` | 63 | yes | Five parallel triangle runs must be re-emitted grouped, not interleaved. |
| `objects` | 2 | yes | |
| `l0`-`l16` | 34 | yes | Optional record-A index and section link are written only where the file stored them. |
| `g2d` | 10 | yes | Also covers the packed-PNG chunk table. |
| `d` | 37 | yes | Both the two-font and Motorola L6 one-font layouts. |
| `*.mbac` | 164 | yes | Needed vertex chunking, normal codes, polygon field widths, and block padding to be retained. |
| `*.mtra` | 3 | yes | |
| Mascot `t*.bmp` | 6 | yes | Needed a structural `IndexedBitmap` beside the decoded `Texture`. |
| MMF / SMAF | 3 | yes | Score events are re-encoded from the decoded event list, not copied. |
| `*.m3g` | 3 | yes, in three layers | See below. |

The suite also injects defects — dropping a field, flipping a retained byte,
changing a padding value — and requires the writer's output to move, so a round
trip cannot pass on a writer that returns its input. 325 of the 616 unique
blobs are covered; the remaining 291 are PNG, MIDI, AMR, manifests, and one
extensionless blob, none of which this crate parses. `image/png` is ordinary
PNG and is unrelated to the reduced packed form embedded in `g2d` and `d`.

### M3G is proved in three layers

Zlib is not canonical: re-deflating a section produces a different, equally
valid file. Rather than pretend otherwise, the M3G round trip is split.

1. **Container.** `Section::compressed_payload` keeps the stored stream
   verbatim and `m3g::write` reproduces the file byte for byte. The declared
   section length and the Adler-32 trailer are re-derived from the emitted bytes
   and checked against the file's own values.
2. **Uncompressed section payload.** `Section::write_objects` rebuilds the
   object stream from the parsed object list; it must equal
   `Section::uncompressed_payload()` exactly. This is where object framing is
   actually proved.
3. **Object payload.** `m3g_objects::encode` rebuilds each payload from its
   decoded form and must equal the original. All 284 objects across the three
   files pass, including the `Background` and `Camera` objects the game never
   uses, whose payloads are now retained rather than discarded.

### What the round trips forced the parsers to retain

Thirty-three pieces of information were being read and thrown away: fifteen new
struct fields and two enum payloads across the existing types, plus the sixteen
bitmap header/palette/raster fields the decoded `Texture` never kept. Retaining
them is required for byte-exactness and, in the Mascot cases, is also the only
way to distinguish encodings that decode to identical values. None of them was
given a semantic name it had not earned.

- `m3g::Section::compressed_payload` — the stored (possibly deflated) bytes.
- `m3g_objects::DecodedObject::Header(Header)` and `Raw(ObjectType, Vec<u8>)` —
  previously unit/tag-only variants that lost their payloads.
- `m3g_objects::KeyframeSequence::bias` / `scale` — read for the quantised
  keyframe encodings and then dropped. Every corpus sequence uses the
  uncompressed float encoding, so encodings 1 and 2 remain unproved.
- `mascot::Model::vertex_chunks` — the format-2 vertex stream is a series of
  runs of 1 to 64 vertices, each with its own component width. The width is an
  encoder decision and is not recoverable from the decoded coordinates. The
  corpus holds 768 runs: 196 at 8 bits, 334 at 10, 210 at 13, and 28 at 16.
- `mascot::Model::normal_codes` — format-2 normals are **ambiguous** after
  decoding. The `x == 64` escape selects one of six axis normals, but
  `[0, 0, ±4096]` is also reachable through the ordinary projected path, and a
  projected normal with `z == 0` still carries a sign bit the decoded vector
  cannot express. Of the 9,990 corpus normals, 6,946 use the axis escape and
  3,044 are projected; 198 of the projected ones decode to `z == 0`, and 32 of
  those set the negative-Z bit. Those 32 are the concrete cases that would come
  back out wrong without the retained code.
- `mascot::Model::colored_polygon_bits` / `textured_polygon_bits` — the
  per-block material/index/UV/colour field widths from the block header.
- `mascot::Model::colored_palette` and `ColoredPolygon::color_index` — the
  colour table and the index each polygon resolved through.
- `mascot::Model::vertex_padding` / `normal_padding` / `polygon_padding` — the
  bits left unread in the final byte of each packed block. All three are zero in
  all 164 models, but that is now read back from the file rather than assumed.
- `mascot::IndexedBitmap` — a new structural view beside the decoded `Texture`,
  holding the file header, DIB header, palette, index plane, and trailer.
- `smaf::ContentsInfo::offset` — so chunks are restored to their file order
  rather than to the parser's `contents`/`tracks`/`unknown` grouping.
- `smaf::EventKind::ControlChange::compact_selector` and the same field on
  `PitchBend` — Handy Phone Standard has both a two-byte control form and
  one-byte compact tables for modulation, pitch bend, and expression. Several
  encodings decode to the same semantic event, so the raw form has to be kept.

### Newly documented format details

- **Mascot BMP atlases carry two trailing bytes.** All six atlases are Windows
  V3 (`dib_size == 40`), bottom-up, 8-bit indexed, with the raster starting
  immediately after the palette (no gap) and exactly two bytes following the
  raster. `colors_used` is 0, 129, or 138 — the truncated palettes are real, not
  a decoder artifact.
- **The corpus uses only one MBAC vertex/normal encoding.** All 164 models are
  `vertex_format == 2` and `normal_format == 2`; formats 1 (raw `i16`) and 0
  (absent normals) have writers but no corpus witness.
- **M3G keyframe, vertex-array, and strip encodings are narrow.** Every
  keyframe sequence uses encoding 0, every vertex array is
  `(component_size 2, encoding 0)`, and triangle strips use only the explicit
  byte (129) and short (130) index forms. The implicit-run forms 0-2 and the
  delta vertex encoding are implemented but unwitnessed.
- **Both M3G section compression schemes occur** in the same three files, so
  the uncompressed and zlib paths are both exercised.
- **SMAF durations never use the ambiguous two-byte form.** The parser ORs the
  whole second byte into the value rather than masking it to seven bits, so a
  file whose second byte had the high bit set would decode to a value the writer
  cannot re-encode. Zero corpus durations do this, and the writer emits the
  canonical `(value >> 7) - 1` / `value & 0x7f` pair.
- **SMAF expression is stored in its compact one-byte form.** The corpus uses
  event nibble 3 selectors 0/1/2/7 (program, bank, octave shift, volume) and
  event nibble 0 selectors 2-0xd (expression). The compact modulation and pitch
  bend tables are never used.
- **The level section-link flag is always 0 or 1.** `l0`-`l16` reduce it to a
  boolean on read, which would lose any other non-zero value; the record-A index
  flag is safe because its byte is kept as `signed_7`. A byte-exact round trip
  over all 34 levels shows no file stores a link flag other than 0 or 1.

### One recorded limitation

An MBAC model containing **both** colored and textured polygons would not round
trip. The reader does not realign its bit cache between the two blocks, so the
textured block's four header bytes are read at byte granularity while up to
seven bits of the colored block are still cached; the header would therefore
land mid-stream. No corpus model has colored polygons — all 164 have
`color_count == 0` and an empty colored-polygon list — so the boundary is
unverified either way, and `write_model` emits the aligned layout. The parser is
left exactly as it was rather than "fixed" on a guess.

Parsers live in the Rust `stalker-formats` crate. Each parser should:

- reject truncated and inconsistent input without panicking;
- preserve unknown fields;
- expose byte offsets for reverse-engineering notes;
- have fixtures selected by SHA-256 from the catalog;
- re-encode byte-exactly over every matching unique blob, and keep whatever
  structural field that requires — retaining an unknown field is correct,
  inventing a semantic name for it is not.

Do not guess field meanings in public APIs. Temporary structural names such as
`field_04` are preferable until cross-build evidence establishes semantics.

`stalker-extract` reconstructs the PNGs from `g2d` or `d` and exports the
glyph-index string table from `d` for localization analysis. Glyphs 0-77 and
the space/line-break controls are decoded; unmapped localized glyphs are kept as
`{NN}` placeholders.

Generated language references live under `_reference/localization/`. Each has
395 indexed strings plus the reconstructed bitmap fonts and glyph rectangles.

## Generated font faces

The game draws text from a bitmap face inside the `d` data pack: a 1-bit atlas
plus per-cell `glyph_x`/`glyph_y`/`glyph_width`, one `height`, and a
`fallback_width`. Two faces ship per pack (0 highlight, 1 regular) sharing one
cell table. Which character a cell draws is a property of the *language*, not
the device: `stalker_formats::text` carries the Russian page, the Czech page and
their readings, and the Russian and English builds ship a byte-identical atlas
because the Cyrillic letters reuse the Latin-shaped cells.

Runtime-authored chrome text lives in each language's `language.toml`, beside
the pack provenance rather than in host code. `[settings]` owns the visible
Sound, Aim Assist, Fullscreen, and Language labels plus the dormant Vibra label
retained for possible touch controls; `[help]` owns semantic descriptions for the shared
PC binding rows. Help keys themselves remain one language-independent table and
are drawn with face 0, while descriptions are encoded through the active
language's page and drawn with face 1. Generated faces include both manifest
sections in their character set as well as the legacy catalog.

No recovered atlas can spell Belarusian, Ukrainian or Polish. Rather than patch
cells onto a recovered face, the project cuts a **complete face per language**
(`crates/stalker-formats/src/font_build.rs`, driven by
`crates/stalker-content/src/fonts.rs`), generated from `_originals` at export
time into the play bundle and never committed — the pixels are recovered
artwork and this repository keeps recovered assets out of Git.

Two rules make the result faithful:

- **Marks are lifted at their donor's offset.** Each accent is the difference
  between a recovered glyph and its own base — the acute is `á` minus `a`, the
  breve `й` minus `и`, the diaeresis `ё` minus `е` — and is drawn where the
  donor draws it. Re-centring a mark on its bounding box is a documented
  regression: the recovered acute deliberately sits right of centre (columns
  2–3 in both the 4-wide lowercase and 5-wide uppercase cells), and centring it
  moved it to 1–2, breaking every accent against its recovered neighbours. A
  test pins the offsets.
- **The basic page keeps its indices.** Cells 0–77 stay whole and in place,
  because the drawing code indexes them raw: `drawUnsignedInteger` uses digit
  values as cell numbers and the decimal-point run hard-codes cell 63. Above
  77 the cut reindexes freely, and the text table is remapped through readings.

A face carries exactly its own language's characters, taken from that
language's catalog. The alphabets genuinely differ: Belarusian uses `Ў` and
never `Є Ї Ґ`, Ukrainian uses `є Ї ї ґ` and never `Ў`, and Polish uses
`Ą Ł Ś Ź Ż Ó` in capitals while `Ć Ę Ń` appear nowhere in its text.

Nineteen letterforms are new artwork — `Ў ў` for Belarusian, `є Ї ї ґ` for
Ukrainian, and thirteen for Polish. `І і` and `Ó ó` are not: they are recovered
pixels reached by remap or copied from the Czech atlas, and are reported as
recovered. The safety property is that the three recovered languages are
untouched, and it is proven rather than asserted: for `ru`, `en` and `cz`, both
faces, all 395 slots, the generated face's rasterized output is compared byte
for byte against the recovered face, after first asserting the two atlases
differ so the comparison cannot pass vacuously.

`RecoveredLocale` (provenance: three languages with surviving text) and
`FontLocale` (runtime: six faces) are deliberately separate. Generated packs
carry an empty sprite table by design — they exist to draw text.
