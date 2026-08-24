# Rendering contracts

Recovered rendering facts every renderer change must honor. See also
docs/RENDERING_TESTS.md for the evidence workflow.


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
- Transparency resolves in three classes, not two, and the class decides both
  the depth write and the sort position so the two can never drift apart.
  *Opaque* draws first in recovered order and writes depth. *Cutout* is an
  `ALPHA` material whose bound texture has strictly binary alpha: it discards
  at `1/255`, writes depth, and joins the unsorted head. *Blended* — additive
  and anything unrecovered — never writes depth and draws last, back to
  front. The cutout class is exact rather than a compromise: under
  `src·α + dst·(1−α)` a texel with `α = 0` contributes nothing, so discarding
  it is colour-identical, and with no partial alpha every surviving texel is
  fully opaque. Sorting per draw cannot order the quads *inside* one draw, so
  without it the far trees of a cluster paint over the near ones; with depth
  writes but no discard, the gaps between branches erase the ground. Corpus
  measurement is what makes the class safe: the only `ALPHA` textures are
  `texforest1.png` and `textree1..3.png`, all binary, and the only
  partial-alpha images in any archive are two LCDUI overlays no material
  binds. A material's blending mode is not the whole story — a level record's
  `render_mode` builds an `ALPHA` material per placed `Sprite3D`, so a
  model-only reading misses the billboards.
- `render_flag` is not a depth bit in any format — it is M3G polygon culling,
  the Z1 material flag byte, and the Mascot material word. The JSR-184
  control is `CompositingMode.depth_write_enabled`; every corpus value is
  `true`, the game never calls `setDepthWriteEnable`, and every shipped
  `Appearance.layer` is `0`, so no recovered ordering policy exists to honor.
  Corpus tests pin both facts. The strict transliteration keeps compositing
  the device's way and is deliberately not aligned with the museum's cutout;
  that divergence is pinned by a test rather than left silent.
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

