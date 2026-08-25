# Modern Rust game engine and museum runtime

## Objective

Build a platform-neutral Rust engine beside the strict transliteration. The
transliteration remains the executable specification and differential oracle;
production code must never depend on it at runtime.

The modern engine will:

- run the N70-faithful game on Linux, Windows, and WASM;
- load the exported content tree as the one game source (original JARs stay
  inspection evidence);
- use ECS only for dynamic world objects;
- store definitions, assets, and dialogue graphs in typed arenas and external
  data;
- provide mechanically verifiable localization coverage;
- share world loading, animation, rendering, cameras, and navigation with the
  museum;
- preserve the original presentation on a scalable logical canvas; and
- default to faithful behavior, with behavior-changing optimizations requiring
  separate review.

Observationally equivalent internal optimizations are allowed.

## Implementation status

The architecture is now executable rather than only proposed:

- `stalker-content` imports an N70 JAR from bounded in-memory bytes into typed
  asset and level arenas, defines stable IDs and strict TOML definition tables,
  compiles/validates the dialogue DSL, accounts for all 395 legacy text slots,
  and validates/formats real Fluent catalogs.
- `stalker-engine` provides private hybrid ECS storage, an explicit faithful
  schedule, deterministic input/time/RNG boundaries, typed dialogue execution,
  current-format saves without a schema-version field, a read-only
  `InspectionSession`, and the authoritative derived gameplay scene pose. The
  latter returns transition camera and detached-player transforms together, so
  render extraction cannot duplicate or split `animateSublevelConnection`'s
  camera-prefix/player-walk behavior.
- `stalker-present` provides the 176x208 faithful logical canvas, shared render
  snapshots, and unrestricted free-camera behavior.
- The WASM museum exports the shared importer and inspection/presentation
  path. `InspectionRuntime` is the single owner of section, viewpoint, camera
  pose, and animation state for the public museum; resident GPU partitions are
  immutable render ranges rather than another navigation state machine.
  Corpus tests exercise a real N70 JAR through import, room inspection, and
  presentation extraction.
- Offscreen capture renders the real scene pass (color plus `Depth32Float`)
  into a copyable target with direct RGBA readback; the Chromium WebGPU
  browser test asserts pixel diversity and foreground-vs-background content
  plus a reviewed canary image — never PNG serialization length.
- The public museum treats a level as one fly-only navigation space: every
  resident section draws in the original shared coordinates with
  per-owning-section lighting, derived sky identity, and seamless cross-room
  flight. Standalone 3D exhibits are orbit-only. The Rust/WASM boundary owns
  both camera rules and fixes public levels to whole-level scope, so removed
  controls cannot be restored through stale state or direct calls. Section
  scope remains an internal renderer/gameplay contract and stays
  pixel-identical to the historical path.

This completes the architectural foundation, the first inspection vertical
slice, and implementation-sequence stage 4: generated thumbnails and editor
rendering pass pixel-sensitive Chromium WebGPU verification, and the Firefox
goldens remain the WebGL2 evidence (the local Chromium WebGL2 SwiftShader
project reports no adapter environment-wide, which blocks that one suite for
environmental — not code — reasons). Stage 3's native half now exists for Linux: `apps/stalker-desktop` drives the
same imported level, `InspectionSession`, and shared render layers as the
museum (Windows remains untested; the host is winit/wgpu-portable). Original
dialogue conversion (stage 2) is complete with live-path branch oracles.
The gameplay slice, the WASM game frontend, and remaining subsystem
migration are outstanding below.

## Architecture

### Production crates

Add these libraries:

- `stalker-content`: stable content IDs, typed definitions, JAR import, dialogue
  compiler, localization validation, and typed asset arenas.
- `stalker-engine`: game and inspection sessions, internal `bevy_ecs` world,
  campaign state, combat, AI, inventory, dialogue, transitions, clocks, RNG,
  and saves.
- `stalker-present`: camera controllers, faithful UI layout, Unicode text
  shaping, render extraction, and renderer-facing snapshots.

Retain and evolve:

- `stalker-formats` for original binary formats;
- `stalker-scene` for renderer-neutral scenes, levels, placements, and
  animation;
- `stalker-gpu` for common wgpu rendering; and
- `stalker-render` as the deterministic CPU reference.

Add a shared Linux/Windows desktop frontend and a WASM game frontend. Refactor
the museum into a thin consumer of the shared libraries. **Status:** the
desktop inspection frontend and the WASM game frontend (`/play/`) exist; the
museum is a thin consumer; desktop play mode awaits the presentation block.

### Ownership and ECS

Use ECS for the player, NPCs, enemies, pickups, interactives, triggers,
projectiles, and temporary effects.

Use typed generational arenas for models, textures, audio, fonts, level
definitions, dialogue graphs, and immutable item, enemy, and location
definitions.

Use ordinary resources for campaign progress, inventory, active level, clock,
RNG, localization, settings, and render configuration.

Serialized content uses stable string IDs. Compact handles and
`bevy_ecs::Entity` remain private. ECS schedules use explicit named stages
derived from the transliteration's observable ordering; order-dependent systems
must not rely on implicit parallel scheduling.

### Platform boundary

The engine receives normalized `InputCommand` values and emits `HostCommand`
events. Narrow host capabilities cover asset input, clocks, save storage,
audio, vibration, logging, and external URL requests.

Native uses winit/wgpu and platform application storage. WASM uses a canvas,
WebAudio, and IndexedDB. Both use the same importer, simulation, cameras,
shaders, and render extraction.

### Content import

```text
exported tree members -> bounded legacy parsers -> validated ContentDatabase -> typed arenas
```

The play page and desktop `--content` load the exported play tree — the only
game source, baked by `stalker-play-export` with the authored definitions.
The same importer reads raw JAR bytes for inspection tooling (museum, desktop
`--jar`, oracles), which is evidence access, never a playable-game source.

The initial implementation supports the N70 content profile. Asset-source
abstractions must not prevent future overlays, but no mod resolver, scripting
ABI, or general content-pack system will be built now.

### Data-driven definitions

Move items, equipment, weapons, ammunition, balance, enemy archetypes,
locations, NPCs, menu/layout tables, audio bindings, animation bindings, and
dialogue/quest graphs out of Rust control flow. Use TOML for simple tables and
policies. Algorithms remain Rust code.

## Dialogue DSL

Do not store dialogue graphs as JSON. Provide a small source language with:

- `dialogue` and `phase` declarations;
- stable `node` IDs;
- `say` statements with a speaker and localization key;
- `choice` statements with a localization key and destination;
- typed `when` conditions and `do` actions;
- `goto`; and
- `end`.

Conditions form a small typed boolean expression language over inventory,
flags, attributes, quest/dialogue phases, and world state. Actions use a closed
typed vocabulary for rewards, inventory, flags, phase changes, travel, combat
state, and entity triggers.

The compiler produces typed `DialogueGraph` IR with source spans and no runtime
string interpretation. It rejects missing or duplicate nodes, accidental
unreachable nodes, invalid arguments, cycles without an exit policy, missing
localization keys, and invalid terminal paths. It also emits readable graph and
trace representations for review.

Every original dialogue must be represented in the DSL and have its branch
traces checked against Java and the strict transliteration. Arbitrary scripting
is out of scope; new typed conditions and actions can be added later.

## Verifiable localization

Use Fluent catalogs with a checked semantic-key registry and three related
inventories.

### Legacy text map

Account for all 395 original text slots. Each slot is mapped to a semantic key,
classified as an intentional blank/sentinel, or documented as unused. Coverage
is hash-locked to the supported JAR text table. Missing and duplicate
classifications fail validation.

### Localization key registry

Define every semantic key and its required variables/selectors. Dialogue,
menus, items, HUD definitions, and production Rust may reference only registered
keys. Generate typed `TextKey` constants for Rust callers.

### Locale catalogs

Every key must have the expected variables and selectors. Duplicate, unknown,
stale, and incompatible messages are errors. Reports show translated, missing,
stale, and invalid counts by subsystem.

Locales have explicit states:

- `draft` locales may be incomplete and are available only in development or
  translator previews, with fallback and visible diagnostics;
- `release` locales require complete key and variable-signature coverage before
  appearing in the player-facing language selector.

Add pseudo-localization for expansion, Unicode, wrapping, and missing-key
tests. Use the original bitmap font when it covers the imported language and a
modern Unicode shaping/font-fallback path for additional languages.

## Saves

Use one typed, locale-independent `SaveGame` representation containing a
content fingerprint, stable content IDs, campaign/world state, player and
inventory state, dialogue/quest progress, and profile settings.

Store native saves in the application-data directory and browser saves in
IndexedDB. Do not build a speculative schema or migration framework; a future
incompatible change may be rejected explicitly when it is actually introduced.
Legacy RMS compatibility is out of scope.

## Public library interfaces

Expose behavior-oriented APIs rather than internal storage:

- `ContentDatabase::import_jar(...)`;
- `GameSession::new(...)`;
- `GameSession::advance(time, commands) -> FrameEvents`;
- `GameSession::snapshot() -> GameSnapshot`;
- `InspectionSession::open_level(...)`;
- `InspectionSession::enter_section(...)`;
- `InspectionSession::enter_viewpoint(...)`;
- `InspectionSession::set_free_camera(...)`;
- `Presentation::extract(snapshot) -> RenderSnapshot`; and
- `ExhibitLayoutV1::validate(content)`.

`GameSession` simulates gameplay. `InspectionSession` loads identical assets,
rooms, lights, cameras, and animation but disables AI, combat, campaign
mutation, and gameplay transitions unless explicitly enabled.

## Museum exhibit SDK (withdrawn)

An exhibit-authoring layer was built and then removed on 2026-08-16: an
`ExhibitLayoutV1` document, the `stalker-exhibit` crate, a cross-map render
scope, and a browser editor at `/museum/editor/` modelled on
`SM_level_editor.webp`. It authored museum metadata only and could not modify
recovered geometry, placements, enemies, triggers, or legacy bytes.

It was withdrawn because it had no users and shipped no documents: the public
museum already exposes every level, and the whole-level render scope already
provides the "see the map at once, fly between rooms" view without any
authoring step. Museum visitors keep unrestricted free flight, which was the
part that mattered.

## Implementation sequence

1. Add the new crate boundaries, stable IDs, commands, events, snapshots, host
   traits, portability gates, dependency guards, and `FaithfulN70` profile.
2. Implement automatic JAR import, TOML definitions, the dialogue DSL and
   compiler, original dialogue conversion, the 395-slot ledger, typed text-key
   registry, Fluent validation, locale states, and pseudo-localization.
   **Implemented:** import, DSL, ledger, localization, and the complete
   original dialogue conversion with live-path branch oracles; a few dialogue
   effects are deferred to future equipment/travel/ending systems and
   recorded with reasons in the dialogue ledger.
3. Load a complete level into typed arenas and display the same section on
   Linux, Windows, WASM, and in the museum through shared inspection and render
   APIs. **Implemented for Linux/WASM/museum:** `apps/stalker-desktop` and
   the museum drive the same imported level through the shared
   `stalker-scene::compose`, `stalker-present`, and `stalker-gpu::frame`
   layers; Windows is untested (winit/wgpu-portable host).
4. Move museum levels to `InspectionSession` and implement resident
   navigation. **Implemented:** the public renderer uses shared inspection
   state and the whole-level render scope, with pixel-sensitive Chromium
   WebGPU verification (the Chromium WebGL2 suite remains blocked by the
   environment-wide adapter gap; Firefox goldens carry the WebGL2 evidence).
   The exhibit-layout editor that this stage also delivered was withdrawn;
   see the withdrawn-SDK section above.
5. Implement a gameplay slice covering player state, one NPC dialogue,
   inventory, one enemy encounter, damage/death, and one section transition;
   compare it against Java and the transliteration. **Implemented:** the
   slice runs frame-differentially against the live transliterated game
   (stalker-gameplay-oracle, five scenarios, RNG-state-exact) on the shared
   `LevelWorld::build` construction consumed by both play and inspection;
   merchant screens, equipment effects, travel, endings, and radiation
   oracle coverage carry into stage 6.
6. Migrate progression, all dialogues, trade, equipment, upgrades, map travel,
   enemy AI, combat, radiation, endings, menus, persistence, audio, and
   presentation subsystem by subsystem. **Implemented except named
   remainders:** dialogues, world flow, economy/trade/equipment, radio,
   persistence routes, audio, and the faithful presentation are migrated
   and frame-differentially verified; still open are the
   Inventory/Character pause screens, Help/About, and the AMR PCM decode
   strategy.
7. Finish native/browser adapters and packaging, run the complete campaign and
   visual gates, then make the modern engine the default while retaining the
   transliteration as a reference executable. **Largely implemented:** the
   campaign acceptance gate passes (both fork routes boot-to-ending,
   frame-exact vs the live transliteration, with a machine-checked coverage
   ledger), and Linux/web packaging exists with a safe-profile verifier;
   Windows packaging and the default-engine switch remain.

## Acceptance criteria

- The exported content tree imports without manual extraction; supported
  original JARs import for inspection.
- Malformed content produces structured source-linked diagnostics.
- All 395 original text slots are accounted for.
- Every release locale has complete keys and compatible variable signatures.
- Draft locales remain hidden from normal language selection.
- Pseudo-localization traverses every reachable screen and dialogue.
- Every dialogue compiles, validates, and matches original branch traces.
- ECS schedules remain deterministic under virtual clocks and seeded RNG.
- State traces agree with Java and the strict transliteration.
- A fresh profile can complete every ending and major optional branch.
- Desktop, WASM, and museum consume the same render snapshots and shaders.
- Existing CPU snapshots and browser goldens remain active.
- Modern saves round-trip on native and IndexedDB, and incompatible content is
  rejected clearly.
- CI checks Linux, Windows, and `wasm32-unknown-unknown`.

## Fixed assumptions

- Faithful N70 behavior is the default.
- Internal optimizations are allowed only when observably equivalent.
- Deliberate gameplay changes require separate policy review.
- The initial engine supports the original campaign, not a general mod
  ecosystem.
- No scripting language, Rust plugin ABI, original-format level export, or
  legacy save compatibility is included.
- Presentation uses a scalable faithful logical canvas, not a responsive
  redesign.

## Deliberate divergences

Changes the modern game makes on purpose, each reversible and each carrying
the recovered behavior in a test beside it. Nothing lands here because it was
easier to build; a divergence is a reviewed decision that the original's
behavior was a device-era constraint rather than a design.

**Continuous menu music.** `AudioDirector::continuous_menu_music`, on by
default. The recovered `MainMenuContext.SHOW_WITH_MUSIC` arm calls
`AudioManager.play`, which opens with `stop()` — `Player.stop()` plus
`setMediaTime(0)` — so every entry into the main menu rewinds track 0, and no
call site ever sets a loop count, so `0.mid` plays once and the menu falls
silent after roughly 29 seconds. Stepping into the settings or help screen and
back therefore cut the music off mid-phrase and restarted it. The modern game
loops the menu track and leaves it sounding across a menu re-entry. The two
halves are inseparable: without the loop, declining to replay would only
produce silence. Clearing the flag restores the recovered policy exactly, and
`clearing_the_modernization_restores_the_recovered_rewind` pins it.

**Stable exchange cursors.** `GameConfig::preserve_shop_selection`, on by
default. The recovered trade and transfer screens reactivate both linked
`ItemCarousel`s after every transaction. That refreshes their counts, but
also resets both cursors to slot zero, so buying several copies of a stock
item requires navigating back to it after every purchase. The modern game
retains each selection while it remains valid and clamps it only when a sale,
give, or take shrinks a list past the selected tail. `ShopState` is the sole
cursor owner: presentation retains only viewport scroll and derives the
selected item's pixel offset from that cursor and the item widths, so a relatch
cannot move the icons independently. Clearing the flag restores the recovered
relatch-to-zero behavior; the engine and native-play tests pin the shipped
behavior.

**Continuous keyboard aim.** `GameConfig::continuous_key_aim`, on by default.
The recovered game rotates in whole 2-degree steps, accelerating to 8 degrees
(10 looking down), once per painted handset frame. At the port's declared
10 Hz recovered cadence that makes held WASD input visibly jump on a modern
display. The modern policy uses a calibrated 40-degree-per-second initial
rate, accelerates to the recovered-derived 80 and 100 degrees per second,
retains the recovered 200 ms acceleration threshold, and
integrates the one authoritative gameplay aim on every host frame. Rendering,
target selection, and firing therefore cannot drift apart. Clearing the flag
restores the discrete recovered stepping used by the gameplay oracle.
