# Current application crates

This directory contains runnable applications built from the existing research
and museum code:

- `stalker-museum-wasm`: the current Rust/WASM museum viewer (Cargo package
  `stalker-web`).
- `stalker-site-export`: deterministic export of catalog data and derivatives
  for the Astro site.

The strict native game runner is intentionally not here; it lives under
`transliteration/apps/` because it executes the behavioral specification. A
future modern desktop game and runtime-backed museum frontend can be added here
after their shared engine boundaries are designed and reviewed.
