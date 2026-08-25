# Production data flow and ownership

This document records how recovered bytes reach the game, museum, and
renderers. It is an ownership map: arrows describe transformations, not merely
crate dependencies.

```mermaid
flowchart LR
    Originals[Surviving JAR builds] --> Formats[stalker-formats]
    LevelSources[Repo-owned level TOML] --> LevelCompiler[stalker-content level compiler]
    LevelCompiler --> PlayExport[stalker-play-export]
    Originals --> PlayExport
    PlayExport --> Content
    Originals --> Corpus[corpus tools]
    Corpus --> Database[resources.sqlite3]

    Formats --> Content[ContentDatabase]
    Formats --> Scene[stalker-scene]

    Database --> SiteExport[stalker-site-export]
    SiteExport --> Catalog[CatalogV1 and derived media]
    SiteExport --> Placement[build-bound placement payload]
    Placement --> RuntimePlacement[explicit runtime projection]
    RuntimePlacement --> Compose[stalker-scene composition]

    Catalog --> Astro[Astro museum pages]
    Astro --> MuseumWasm[museum WASM viewer]
    MuseumWasm --> Compose

    Content --> Session[GameSession]
    Session --> Snapshot[GameSnapshot]
    Snapshot --> Present[stalker-present]
    Present --> Desktop[desktop host]
    Present --> BrowserGame[browser game host]

    Compose --> GPU[stalker-gpu]
    Desktop --> GPU
    MuseumWasm --> GPU
    BrowserGame --> GPU

    Session --> AudioDirector[stalker-audio policy]
    AudioDirector --> NativeAudio[native audio sink]
    AudioDirector --> WebAudio[WebAudio sink]
```

## Owners and contracts

- `stalker-formats` owns bounded decoding and encoding of original formats. It
  retains raw wire discriminants; consumers use named semantic constants.
- `stalker-content` owns imported archive identity, repository level sources,
  their exact compiler, languages, dialogue, the authored game-data
  definitions (`definitions/{recovered,shipped}.toml` — a tree's
  `definitions.toml` member decides which game a session runs; no flag
  selects data), and immutable content lookup.
- `stalker-engine` owns campaign and gameplay truth. ECS entities exposed in a
  snapshot are derived views of the faithful gameplay state, not a second
  gameplay owner.
- `stalker-scene` owns renderer-neutral geometry, animation, level placement,
  and composition. Build-bound museum metadata is explicitly projected onto
  `LevelPlacementManifest`; Serde is not used as a structural converter.
- `stalker-present` owns the shared mapping from snapshots and resident scene
  identity to chrome, camera, and live primitive poses. Resident scene policy
  is applied here for both native and browser hosts.
- `stalker-gpu` owns the production GPU pass. `stalker-render` is the CPU
  reference and snapshot renderer.
- Platform hosts own only I/O: windows/canvas, input edges, persistence,
  texture upload, and their native or browser audio sink.
- `stalker-site-export` owns catalog generation and derived museum assets. The
  web loader validates the versioned catalog boundary before using it.

## Boundaries that must stay explicit

1. M3G, Mascot, custom-general, and custom-low parsing and presentation remain
   distinct until evidence proves equivalence.
2. Rich build-bound placement metadata and the renderer manifest are related
   contracts, not interchangeable structs. Both the exporter preview and the
   browser viewer use explicit projections.
3. A campaign's current level and a host's resident GPU-uploaded level can
   differ during loading. `ResidentLevel` owns that comparison and both hosts consume
   the same resident-scene policy.
4. Audio policy is shared; actual scheduling and sample delivery remain
   platform-specific.
5. Java and the strict transliteration are specifications and oracles. Modern
   production code must not depend on their gameplay architecture.

## Debt guardrails

- `just rust-semantic-literals-check` rejects raw object-type, M3G animation
  property, item-class, and equipment-slot literals in their production
  consumers.
- Catalog loading rejects an unsupported schema/profile and malformed nested
  level object sets during the site build.
- Renderer/camera/placement edits require the native snapshots and browser
  pixel tests described in `docs/RENDERING_TESTS.md`.
