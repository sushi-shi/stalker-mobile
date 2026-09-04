# Resource encyclopedia

## Purpose

Build a static, searchable website that acts as a Wikipedia-style encyclopedia
for every surviving build, map, model, texture, sound, string table, and custom
resource in the catalog. Every page should retain provenance: archive, internal
path, content hash, language/device lineage, and identical occurrences.

## Implemented architecture

The canonical input remains `_reference/resources.sqlite3`, rebuilt from the
immutable distributions under `_originals/`. A deterministic exporter should
produce web-safe manifests and derived previews; the website must not query the
SQLite database or unpack original archives in a browser.

Rust is the shared implementation layer:

- `stalker-formats` parses the custom formats for native tools and WASM;
- `stalker-scene` converts parsed Z1, animated M3G, and skeletal Mascot resources into a documented, serializable
  `SceneV1` representation;
- native exporters generate thumbnails, searchable metadata, and fallback
  images;
- `stalker-render` provides deterministic CPU scene snapshots for GPU-independent
  regression tests and static fallbacks;
- `stalker-web` renders Z1, animated M3G, and skeletal Mascot geometry through wgpu on WebGPU or WebGL2 and exposes
  orbit/fly camera and animation playback controls to a small Astro integration layer;
- `web/` is an Astro static application. TypeScript provides the document shell,
  search interactions, media controls, and WASM bootstrapping, but does not
  independently parse custom game formats.

The native exporter supports two explicit profiles: `full` for local research,
including source blobs and derived media, and `safe` for metadata/provenance
only. Both emit `catalog-v1.json` and one JSON document per resource. Generated
outputs under `web/_public/` and `web/_dist/` are ignored and reproducible.

## Information architecture and presentation

The default site is a reference work, not an exhibition. Its archive, build,
format, resource, and about pages follow a restrained encyclopedia model:
light document surfaces, serif article headings, compact tables and indexes,
plain links, static illustrations, and minimal client-side behavior. The visual
hierarchy should come from typography and rules rather than gradients, cards,
animation, or cinematic hero sections.

The site also serves the playable game at `/play/`: the WASM engine over the
exported play tree that `just site-build` bakes (`just site-data-play` bakes
it alone), with locally saved games and save import/export.

Museum routes are the deliberate exception. They use a separate dark display
surface and may initialize the Rust/WASM viewer, texture controls, animation
timeline, camera controls, or audio playback when the artifact requires them.
Even there, the shell and controls should remain flat, quiet, and functional;
the artifact supplies the motion. Do not introduce ambient page animation.

The free-camera museum defaults to two-sided inspection in one depth-tested
pass. Front- and back-facing triangles use the same `Depth32Float` buffer, so
the nearest surface wins regardless of submission order. This keeps open shells
visible from arbitrary museum cameras without the old stencil gap-fill's rear
surface contamination or a culling workaround that discarded half the model.
The `back faces` toolbar control switches between this inspection preference
and recovered game culling. SceneV1 data, native reference snapshots, and parser
semantics always retain the original culling flags. The fragment cutoff also
allows half an 8-bit UNORM step of sampling tolerance: fully opaque indexed
textures pass an encoded 255 threshold, while encoded 254 still does not.

The GPU camera uses a bounds-relative near/far clip range. A fixed `0.01` near
plane paired with a far plane hundreds of radii away exhausted 24-bit depth
precision for integer-scale Mascot models and produced Z-fighting stripes in
Z1 views. Standalone and assembled Mascot scenes use their native Z-up camera
basis and normalized 180-degree Z presentation rotation; M3G/Z1 remain Y-up.
Texture/build variant switches serialize the current orbit/fly transform
through the reload. Same-kind resources with the same case-folded filename are
one version family with a retained dropdown plus previous/next-set links; the
links are disabled when no alternate hash exists. Selectors remain visible with their
actual texture dimensions.

The museum also has a global build lens. `all builds · complete dump` exposes
the complete deduplicated collection. Choosing one of the 46 archives filters
the museum index, makes ordinary previous/next traverse only artifacts present
in that archive, and selects the same-name model hash and texture set belonging
to it. Standalone exhibits expose model payload and texture atlas as one
model/material selector; same-payload atlas changes stay resident while a
different payload preserves the inspection camera through navigation.

The index groups all recovered level resources under **Built maps**, ordered
naturally by name, each with a whole-level render of the scene the viewer
opens. Returning from an exhibit restores the same resource card and
its viewport offset; this semantic anchor is stable where a raw `scrollY` is
not. Level 3D views start at the recovered initial player viewpoint in Fly mode.
The first canvas click captures the pointer for unbounded look, LMB/RMB move
forward/backward at 0.4 scene radii per second, W/S remains faster at 1.5, and
Escape releases capture and returns to Orbit. Exact level-build changes retain
the serialized camera instead of reframing the room.

Every resource index and generated catalog uses one canonical ordering:
case-insensitive resource media type first, then the canonical filename
compared naturally — digit runs compare by numeric value, so `l2` precedes
`l10` — then exact filename and SHA-256 as stable tie-breakers. The canonical
filename itself is still the *lexicographically* first basename among all
occurrences, and deliberately so: that name is payload identity, not
presentation. Ordering it naturally would rename payloads shipped as
`i2.png` in one build and `i10.png` in another, and regroup their version
families. The
Rust exporter is authoritative for generated JSON, while the frontend repeats
the comparator when loading a catalog so older or externally supplied catalogs
receive the same presentation order.

## Current coverage

| Content | Website handling |
|---|---|
| PNG | Static encyclopedia illustration; museum display centers the image and chooses the largest power-of-two zoom from 100–1600% that fits, with manual zoom, interpolation, and checkerboard controls |
| BMP | Rust conversion to PNG; Mascot indexed atlases retain palette-index-zero transparency |
| G2D / `d` fonts | Rust reconstruction to PNG galleries |
| AMR / MIDI | Native preprocessing to Ogg Opus and MP3; HTML audio playback |
| Z1 | Rust conversion, native fallback snapshots, and textured interactive Rust/WASM viewing with build-specific texture-set selection |
| MMF / SMAF | Rust CRC/chunk/event analysis, labeled approximate MIDI transcription, synthesized Ogg/MP3 playback, and original/MIDI downloads; faithful Yamaha MA synthesis remains pending |
| M3G | Typed Rust geometry/light/animation decoding; static `ForestDecors` and animated `pers` have native snapshots and interactive Rust/WASM views, while meshless `Lights` exports a ten-light SceneV1 used by rooms |
| Mascot | All 164 unique MBAC models convert to SceneV1 with exact same-build BMP atlas binding; 16 model variants pair with the three MTRA tables and play skeletal/pattern animation natively and in WASM |
| Levels/maps | Semantic LevelMapV1 conversion with a 34-item Built maps museum group and whole-level render previews, build-aware object links, complete exact-build partitioned Rust/WASM scenes with correctly scaled/placed textured models, live M3G/Mascot animation, camera-facing sprites, recovered lights and characters, reload-free portals, recovered player-start Fly camera, pointer-lock navigation, and camera-preserving build switches; collision and gameplay visibility remain pending |

The verified full build contains 46 builds, 616 resources, 4,303 occurrences,
and 1,268 static pages. Of the unique resources, 599 have rendered or playable
output, `Lights.m3g` has typed SceneV1 data but no geometry and so is catalogued
without an exhibit, and 16 remain metadata-only. All 63 Z1 meshes, 164 MBAC models, `ForestDecors.m3g`, and
animated `pers.m3g` render interactively. The exporter records 127 Z1 texture
sets, 164 Mascot sets, and three sets for each geometry M3G so shared models use
the correct device-specific textures. It also records 136 level object-resource
sets: six build variants for each M3G level and two for each Mascot level. The
full profile emits 297 deterministic
320×240 native snapshots; the safe
profile emits none of these derived game images. The WASM viewer clamps its
high-DPI backing surface to the GPU's maximum texture dimension while preserving
aspect ratio. Z1 uses the Java loader's nearest texture filter, and `CULL_NONE`
meshes retain two-sided lighting; M3G retains its per-texture nearest/linear
choice.

The M3G corpus contains no skinned meshes. `pers` is 20 ordinary mesh nodes,
16 of which use decoded linear-translation and general-path SLERP orientation
channels over a 2,800 ms loop. SceneV1 preserves these channels, both renderers
evaluate them, and the museum exposes playback and timeline controls. Decoded
light tracks are retained too. Room views select M3G lights by user ID and
update orientation/translation, RGB, and intensity animation each frame.

Mascot SceneV1 stores bone ownership, bind matrices, optional MTRA keyframes,
dynamic visibility patterns, pixel-space atlas UVs, and per-polygon material
state. The WASM viewer deforms vertices and updates pattern visibility every
frame. Its play/pause and timeline controls use an explicit 30 fps preview rate
because the original game advances abstract MTRA frames at context-dependent
rates.

SceneV1 also carries decoded diffuse/ambient/emissive colors and the
material-lit versus unlit distinction. Z1 sky materials use the Java loader's
white-emissive rule; M3G scenes use their stored colors and obey the
specification's vertex-color-tracking switch instead of assigning display-only
palette colors. The room shader evaluates section ambient lights and recovered
directional/omni/spot light color, intensity, attenuation, cone, and animation.
Specular material terms and matched Java ME lighting comparisons remain
pending.

## Next milestones

1. Capture matched Java ME reference views for the deterministic Z1 poses and
   record measured renderer differences instead of silently tuning by eye.
2. Capture matched Mascot vendor-runtime poses to validate bone transforms,
   blend equations, lighting, and the chosen preview timing.
3. Add recovered collision/navigation boundaries and gameplay-controlled spawn
   visibility to the portal-aware level scene while retaining the static/
   top-down encyclopedia presentation.
4. Pursue faithful Yamaha MA/FM synthesis separately from the clearly labeled
   SMAF-to-MIDI approximation now available.
5. Add cross-device and cross-language comparison pages.

## Publication rule

The source repository is CC0 and resource-free;
the surviving archives live in the public `resources-v1` GitHub release on
`sushi-shi/stalker-mobile`
(see `REPOSITORY_STRUCTURE.md`). The safe site profile is the deployable
artifact: it must not expose source blobs, coordinates, models, textures, or
placement manifests. The full profile embeds local research assets and stays
local.
