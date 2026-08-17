# Current application crates

This directory contains runnable applications built from the existing research
and museum code:

- `stalker-museum-wasm`: the current Rust/WASM museum viewer (Cargo package
  `stalker-web`).
- `stalker-site-export`: deterministic export of catalog data and derivatives
  for the Astro site.
- `stalker-play-export`: the deployable play-content bundle. It is the third
  packaging profile beside the site exporter's `full` and `safe`, and its rule
  is narrower than either: exactly the archive members the engine reads to run
  the game, plus one `d` pack per language, and nothing else. The 2007 Java
  classes do not ship — the runtime is the Rust engine, and the original
  program stays research material. The languages the original shipped ride
  along as their build's recovered pack; the ones it never shipped are cut
  here at export time, because the recovered atlas has no cell for the letters
  Belarusian, Ukrainian and Polish need.

The strict native game runner is intentionally not here; it lives under
`transliteration/apps/` because it executes the behavioral specification.

`stalker-desktop` is the modern native frontend: it imports a JAR with
`--jar`, inspects any recovered level, and plays the migrated game with
`--play`. `stalker-museum-wasm` (crate `stalker-web`) is the browser host for
both the museum and the `/play/` page. Both consume the same shared engine,
presentation, and GPU crates.
