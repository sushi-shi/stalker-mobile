# Rendering contracts and regression gates

## Why the 2026-08 Z1/MBAC regression passed

The binary parsers and textures did not regress. Deterministic Z1 CPU snapshots
continued to match while the interactive viewer showed depth bands and wrong
Mascot orientation. The repository had four structural gaps:

1. `stalker-render` and `stalker-web` duplicated camera/depth policy, but only
   the CPU path had pixel goldens. A successful WASM compile was incorrectly
   treated as enough browser-renderer validation.
2. SceneV1 did not state its vertical axis. The browser inferred it from a
   source-format string, allowing a global Y-up camera to be applied to Z-up
   Mascot geometry.
3. Faithful game rendering and museum-only inspection behavior shared a pass
   graph. A global camera or back-face change therefore affected every Z1,
   M3G, and MBAC resource at once.
4. MBAC polygons were copied unchanged from Mascot's +Z projection into the
   right-handed SceneV1 -Z camera. Both CPU and GPU renderers therefore agreed
   on the same wrong face, and no structural test compared triangle winding to
   the decoded outward normals.

The repair makes `up_axis` explicit in SceneV1, normalizes Mascot winding and
presentation rotation, uses same-pass two-sided `Depth32Float` inspection, and
applies the half-UNORM alpha-cutoff tolerance. These contract improvements do
not substitute for browser pixel tests.

## Required test layers

Rendering changes are not complete until all applicable layers pass:

1. **Format/corpus:** every source blob parses, every texture resolves, and raw
   material constants remain in their verified domains.
2. **Shared scene contract:** coordinate axis, bounds, camera clip range,
   transforms, visibility, material classification, and texture binding are
   typed and unit-tested outside a renderer.
3. **Native reference:** deterministic CPU goldens guard semantic poses and
   exact source/texture provenance. These must remain independent of museum
   inspection overrides.
4. **Browser pixel conformance:** render the same SceneV1 and camera state in
   the WASM viewer, crop the canvas, and compare it to a checked screenshot.
   Wait for the loading node to disappear and fail on console errors; a fallback
   `<img>` is not evidence that the live canvas rendered.
5. **UI state:** selectors, animation controls, faithful/inspection mode, camera
   persistence, image zoom, and centering need DOM assertions in addition to
   screenshots.

Browser goldens should run against a pinned software backend for deterministic
CI and a second smoke backend when available. WebGPU and WebGL2 are distinct
targets. Baseline metadata must record browser/backend versions, viewport,
device-pixel ratio, resource hash, texture set, camera state, animation time,
and inspection mode. Compare only the canvas/stage region so font rendering
does not churn 3D baselines.

`web/tests/browser/firefox-goldens.mjs` is the WebGL2 canary for the exact
failure class that Chromium/SwiftShader cannot currently initialize here. It
captures `Room1_00.z1` from four fixed camera angles with the pinned Nix Firefox
and geckodriver, compares the canvas against checked PNGs with 1% per-channel
fuzz and a 0.1% differing-pixel ceiling. It also captures the assembled `l0`
player-start view, checks exact initial/build-preserved camera state, and sends
trusted LMB/RMB, rightward pointer motion, and Escape input through WebDriver.
The static Playwright suite separately locks the native Lamp, IndustryBuildB1,
and Fire encyclopedia images. Run `just site-browser-firefox-test`; replace references
only with `just site-browser-firefox-update` after inspecting every new image.

The historical Room1 black stripes were not corrupt texture bytes. The indexed
PNG decoded to alpha 255, but WebGL's normalized sampling could expose that as
slightly below `1.0`; comparing it to an exact source cutoff of `1.0` discarded
otherwise opaque fragments and revealed the black canvas in bands. The shader
now permits half one 8-bit UNORM step. Z-fighting is different: near-equal
depths alternate winners as the camera moves, producing view-dependent speckle
or flicker. The four angles make both signatures large enough to exceed the
golden threshold, while structural material/depth tests still identify cause.

## Stable visual canaries

| Contract | Resource | Required views |
|---|---|---|
| Repeated Z1 texture and depth stability | `15913695…f3825` (`GrassPlot1_00.z1`) | set-0 and set-1, default and grazing camera; no black bands |
| Z1 faithful versus inspection culling | `e5298305…f81d4` (barrel) | faithful culling and same-pass two-sided depth, including underside |
| Open-shell underside | `c9a11db4…8aad` (stone) | top and bottom; visible only according to selected mode |
| Dense Z1 surfaces | `c171f9f2…526e` and `19b92844…3758` | default and rotated; no noisy interior contamination |
| Mascot axis, UV, and depth | `1175ae79…e854` (`WoodReel1_00.mbac`) | default, quarter turn, and rear; Z-up and stable front/rear ordering |
| Mascot open-building depth | `26fc4d5e…6007` (`WoodTable1_00.mbac`), `ed53c55c…aded` (`Room1_00.mbac`), `f53aa977…3c49` and `fa0dd8e6…13e4` (`SelskiyDom1_00.mbac`) | nearest surface wins under two-sided depth; faithful culling remains explicitly testable |
| Mascot handedness/front-face convention | `4894ffd0…772b` and `06847600…0c7a` (`pers_killer.mbac`) | frame 0 from front and rear in both model lineages; face only on the front and back-of-head only on the rear |
| Standalone M3G rear contrast and raw-node field | `642315ad…c06` (`pers.m3g`) | composed enemy from its authored +Z front and rear remains visibly distinct from the neutral charcoal turntable field, including the near-black backpack texels; a synthetic weapon node uses the ordinary near-black museum field instead of inheriting the character-only field; its five-choice model/material comparison lists three M3G tiers before both Mascot mesh tiers, navigates bidirectionally, and does not duplicate Previous/Next with a node control |
| Closed Z1 inspection contamination | `16660174…5244` (`Sky1_00.z1`) and `4ba85caf…702c` (`Room1_00.z1`) | explicit faithful and same-pass two-sided views; no interior sky slabs, translucency, or black stripes |
| Texture build variants | `15913695…f3825` | both resolution-labelled options; resident in-place switch makes no resource request or loading state and leaves camera state unchanged |
| Cross-format level-object versions | `98888507…aaff` (`UAZ1_00.z1`), `0584ffd3…d62d`, and `9d5e3311…be7b` (`UAZ1_00.mbac`) | placement provenance connects the Z1 and both Mascot payloads in one dropdown; Z1 is converted to the same Z-up `100 / 4096` model coordinates, family-keyed camera state is unchanged, and browser readback keeps the two variants at comparable pixel size |
| Museum build lens | the same UAZ family under `sony-ericsson-k500_en.jar` | routes to the K500 MBAC hash/set, scopes navigation to that build, and preserves camera; complete-dump mode remains available |
| Native encyclopedia preview parity | `d81060af…5feb` (`Lamp3_00.mbac`), `d598de3e…79db` (`IndustryBuildB1_00.mbac`), `e29d46ba…319c` (`Fire1_00.mbac`) | checked static pixels use two-sided museum preview; Fire is nonempty at recovered pattern frame |
| Crossed M3G effect volume | `b3c93cbe…3cd9` (`sfire1.png`), `bd45fa7a…4d99` (`sglare1.png`), `f06302cd…4896` (`sredglare1.png`) | static SceneV1 has two fixed planes at 90 degrees and no animation duration; upright CPU PNG shows the orthogonal return instead of billboarding both planes or looking down the vertical axis, and browser viewer keeps the same fixed geometry |
| M3G placed-terrain watertightness | N70 `levels/l2` (`2160ff74…dae0`) | fixed grazing camera across connected grass and clearing tiles; no clear-colour crack or texel-grid joint between separate draws, while structural tests require bit-identical shared endpoints and one world-space half-repeat grid for the separately quantized `texgr2.png` surfaces |
| M3G placed-sky depth | N70 `levels/l10`, section 7 (`b0f75e64…a437e`) | exact recovered viewpoint keeps the enclosing sky behind the distant tree curtain; skies draw first with depth testing retained and depth writes disabled, through the same shared ordering and depth policy as the CPU prerenderer |
| M3G object/character depth | N70 `levels/l4`, section 9 (`29edaf0c…d611`) | exact recovered viewpoint keeps the two bandits, cover, foreground horizontal barrel, side barrel, and room surfaces under one per-pixel depth attachment; no object-class or file-order overlay |
| Scripted third-person equipment and culling | N70 third-person levels plus the packaged Sony character port | resident player components map weapon slots 1/2/3 to AK/Groza/L85 and pistol 0 to no weapon; the two authored head halves receive the shared two-source-unit neck-seam correction while every other bone and companion weapon stays unchanged; fixed CPU walk poses and the checked live play canvas retain a closed silhouette; the live browser viewer reports back faces disabled and uses JSR-184 default `CULL_BACK`, while museum inspection remains two-sided |
| Portal-aware level scene | `b0ad2a3f…df7b3` (`l0`, Mascot set 0) | checked player-start image has spatially distinct placements; exact recovered section/viewpoint, build-preserved camera, selected-build framing in each M3G/Mascot coordinate basis, two resident partitions, portal/deep-link poses, trusted LMB/RMB movement, rightward look, and Escape release; the public level is fly-only and whole-level-only while standalone 3D exhibits are orbit-only, enforced by both DOM and WASM API assertions |
| Outside-level navigation light | N70 `levels/l5` | whole-level camera outside every room and the prerendered built-map card both see a diverse, clearly lit arrangement despite zero recovered ambient; local in-room lighting remains recovered |
| Cross-runtime level basis, residency, and speed | `l10`: `b0f75e64…a437e` (N70/M3G) and `2ef57b40…9da3` (Sony Ericsson/Mascot) | one semantic map card preloads both payloads into one viewer; one build selector includes both lineages, performs no request/loading/navigation, shares pause/scrub time, and converts the camera between bases; Mascot uses recovered `(x, -z, y) * 0.0245` placement and corresponding viewpoint yaw; both fly at 90 source level units/s despite different rendered scales |
| Small PNG inspection | a 32×32-or-smaller PNG | centered, fitted integer zoom, reset returns to fitted zoom |
| Inventory tile selection and localized captions | live N70 equipment, character, and l1 merchant player strip | every carousel cursor covers the selected item's complete eight-pixel-cell footprint (three-by-two for the pistol and quarter-turned armor); all carried-item icons share the authored player-row Y origin, armor is horizontal in carousel rows, and equipped sprites remain centered upright in their slots; the player's recovered two-pixel shift moves the complete full-height item/selector rectangle to the visible grid rather than becoming a sprite-only inset; inclusive selectors and the equipped-slot highlight close on the final in-grid line instead of painting one extra row/column; a long plain-inventory list scrolls to its tail without changing the panel's eight-pixel grid phase; caption-only Russian sprite groups are replaced with equal-height active-language text whose width is checked against each recovered band; Weight, Price, and medkit Use come from the same language record; disabled magazines/duplicate artifacts draw the regular gray Take, Fire follows that same eligibility, and sorting retains the selected occurrence, in native chrome and the browser composite |
| Surface limit | any 3D canary at 2220×1290 CSS pixels | no configure panic; aspect ratio preserved under a 2048 limit |

Use full SHA-256 values from the URLs/catalog in test code; abbreviations above
are only for reading. Add a canary whenever a user reports a visually distinct
failure mode. Do not replace an old canary with the new one.

## Architectural direction

- Keep source facts in SceneV1 (`up_axis`, material semantics, animation,
  texture identity) and viewer preferences in an explicit render-mode object.
- Move camera/projection and material classification into a renderer-neutral
  Rust contract consumed by CPU and GPU frontends.
- Keep faithful culling and museum two-sided inspection as explicit pipeline
  choices. Inspection renders both orientations in the same depth-tested pass;
  never reintroduce an order-dependent stencil/gap-fill pass or silently alter
  source material state.
- Default museum exhibits to two-sided inspection while retaining faithful
  culling as an explicit toggle. Never make that viewer preference a SceneV1
  material fact.
- Make unknown blend/cull/depth values errors or explicit `Unknown(raw)` states;
  never route them through a visual fallback by default.
- Require a small checkpoint commit before and after renderer-wide changes so a
  visual regression can be bisected. Generated blobs remain ignored, but code,
  tests, baseline metadata, and small reference screenshots are tracked.


## Fly-camera yaw canary: pointer-lock warm-up

The `rightward mouse motion turns right` assertion in
`web/tests/browser/firefox-goldens.mjs` began failing on Firefox 153. It was
**not** a renderer regression: the first synthetic `pointerMove` after pointer
lock engages reports movement relative to the *pre-lock* cursor position, so it
can carry the wrong sign whatever direction was requested. Measured directly,
that first move delivered `movementX = -25` for a requested `+40`; three
consecutive moves delivered exactly `+40` each.

The canary now discards one move and measures the next. The assertion itself is
unchanged -- still `after > before` across a genuine rightward move -- and was
verified to **fail on an injected inversion**: flipping
`app.camera.yaw += event.movement_x()` to `-=` in `stalker-web`, rebuilding the
wasm and the site, makes the gate fail; reverting makes it pass. Do not replace
this with a tolerance or a skip.

## Firefox/WebGL2 renders bit-exactly here

The `firefox-goldens.mjs` comparison budget is 1% per-channel fuzz and a 0.1%
differing-pixel ceiling, but on the pinned Firefox and geckodriver the captured
canvases are in fact **byte-identical** to the checked PNGs -- the live capture
of each of the four `Room1_00.z1` poses and of `level-l0-player-start` has the
same SHA-256 as its baseline file. `wasm-pack --release` is likewise
reproducible: the same source rebuilds to the same `stalker_web_bg.wasm` hash.

That makes a much stronger check available than the tolerance gate for changes
that are supposed to move no pixels at all. Capture the harness's actual images
by pointing `TMPDIR` at a known directory (it writes them under
`mkdtemp(tmpdir())`) and compare hashes. Use this for refactors and extractions;
the fuzz budget stays as the gate, because a driver or browser update may end
that bit-exactness without meaning a renderer regression.

## Chromium/SwiftShader adapter gap

`pnpm test:browser` currently fails 31 of 38 tests with `no WebGPU or WebGL2
adapter is available`. This is the environment gap the Firefox canary exists to
cover, not a renderer fault: every failure is an adapter-initialization error
before any pixel is produced, and the 3D baselines under
`tests/browser/snapshots/chromium-webgl2-swiftshader/` were never written. The
seven passing tests are the three native encyclopedia images, which do not use
the WASM viewer, plus the DOM-only museum UI checks.

While that holds, a renderer-wide change cannot be validated by the Playwright
matrix alone. Drive the canary resources through the working Firefox/WebGL2
WebDriver path instead, rendering each one in **both** faithful and inspection
mode and comparing hashes before and after. A useful sanity property when doing
so: across the 3D canary set the two modes must actually disagree on most views
(17 of 24 in the current corpus). If every view matches in both modes, the mode
toggle is not reaching the renderer and the comparison proves nothing.

## The two CPU rasterisers: why the split stands

There are two software rasterisers for the same JSR-184 pixel rules:

- `crates/stalker-render/src/lib.rs` -- the deterministic reference
  renderer behind `stalker-site-export` and the five checked baselines under
  `_reference/render-snapshots/`.
- `transliteration/crates/stalker-me/src/m3g/raster.rs` -- `fill_triangle`, the device
  path the *game* draws through via `stalker-linux/src/frame.rs`.

They were not merged, because they are at genuinely different levels: one
frames and shades a whole `SceneV1` with a camera, a museum lighting model,
texture sampling, perspective-correct attribute interpolation and a six-entry
blend table; the other fills one already-transformed triangle with Gouraud
ARGB and has two blend modes. Forcing a single shading path would import
encyclopedia aesthetics into the recovered handset renderer.

But the *coverage* half was genuinely duplicated, and had already drifted in
five measurable places. It now lives once, in
`transliteration/crates/stalker-me/src/m3g/coverage.rs`, which both call:

| Shared | Was it drifting? |
|---|---|
| Viewport map (NDC to pixels, `y` flipped) | No -- algebraically identical, two spellings |
| Edge function / twice signed area | No -- identical formula, two names |
| Barycentric weights | No -- identical, same evaluation order |
| Depth interpolation and comparison | No for the compare; the reference always wrote depth, the device kept write separable |
| Degenerate-triangle guard | **Yes** -- `abs() <= EPSILON` versus `== 0.0` |
| Behind-the-eye `w` guard | **Yes** -- `w <= EPSILON` plus finiteness versus bare `w <= 0.0` |
| Alpha cutoff | **Yes** -- the device tolerated half a UNORM step, the reference did not |

The dependency runs `stalker-render` -> `stalker-me`, never the reverse: the
device runtime owns the recovered JSR-184 semantics and the reference renderer
consumes them. `stalker-me` gained no dependency and its public API is
unchanged apart from additive re-exports.

What is *not* shared is expressed as named fields of `CoverageRules`, with
`DEVICE` and `REFERENCE` defined side by side so the difference is legible:

- **Seam bias.** The reference admits fragments up to `1e-5` of a barycentric
  weight outside an edge, so a still image of a closed mesh shows no background
  through triangle seams. The device is exact, so a handset fragment is owned
  once and `ALPHA_ADD` seams are not drawn twice. This is **load-bearing and
  measured**: setting the reference bias to `0.0` changes four of the five
  checked baselines (`barrel-culling` loses exactly one pixel). Do not "unify"
  it to shrink a diff.
- **Depth clip.** The reference rejects fragments outside the unit NDC range;
  `Mat4::perspective_rh` maps its frustum to `0..1`, so that is its near/far
  clip. The device leaves depth unbounded because `Graphics3D::render` clips
  first, and its own tests deliberately use NDC depths outside `0..1`.

Two guards were tightened for both, each verified byte-identical against the
checked baselines first: `w <= f32::EPSILON` with a finiteness test, and a
degenerate guard that rejects a NaN area instead of treating it as a valid
triangle. The alpha cutoff was unified onto the tolerant rule, also verified
byte-identical -- the reference's arithmetic keeps alpha exact, so the
tolerance changes nothing on this corpus while matching the recovered contract
and `stalker-gpu`'s WGSL.

### The differential gate

`crates/stalker-render/tests/differential_raster.rs` pushes the same
clip-space triangles through both rasterisers and requires byte equality. It
uses `stalker_render::camera_matrix`, exported for exactly this reason, so the
test cannot drift from the renderer's own camera.

Two restrictions keep it honest. Vertex colours are flat with channels of
exactly `0.0` or `1.0`, because colour *interpolation* is deliberately not
shared -- the device interpolates 8-bit channels affinely, the reference
interpolates floats perspective-correctly -- and both are then provably exactly
0 or 255. The gradient case is covered separately by asserting that the *set of
covered pixels* still matches exactly. Geometry stays inside the frustum, since
the depth clip legitimately differs.

A shared-kernel defect changes both sides identically, so the pixel comparison
alone cannot see it. That is what the non-vacuity floor and the unit tests in
`coverage.rs` are for. Verified by injection:

| Injected defect | Where | Caught by |
|---|---|---|
| Culling sense flipped | shared kernel | 4 coverage unit tests, 2 raster tests, `stalker-linux`, and the differential's >2000-pixel floor (552 drawn) |
| Culling sense flipped | reference only | differential, 552 pixels mismatched |
| Alpha tolerance dropped | shared kernel | `the_alpha_cutoff_tolerates_half_a_unorm_step` **and** the differential, 288 pixels mismatched |
| Depth test/write swapped | device only | `depth_write_is_separable_from_depth_test` |
| Depth tie `<` to `<=` | shared kernel | `depth_ties_do_not_overwrite` and the `barrel-culling` baseline |

The alpha row bites in the differential only because the scene carries a
triangle with vertex alpha `0.999` against a threshold of 255. The device packs
that to a byte and sees exactly `255/255`; the reference keeps `0.999` in
float. Only the half-UNORM tolerance lets both through. Keep that triangle.

### Resolved: the blending vocabulary is not one boolean

`SceneV1::blending_mode` is overloaded. Small values are Mascot vendor codes
(0 replace, 2 average, 4 add, 6 subtract); 64-67 are raw JSR-184 constants, of
which 64 is `ALPHA`, 65 is `ALPHA_ADD` and 68 (`REPLACE`) is normalised to 0.
The reference renderer always implemented both vocabularies. The device
rasteriser carried a single `additive: bool` set for *any* non-zero mode, so
five distinct equations collapsed onto one. Two of those collapses were real
defects, found by the `stalker-render` <-> `stalker-me` differential:

- **`ALPHA_ADD` (65)** is `C_dst = C_src * A_src + C_dst` -- the source is
  modulated by its own alpha before the add. Adding the unmodulated source
  made every translucent additive surface too bright: `[1, 1, 1, 0.6]` over the
  snapshot background saturated to `[255, 255, 255, 255]` where the reference
  produces `[155, 156, 155, 255]`. The `green-acid-additive` baseline is a
  mode-65 material, so this was live corpus behaviour.
- **`ALPHA` (64)** was collapsed onto `REPLACE`. `ForestDecors.m3g`'s
  billboards declare mode 64 with alpha threshold **zero**, so nothing discards
  their transparent texels -- the blend is the only thing that makes a tree a
  tree rather than a white rectangle.

`RasterState` now carries a `BlendMode` enum reading the recovered code, and
both modes agree with the reference bit-for-bit. `alpha_add_agrees_and_is_not_the_vendor_add`
and `alpha_blending_agrees_and_is_not_replace` hold each one: they require the
two rasterisers to agree **and** the agreed answer to differ from the collapsed
one, so re-merging the modes fails rather than passing quietly.

The lesson is worth keeping separately from the fix. Two implementations
written from **one** reading hide a shared omission -- that is how the M3G
loader's discarded vertex-buffer reference survived every gate. Two written
**independently** from the same specification disagree, and the disagreement is
the signal. That is why these two rasterisers stay separate with a differential
between them rather than being merged.

## Two runtimes, one keystroke script: the Java ME frame suite

`just java-me-frames` drives the **same** route files into FreeJ2ME-Plus and into
`stalker-linux`, captures one frame per labelled `shot` on each side, and
compares them layer by layer. The routes are `tools/transliteration/java-me/routes/*.txt`, read
by three consumers -- `tools/transliteration/java-me/HeadlessCapture.java`,
`stalker-linux --script`, and `tools/transliteration/compare_java_me_frames.py`. Each takes the
`key=value` tokens it needs and ignores the rest, so there is one file per route
rather than one per consumer, and the two runtimes provably receive the same
keystrokes in the same order.

Feeding both the same keystrokes is better than seeding a save into both because
it exercises input routing as well as rendering; the save path is separately
byte-exact under the `save-round-trip` oracle scenario.

**An emulator is a second opinion, not the handset.** The JAR ships 35 `.class`
files and zero `javax`, so MIDP/LCDUI/RMS/MMAPI/JSR-184 can only ever be
reimplemented. Agreement means two independent reimplementations of the same
original bytecode reached the same pixels; disagreement means at least one is
wrong, and the emulator is not automatically the one that is right.

### The tolerance model is per layer, and 3D is never compared exactly

FreeJ2ME-Plus implements **no lighting at all**: `Graphics3D` collects `Light`
objects and never uses them, the fragment colour is the sampled texel, and there
are no normals and no `Material` term anywhere in its raster path. This port
implements all of them, recovered from the original bytecode.

- **2D is compared exactly.** Screens, menus, HUD and text are pure LCDUI on
  both sides, so any difference is a real defect and `differing_pixels = 0` is
  the only clean state.
- **3D is compared structurally.** An exact 3D comparison would have exactly one
  green state -- the one where our lighting has been deleted -- so it uses only
  quantities a correctly *lit* renderer preserves and a wrongly *shaped* one
  does not.

Also missing from the emulator, and therefore never a finding against us:
`Sprite3D` (logged "Not Implemented", drawn as nothing), perspective-correct
texturing, fog, `PolygonMode` shading, and vertex-colour blending.

### How the 3D structural comparison works

1. **The emulator frame is a texel map.** A pixel that is exactly one texture's
   texel and no other texture's is direct evidence that the scene sampled that
   texture there -- no inference and no tolerance. On the `/l0` player start
   that labels 71.3% of the frame.
2. **The port frame is attributed by direction.** Each port pixel is assigned to
   the candidate texture holding the nearest colour under an *angular* distance
   in RGB. Diffuse/ambient shading with a white or grey light multiplies a texel
   by a scalar, sliding a colour along its own ray without changing its
   direction, so attribution is invariant under exactly the term the emulator
   omits. It is not invariant under geometry. The emulator's missing perspective
   correction distorts texture *within* a triangle but cannot change which
   texture that triangle binds, so it does not move attribution either.
3. **Candidates are derived per frame** from the emulator's own exact-membership
   evidence. The archive holds 23 world textures whose palettes overlap heavily
   -- two 128-colour object atlases span most of the gamut -- so attributing
   against all of them leaves almost every pixel ambiguous and the test vacuous.
   The frame's clear colour joins as a one-colour pseudo-texture, so silhouette
   and coverage differences surface through the same mechanism.
4. **Two agreements are reported.** `attribution_agreement` over every labelled
   pixel is coarse; `boundary_agreement`, restricted to labelled pixels within
   two pixels of a *different* label, is the sensitive one.

The controls that justify the model, measured on the real `/l0` player-start
frame (26,097 labelled pixels, 882 boundary pixels):

| control | attribution | boundary |
|---|---|---|
| the emulator against itself | 1.000 | 1.000 |
| uniformly scaled to 55% brightness (the lighting the emulator lacks) | 0.978 | 0.991 |
| translated by 1 pixel | 0.986 | 0.915 |
| translated by 2 pixels | 0.975 | 0.870 |
| translated by 3 pixels | 0.966 | 0.870 |

A correctly lit but wrongly shaped renderer fails; a correctly shaped but lit one
does not. **Deleting our lighting cannot turn a red run green** -- it moves the
port's frame towards the darkened control, which the metric already treats as a
pass, while leaving every boundary exactly where it was.

Two verdicts exist so that a failure is attributed to the right side.
`no-reference` is a frame where the *emulator* has nothing attributable, which on
this corpus means it stopped rendering the world; blaming the port for that would
be backwards. A flat port frame against a textured reference is still a failure.

### The capture matrix, and what it could not reach

Eight routes, 46 labels. `compared` 37, `port-unreachable` 5, `unstable` 2,
`no-reference` 2. Nine 2D labels are **byte-identical** between the two
runtimes: the main menu and its whole six-row carousel including both wrap
directions.

States that could not be reached, with the reason:

- **The port's boot path and the opening narrative.** `Session::open` installs
  `MainMenu` directly, and activating NEW GAME leaves the port's router parked on
  `LoadingScreen`. Five labels (splash, sound prompt, three narrative pages) are
  declared `port=unreachable`; the world routes carry
  `#! port-skip-to-gameplay`, which enters through `Application.resumeGameplay`
  -- the only route the device itself has into gameplay -- and drops the
  emulator's preamble so it is not replayed into a live gameplay screen.
- **Intermediate camera poses.** `handleGameplayInput` calls `World.rotateAim*`
  once per *rendered frame* while a key is held, so a held key turns by an amount
  that depends on the frame rate: the emulator runs unlocked at ~330 fps and the
  port advances one frame per script step. Saturating against
  `clampAimYaw`/`clampAimPitch` would make a pose comparable, but on `/l0` it
  never gets there -- `World.acquireEnemyAim` sets `aimSnapActive` as soon as an
  enemy enters the aim bounds and every later `rotateAim*` returns immediately.
  Measured: on the emulator the first long LEFT hold locks the aim, and holding
  RIGHT or UP afterwards produces a byte-identical frame.
- **Movement between viewpoints and any second level.** There is no free
  movement; `tryEnterAdjacentLevel` is reached by FIRE over a usable connection
  or by NUM0. FIRE does fire the transition -- and FreeJ2ME-Plus then renders no
  world at all, replacing the 3D half with the flat clear colour under a live
  HUD, with nothing logged. NUM0 moves nothing from the player start. So only
  `/l0` section 0 viewpoint 0 is covered, out of 34 level blobs, 182 sections and
  338 viewpoints.
- **The weapon soft key.** `togglePistolAndLongGun` produces the same
  stopped-rendering signature in the emulator, so `06-world-weapon` documents it
  instead of capturing it.
- **The world map.** `GameState.mapAvailable` is false on a new game, so the MAP
  row is captured and not entered.
- **Audio and vibration.** Captured with `Mobile.sound = false`; there is no
  audio device in this sandbox.

### Flakiness is detected, not averaged away

Both sides are captured twice and every label must be byte-identical across
passes. The port is deterministic by construction and was so across every label.
The emulator, which runs unlocked on wall time, produced exactly two unstable
labels out of 46 -- `settings-vibration-toggled` and `interact-after-num0`, both
sampled while `ListMenuScreen`'s selection-cursor animation was mid-phase. An
unstable label gets its own verdict and is not compared; a label that *becomes*
unstable fails the ratchet's verdict check rather than being quietly averaged in.

### The ratchet, and why it fails on improvement too

`tools/transliteration/java-me/agreement.toml` records what each label currently achieves. Given
fixed captures both metrics are deterministic, and a label that stops reproducing
becomes `unstable` before it is ever compared, so the bands are deliberately
narrow: 0.002 below a recorded 3D agreement and 0.005 above it. A run fails on
regression **and** on unrecorded improvement, so a number can only move by
someone looking at the diff image and running `just java-me-frames-update`. Do
not raise a recorded number to make a change pass.

Every mismatch writes a four-panel diff under `_reference/java-me-captures/diff/`:
emulator, port, amplified difference, and the attribution map with disagreeing
pixels in magenta. A number alone is not reviewable.

### Verified by injection

Injecting a two-degree yaw error into `world_camera::view_projection` --
`Graphics3D::projection_matrix(&projection).multiply(&injected).multiply(&view)`
-- rebuilding, and re-capturing the port failed four of the five comparable 3D
labels:

| label | attribution | boundary |
|---|---|---|
| `world-player-start` | 0.826 -> 0.831 | 0.417 -> 0.401 |
| `world-aim-acquired` | 0.803 -> 0.811 | 0.546 -> 0.551 |
| `world-aim-locked-against-right` | 0.817 -> 0.808 | 0.499 -> 0.493 |
| `interact-connection-in-range` | 0.826 -> 0.831 | 0.417 -> 0.401 |

`world-aim-locked-against-up` did not move, because the two runtimes are already
looking in different directions there (0.002/0.032) and it has no discriminating
power left. Reverting the injection returns the run to green. Note that
`attribution_agreement` moved **up** on three of the four: a coarse regional
agreement is not a monotone quality score, which is why the two-sided ratchet and
the boundary metric both exist.

### What a green run establishes, and what it does not

**It does establish** that, for every label in the matrix, this port and a second
independent reimplementation of MIDP/LCDUI/JSR-184 driven by the *same*
keystrokes over the *same* original bytecode produce frames that agree exactly
where they are both drawing 2D, and agree structurally -- silhouette, coverage,
depth ordering, and which texture each region samples -- where one of them is
lit and the other is not, to the precision recorded in the ratchet. It also
establishes that both runtimes are reproducible run to run.

**It does not establish** that either matches the handset. It says nothing about
lighting, materials, specular response, vertex colour, fog, perspective-correct
texturing or `Sprite3D`, because the emulator implements none of them. It says
nothing about audio. It covers one build, one level, one section and one
viewpoint out of 338, and it compares one 176x208 canvas. And a *recorded*
agreement below 1.0 is a known disagreement, not a pass: the ratchet's job is to
stop it moving without review, not to declare it acceptable. Settling any of
these needs a real handset or a vendor JSR-184 runtime.

### The 2026-08-04 re-record: sprites the emulator cannot draw

The 3D labels' recorded agreements moved **down** (the start pose's
attribution from 0.691 to 0.627, its boundary from 0.497 to 0.489) and were
re-recorded after reviewing every diff. Two changes moved the pixels, in
opposite fidelity directions relative to the emulator:

- The port now draws scaled `Sprite3D` -- the whole-tree billboards, the
  animated fires, the combat sprites. FreeJ2ME-Plus at the pinned commit does
  not implement `Sprite3D` at all (`Graphics3D.render` logs
  `Sprite3D Not Implemented!`), so every billboard-covered region is a
  *structural* divergence from a reference that cannot draw it. The port's
  sizing follows the JSR-184 centred-unit-rectangle contract, the same
  semantics `stalker-scene`'s reviewed museum sprites use.
- The port now evaluates `Object3D.animate`, and the emulator does too: the
  `/l0` corpses lie at the 2000 ms frame on both sides, where the port
  previously drew bind-pose figures. Those regions moved *toward* the
  reference.

Three labels that were `port-unreachable` became comparable in the same
re-record (42 of 52 labels now compare); the section-1 yaw-bound labels remain
unreachable. The sprite regions cannot be settled against this emulator; they
are exactly the "needs a real handset or a vendor JSR-184 runtime" class, and
the state oracle's `enemy-combat-frames` scenario carries the behavioral
coverage instead.

## The emulator was drawing every world from the origin

Everything above this heading was measured against a FreeJ2ME-Plus that could not
move its camera. Three separate symptoms were recorded against the suite -- no
world at all after a level transition, no world at all after the weapon soft key,
and a 3D half that was byte-identical across every world pose in a route -- and
two of them are one defect, in the emulator, which is not a rendering defect at
all. The bullets in "The capture matrix, and what it could not reach" and the
`same-as` reasoning above are superseded by this section; they are left in place
because how a wrong conclusion was reached is worth keeping.

`Node.getTransformTo(target, transform)` accumulates each node's node-to-parent
transform up the tree. Upstream accumulated `getTransform()`, which returns
**only** the `matrix` component -- the one `setTransform()` writes. This game
poses every node with `setTranslation()` / `setOrientation()`, which leave
`matrix` at identity and live in the separate translate/rotate components, and
JSR-184 defines the node-to-parent transform as the composite `C = T * R * S * M`.
`Graphics3D.render(Node, Transform)` already used `getCompositeTransform()` for
its child walk, so *meshes* were placed correctly; only `getTransformTo`
disagreed, and `Graphics3D.render(World)` obtains the camera pose through exactly
that call. Instrumented on the `/l0` player start, where the game has put the
camera at `(-5, 1.6, 7)` with 18 degrees of yaw:

    getTransformTo(camera -> world)  1.000 0 0 0 | 0 1.000 0 0 | 0 0 1.000 0 | 0 0 0 1
    camera.getCompositeTransform()   0.951 0 -0.313 -5.000 | 0 1.001 0 1.600 | ...

So the world was drawn from the origin looking down -Z, always. That explains
both real symptoms at once:

* **No world after a transition.** `/l0` section 1 sits at x = 243. The
  transition fires correctly -- the emulator walks the camera through section 0
  viewpoint 1 and loads section 1 -- and the destination geometry is then wholly
  outside an origin camera's frustum. Nothing was logged because nothing threw:
  the 37 surviving triangles simply covered no pixels, leaving the game's own
  `fillWorldBackground` clear colour under a live HUD.
* **Identical 3D across poses.** With a frozen camera no rotation can change any
  frame, which is why three poses were declared `same-as` each other and why an
  auto-aim lock was invented to explain it. There is no lock: `/l0` section 0 has
  **zero** `enemy` records -- its four person-shaped figures are `interactive`
  dialogue triggers -- so `acquireEnemyAim` never fires there, and LEFT/RIGHT/UP/
  DOWN sweep freely to `clampAimYaw`/`clampAimPitch`. The port had disagreed with
  the `same-as` claim all along.

**The weapon soft key symptom does not exist.** Measured with and without the
patch, three consecutive frames across two presses of the right soft key are
byte-identical *and textured*, and the triangle count never moves.
`togglePistolAndLongGun` on a fresh game activates
`equippedItemIdsBySlot[EquipmentSlot.RIFLE]`, which is item id 0 because the
player starts with only the Fort-12; `assignEquippedItemSlot(0)` and
`activateInventoryItem(0)` both match no case. `06-world-weapon` now pins that
with a `same-as` gate instead of documenting a defect that was never there.

The fix is `tools/transliteration/java-me/freej2me-plus-node-composite-transform.patch`: one call
site, `getTransform` to `getCompositeTransform`. Renderable triangles on the
player-start frame go from 89 to 774. The game calls `getTransformTo` itself, to
place the enemy target marker and the muzzle flash, so this is not only a camera
fix. Both local patches are now applied by name order from
`tools/transliteration/java-me/*.patch` and each is hashed into the capture manifest.

### What that did to the recorded agreements

The reference side changed, so every 3D number was re-derived. The 2D layer did
not move at all -- the same 19 labels are byte-identical and the seven with
recorded differences have exactly the same pixel counts -- which is itself
evidence that the patch touched only the camera path.

| label | attribution | boundary |
|---|---|---|
| `world-player-start` (and its four aliases in routes 05-08) | 0.826 -> 0.691 | 0.417 -> 0.497 |
| `world-aim-yaw-right-bound` (was `…-locked-against-right`) | 0.817 -> 0.814 | 0.499 -> 0.582 |
| `world-aim-yaw-left-bound` (was `world-aim-acquired`) | 0.803 -> 0.802 | 0.546 -> 0.546 |

`boundary_agreement`, the sensitive metric, rose everywhere it moved.
`attribution_agreement` fell on the player start because the frame now contains
far more of the scene: `pbandit` and `pstalker` join the derived candidate set,
and labelled boundary pixels go from 882 to 2885. A coarse regional agreement is
not a monotone quality score, which is why both are recorded.

### The residual 3D disagreement is grazing-angle texturing

The two runtimes place the road, the terrain and the standing figures at the same
screen positions -- silhouettes align -- and disagree about *colour* in the
middle-distance foliage and distant ground: the emulator is greener, the port
browner. The two new pitch-bound poses separate the causes, because they are the
two views with almost no perspective foreshortening:

* `world-aim-pitch-down-bound` -- ground at near-normal incidence. The attribution
  map is a single label with **no** disagreeing pixels; the grass patch layout is
  the same in both.
* `world-aim-pitch-up-bound` -- sky. The cloud silhouette matches almost exactly.

Both are reported `no-reference`, because a single-label frame has no boundary
pixels for the sensitive metric to measure -- an honest verdict, not a pass. What
they establish is that the disagreement grows with viewing angle, which is the
signature of the emulator's affine (non perspective-correct) texture
interpolation, already listed above as never a finding against this port. Note
also that `attribution_agreement` uses an *angular* distance and is therefore
invariant to a white or grey light only; `/l0`'s ambient is a neutral 0x959595,
but the two placed `Lights.m3g` omnis are not necessarily neutral, so part of the
hue gap is outside what the metric can adjudicate at all.

### The capture matrix now, and the port defect it exposed

Nine routes, 52 labels: `compared` 39, `port-unreachable` 11, `no-reference` 2,
`unstable` **0**. Reached: `/l0` sections 0 and 1, viewpoints 0 and 1 of two, out
of 34 level blobs, 182 sections and 338 viewpoints.

`08-world-section1` is the second place. FIRE at the player start is over a usable
sublevel connection, and on the emulator it runs
`tryEnterAdjacentLevel` -> `World.tryEnterSublevelConnection(1)`: the camera walks
to section 0 viewpoint 1 and section 1 loads at `(243, 1.6, 12)`, with the
magazine still at 12/12 because the weapon was never reached.

**The port does not follow.** Driven by the same keystrokes its ammunition falls
to 11/12 and the frame does not change -- 1205 triangles before and after, and the
only differing pixels are the ammunition digits at x 15-36, y 193-197 -- so
`handleGameplayInput`'s FIRE reached `fireWeapon`, meaning
`findNearbyUsableSublevelConnection` and `findNearbyDialogueTrigger` both returned
false. Four hundred settle frames do not help. Note the port enters gameplay
through `Application.resumeGameplay` (`#! port-skip-to-gameplay`) rather than the
level's own load path, so the defect may be in what that entry leaves unset --
`connectionInsideAimBounds` -- rather than in the scan itself. Either way the
port's own `Hud` draws the connection ring at that reticle, so it knows the
connection is there and does not act on it. Every section 1 label is declared
`port=unreachable` against that; it is a recorded port defect, not a tolerance.

Section 1 also bounds what can be captured anywhere with live enemies. Its two
enemies drive `acquireEnemyAim`, which snaps the yaw to whichever one is active,
and `Hud`'s damage arc is a 500 ms window on a wall clock the emulator runs
unlocked. An arrival view was measured **unstable in two of three capture runs**
-- 422 and 753 differing pixels, all inside the horizontal band the enemies occupy
-- and was deliberately not made a label: a shot that reproduces most of the time
is worse than no shot, because the ratchet records it stable and then fails on the
run where it flakes. Pitching to the bound first takes the enemies out of
`enemyInsideAimBounds`, which stops the snap and leaves static ground in frame;
those poses reproduce byte for byte across three independent capture runs, and
`07-world-interact` was restructured the same way. The suite now has no unstable
label at all.

### Still unreachable, and why

- **Every location except `/l0`.** Travel between the 17 level blobs is the world
  map, and `GameState.mapAvailable` is false until a `MAP_UNLOCK` item is
  activated. Reaching one means clearing content.
- **`/l0` section 0 viewpoint 1 as a resting pose.** It exists only inside
  `animateSublevelConnection`'s wall-clock walk; the runtime never stops there.
- **Anything gated on killing an enemy.** `fireWeapon`'s hit test is
  `PlatformUtil.randomInt(100) > weaponAccuracyPercent`, so how many shots a kill
  takes is not reproducible, and `tryEnterSublevelConnection` refuses to move
  while `visibleUndefeatedEnemyCount != 0`. Sitting in section 1 long enough to
  clear it also kills the player in about 70 s.
- **The dialogue screens.** Section 0 carries four `interactive` triggers, but
  FIRE resolves the sublevel connection first wherever the connection is in the
  aim bounds, and the bounds this viewpoint allows do not take it out of range
  without also losing the triggers.
- **The port's boot path and the opening narrative**, unchanged from above.

### Current matrix after live startup and transition wiring (2026-08-09)

The preceding counts and unreachable list are retained as failure history and
are superseded here. The current nine-route matrix has 52 labels: **44
compared, eight `no-reference`, zero `port-unreachable`, zero unstable**.

- `00-boot` reaches the real splash and `ENABLE_SOUND` prompt; both are
  byte-identical. The native acceptance additionally requires construction and
  the complete prompt route to retain only the empty World node: no camera,
  level-load log, world textures or Hud runtime resources may exist before NEW
  GAME.
- Routes `01` through `08` traverse both LoadingScreen paints, the recovered
  post-bootstrap 3000 ms timer, and the actual startup/menu path. The shared
  scripts allocate five native driver frames across their 6000 ms boot wait so
  the responsive host can resume Java's yield loop; the emulator continues to
  render asynchronously during the same wall-clock wait. The five world routes
  also take NEW GAME, its loading action, the cold first `loadLocation(0)` and
  the opening narrative; none uses `port-skip-to-gameplay` or a
  constructor-preloaded world.
- The six post-transition section-1 labels now execute reproducibly. They are
  `no-reference` because the ground-only emulator views contain zero usable
  material-boundary pixels, not because the port cannot reach them.
- The other two `no-reference` labels are the pitch-bound single-material
  views described above.

The live Botanist dialogue regression is presently stronger as a native
player-route framebuffer test than as a Java-ME screenshot label: it presses
FIRE on the actual `/l1` speaker, requires the DIALOGUE frame to contain
`HudRender`, verifies the full-screen dialogue fill replaced the retained world
pixels, checks every image resolved, and walks the conversation back to
PLAYING. This specifically prevents a generated-but-never-composited HUD from
being called visible.

Native lifecycle coverage also treats framebuffer retention as a presentation
contract. The Session acceptance suspends after a real gameplay paint,
advances the virtual wall clock by 250 ms, and requires both simulation time
and every framebuffer pixel to remain unchanged. This guard is before
`GameState.update`, matching `GameplayScreen.updateAndRenderFrame`; a check only
around the final blit would allow invisible gameplay to advance under a
correctly retained image. A separate production-system test sends real Bevy
suspend and occlusion/reveal messages, including a direction key in the same
suspend update, and proves that hidden input is not re-latched. Ordinary
keyboard-focus changes intentionally do not stand in for visibility.

### Two upstream FreeJ2ME-Plus bugs found and deliberately not patched

Neither stops this bytecode running, so neither is in `tools/transliteration/java-me/*.patch`.
Both are worth reporting upstream.

- `Transformable.getMatrix(float[])` does `System.arraycopy(this.matrix, ...)`
  where `this.matrix` is a `Transform`, not a `float[]`; it throws
  `ArrayStoreException` on any call. Only `Node.computeAlignmentRotation` reaches
  it, and this game never aligns a node.
- `World.setActiveCamera` calls `removeReference(this.camera)` twice, where the
  second is plainly meant to be `addReference`, so an active camera is never in
  its world's reference list. Only `getReferences` consumers see it, and the one
  here (`Graphics3D.positionLights`) is looking for lights.
- `Transform.invert()` computes `determinant = 1.0f / det` and then tests
  `determinant == 0`, so a singular matrix yields infinities and NaNs instead of
  the `ArithmeticException` JSR-184 requires.

## Whole-level scope: one sky, one background, chosen deliberately

The game never has to decide which sky to draw. `World.loadSublevelRuntime`
builds one sublevel at a time — `instantiateSublevelRuntime(currentSublevelId)`
creates that section's scenery, enemies, interactives and props, and
`releaseCurrentSublevelRuntime()` tears the previous one down at a connection,
retaining only the model resources whose object ids recur so they need not
reload. So the loaded world holds one section, with one sky and one background.

The museum's whole-level scope holds every section of a level resident at once,
which is the archival view the project wants and is not something the game can
do. That forces two rules it never needed.

The public web museum now exposes only that whole-level scope and only its fly
camera. Standalone 3D exhibits expose only orbit. These are Rust-owned viewer
invariants, not merely hidden buttons: stale serialized camera modes are
normalized, direct attempts to select the removed mode/scope are rejected, and
reframing preserves the exhibit's required camera mode. Section scope remains
available inside the shared renderer for gameplay, native probes, and
differential tests; it is no longer a public museum state.

**Sky.** Level scope draws the sky of the section whose recovered bounds contain
the camera, and no sky at all from outside every section. The section the eye is
in is
the recovered stand-in for "the loaded sublevel". Outside every section is a
vantage the fixed cameras never had, and a section-enclosing sky box there would
hide the arrangement a visitor flew out to see. Overlapping sections resolve to the
tightest one containing the eye, ties broken by slot, so a frame is never
dependent on iteration order (`stalker_gpu::sky_section_slot`).
`set_sky_visible(false)` remains the explicit override.

**Background.** `World.configureSublevelEnvironment` installs a `Background`
with `setColorClearEnable(false)` and keeps `SECTION_BACKGROUND_COLOR` in
`World.backgroundColor`, which `World.fillWorldBackground` paints across the
viewport through LCDUI before the 3D pass. A clear to that colour *is* that
fill, so it applies in either scope. Whole-level scope can only paint one
colour, and what makes that well defined is a corpus fact rather than an
assumption: no level gives its sections different background colours.
`crates/stalker-present/tests/level_background.rs` reads that from the archive
and fails on a one-bit perturbation.

A gate here was found asserting nothing. A native test claimed level scope draws
the neighbouring sections a section frame culls; with the sky hidden in both scopes
the two captures differed by 0 of 585,728 bytes, because nothing beyond `l0s0`
reached that frustum. It was a sky-visibility assertion wearing a
neighbouring-section name, and it is replaced by both halves of what actually
holds: inside a section the two scopes agree, and from outside them they differ.

## Foliage is a cutout, and the class decides the depth write

The recovered foliage is `ALPHA`-blended (`CompositingMode.blending == 64`),
which the museum first drew with depth writes off and a per-draw back-to-front
sort. Both halves of that were wrong for this content, in opposite directions,
and each produced a defect a player found by eye.

With depth writes **on** and no discard, the empty space between the branches
stamped depth and erased the ground meshes drawn after it. With depth writes
**off**, ordering became everything — and a draw is a whole cluster of trees,
so the sort could order clusters against each other while doing nothing about
the trees inside one. Flying behind `l0s0`'s trees and looking back showed the
furthest trees painted over the nearest, and only some of them: exactly the
signature of per-draw sorting over intersecting geometry.

The resolution is a third class. An `ALPHA` material whose bound texture has
strictly binary alpha discards at `1/255`, writes depth, and leaves the sorted
tail. That is exact rather than a compromise: under `src·α + dst·(1−α)` a texel
with `α = 0` contributes nothing, so discarding it cannot change a pixel's
colour, and with no partial alpha every surviving texel is fully opaque. Both
defects disappear together and draw order stops mattering.

What makes the class safe is measurement, not the name of a file. Across all 46
archives the only `ALPHA` textures are `texforest1.png` and `textree1..3.png`,
every one binary; the only partial-alpha images anywhere are two LCDUI overlays
no material binds. A test re-reads that from the corpus and fails if a payload
ever binds a partial-alpha texture under a cutout, because there the discard
would change pixels.

Two traps this uncovered. A material's own blending mode is not the whole
population: a level record's `render_mode` builds an `ALPHA` material for every
placed `Sprite3D`, so `l0s0`'s five tree billboards are cutouts that a
model-only reading never sees. And an assertion that reversed draw submission
order measured nothing at all — the transparency order re-sorts, erasing the
submitted order before it reaches the encoder.

The strict transliteration still composites the way the device did. That
divergence is deliberate and pinned by
`the_museum_reference_cuts_out_where_the_recovered_device_composites`, rather
than left to be discovered as a difference in pixels.

## Inspection speed is a control, not a rate change

Museum exhibits expose a playback-speed control (`?speed=`, wired the same way
for 3D exhibits and for animated sprite sheets). It scales the clock the
exhibit feeds its animation, so a visitor can slow a cycle down to look at it.
The recovered rates remain the default and are what every gate asserts: enemy
stance windows ramp over `ENEMY_MOVEMENT_CYCLE_MILLIS` = 2000, fire sprites run
200 ms per frame on a 1000 ms loop, and exactly one light per section animates,
selected by the recovered `simulationTimeMillis & 1000` bit mask rather than a
modulo. A speed control must never be allowed to become the place where a wrong
rate hides; the exhibits ship at 1.0 and the tests read the recovered numbers.
