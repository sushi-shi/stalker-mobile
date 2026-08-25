# Rust libraries

The shared libraries behind the game, the museum, and the exporters. The
modern runtime is the four content/engine/presentation crates; the rest are
the format, scene, and rendering foundations both it and the archival tooling
use.

Modern runtime (no dependency on `transliteration/` or `java/`):

- `stalker-content`: one authoritative content source — JAR import, authored
  definitions and levels, the language trees, and the play-tree schema.
- `stalker-engine`: the game itself — campaign, gameplay, dialogue,
  encounters, saves — behind `InputCommand`/snapshot boundaries.
- `stalker-present`: presentation state shared by every frontend — cameras,
  HUD, chrome, level render bundles, the 176x208 logical canvas.
- `stalker-audio`: the audio director, AMR decoding, and the bundled
  presentation clips.

Foundations:

- `stalker-formats`: bounded parsers and decoded resource models.
- `stalker-scene`: renderer-neutral archival scenes, animation, and level maps.
- `stalker-gpu`: shared wgpu shader and rendering primitives.
- `stalker-render`: deterministic CPU renderer and visual oracle. It consumes
  recovered JSR-184 coverage rules from `transliteration/`; that evidence
  dependency is explicit and must never become a dependency of the production
  runtime by accident.
