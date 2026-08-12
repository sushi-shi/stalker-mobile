# Current Rust libraries

These are the existing resource-analysis, scene, GPU, and deterministic
rendering libraries. They are useful inputs to a future shared game engine, but
their placement here does not claim that every crate is already a clean
production dependency or that the modern runtime has been designed.

- `stalker-formats`: bounded parsers and decoded resource models.
- `stalker-scene`: renderer-neutral archival scenes, animation, and level maps.
- `stalker-gpu`: shared wgpu shader and rendering primitives.
- `stalker-render`: deterministic CPU renderer and visual oracle. It currently
  consumes recovered JSR-184 coverage rules from `transliteration/`; that
  evidence dependency is explicit and must not become a dependency of the
  future production runtime by accident.

When the modern game work begins, reusable behavior should be extracted here
only when both desktop and browser consumers actually need the same contract.
