# Rust engine and game reimplementation

> **Superseded (2026-08).** This is the original staging plan, retained as
> record. The crate boundaries that actually shipped are `stalker-content`,
> `stalker-engine`, `stalker-present`, and `stalker-audio` — the proposed
> `stalker-data`/`stalker-game` split was never created. See
> `MODERN_ENGINE_PLAN.md` for the shipping architecture. The variable-timestep
> rationale and the Bevy-host decision below remain accurate.

## Proposed end state

The production game and engine will be reimplemented in idiomatic Rust. A
native Linux executable will be the primary runtime. The browser museum will
compile the reusable parts of that same engine to WebAssembly for maps, models,
animation, textures, world navigation, and eventually gameplay demonstrations.
Java and the strict Rust transliteration remain preservation and behavioral-
reference artifacts; neither is a production runtime dependency.

The repository has first been organized around what exists today; see
`docs/REPOSITORY_STRUCTURE.md`. No empty modern-runtime crates were added during
that reorganization. The crate list below is a phase-two design proposal and
must be reviewed before implementation.

## Proposed crate boundaries

The intended workspace shape is:

| Crate | Responsibility | Native | WASM |
| --- | --- | --- | --- |
| `stalker-formats` | Bounded original-resource parsers and decoded data models | yes | yes |
| `stalker-scene` | Renderer-neutral scenes, levels, materials, animation, and placement | yes | yes |
| `stalker-data` | Externalized game tables (dialogue, items, balance, layout) plus loader | yes | yes |
| `stalker-game` | Host-facing API/facade and trace hooks that every game implementation satisfies | yes | yes |
| `stalker-gpu` | Shared wgpu scene upload, shaders, camera, animation skinning, and draw scheduling | yes | yes |
| modern desktop app | Window/input, audio adapter, filesystem, and native saves | yes | no |
| modern museum WASM app | DOM/canvas bindings and museum controls over shared engine APIs | no | yes |
| `stalker-render` | Deterministic CPU reference renderer and visual-test oracle | tests/tools | tests/tools |

Core crates must not depend on DOM or winit types. Platform frontends translate
events into engine-owned input commands and implement narrow capability traits.

Whether game-domain behavior and a reusable runtime should be one crate or two
is deliberately unresolved. The answer must come from the desktop, WASM game,
and museum use cases rather than from the class boundaries of the translation.

### Timing

Earlier revisions of this document specified a fixed simulation step. That is
not what the original does and it is not what the port does.

The game is repaint-driven: `GameplayScreen.render` calls `requestRepaint`, so
the next frame is scheduled by the previous one, and `World.updateClocks` takes a
wall-clock delta clamped to 250 ms. Some logic branches on the measured frame
rate. A fixed step would change recoil, animation, and enemy timing, and would
make those branches unreachable.

The port keeps the variable wall-clock step exactly. Reproducibility comes from
routing `System.currentTimeMillis` through a `stalker_platform::Clock` and
substituting a `VirtualClock` in traces and tests — not from changing the
simulation model.

### Specification and implementation

The current strict implementation lives wholly under `transliteration/` and is
the executable specification. The future `stalker-game` API and idiomatic game
implementation will live outside it. Production crates must not call into
`stalker-game-xlat`, `stalker-me`, or `stalker-jvm`; comparison tools and tests
may drive both sides through common inputs and observations.

1. **Existing specification: `stalker-game-xlat`** — a strict transliteration of
   `java/src/main/java/`, governed by
   `docs/TRANSLITERATION.md`. Its purpose is to be provably the same program,
   not to be good Rust. It is the executable specification.
2. **Future implementation** — idiomatic Rust written the way Rust should be:
   entity system, arena or static allocation, real ownership. Validated against
   the same trace oracle as #1, and additionally against #1 itself.

The comparison boundary should remain implementation-agnostic: common inputs
and observations must be consumable by the JVM oracle, strict translation, and
modern implementation without requiring one implementation to link another.

### Existing specification host

`stalker-linux` hosts on Bevy, kept deliberately small: `bevy_app`,
`bevy_winit`, `bevy_window`, `bevy_input`, `bevy_a11y`, `bevy_log`, and
`bevy_tasks`. **No `bevy_render` or `bevy_audio`**, and no ECS in game code. The
host creates our own `wgpu::Surface` from Bevy's `RawHandleWrapper`, so
`stalker-gpu` stays plain wgpu and remains shareable with the WASM museum path.
The Java ME `Player` state machine remains in `stalker-me`; the windowed Linux
adapter sends its already-decided MIDI and AMR operations to TiMidity and
FFplay. Headless sessions retain the same deterministic operation recorder but
do not spawn decoder processes.

This was verified end to end before being adopted; see `docs/PORT_PROGRESS.md`
for the confirmed dependency graph, the minimal plugin set, and the Bevy 0.19 API
notes.

## Phase-two sequence for review

1. Review the current physical split and agree on vocabulary for the modern
   game domain, reusable runtime/engine, and frontends.
2. Define the smallest platform-neutral runtime contract needed by both a
   desktop game and a WASM-backed museum world. Do not expose translated
   structs as that API.
3. Audit `stalker-formats`, `stalker-scene`, and `stalker-gpu` against the new
   contract. Promote compatible code, adapt evidence-oriented code explicitly,
   and rewrite viewer-specific logic where its ownership is wrong.
4. Build one vertical slice that loads a real map, evaluates its objects and
   animations, and renders through the same API in desktop and browser hosts.
5. Let the museum load that runtime world, adding inspection-only free camera,
   cross-map navigation, and archival overlays outside game simulation state.
6. Reimplement gameplay subsystems incrementally against the Java and strict-
   translation behavior oracles, while supporting explicit build policies.

## Prerequisite: the canonical tree must match the bytecode arithmetically

The transliteration takes the canonical Java as its specification, so a
reconstruction defect becomes a translation defect and can then contaminate a
modern implementation. `just java-numeric-shape-check`, the complete AST audit,
state ownership audit, call-graph audit, and live oracle scenarios remain
separate gates; none is a substitute for the others.

## Completion gates

The Rust replacement is complete when the Linux executable loads original
assets, reproduces all reachable game states and transitions, renders and
animates both engine lineages correctly, supports input/audio/save data, and
passes behavioral comparisons derived from representative Java bytecode and
reference captures. Compiling successfully is not behavioral equivalence.

The WASM migration is complete when museum 3D/map rendering uses the same
`stalker-formats`, `stalker-scene`, animation, camera, material, and
`stalker-gpu` code paths as Linux, with only platform bindings and UI remaining
distinct.
