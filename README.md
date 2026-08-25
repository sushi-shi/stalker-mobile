# S.T.A.L.K.E.R. Mobile

A recovery and preservation project for Qplaze's 2007 Java ME game `Stalker`
1.1.0. From the surviving phone builds it produces:

- a **playable modern game** — one Rust engine behind a browser (WASM) play
  page and a native Linux desktop host, with an enhanced edition built on the
  recovered behavior;
- a **resource museum and encyclopedia** — every build's levels, models,
  textures, and text, browsable and rendered by the same Rust scene code;
- a **reviewed reconstruction** — a buildable, semantically named Java source
  tree and a strict Rust transliteration that serve as the executable
  behavioral specification, verified against the original bytecode by
  oracle tests.

The surviving releases are device, resolution, language, and engine variants
of the same game. Russian Nokia N70 is the gameplay fidelity baseline.

## Getting started

This repository is deliberately **resource-free**: the surviving archives and
the few copied binary assets live in a separate private `stalker-resources`
repository, and their location is never written here. With a checkout of it:

```sh
nix develop
just bootstrap ../stalker-resources   # fetch + verify resources, build catalogs
just site-build                       # museum + encyclopedia + play page
just website                          # serve it locally
```

Play the recovered game natively:

```sh
just game                             # transliteration over the N70 archive
cargo run -p stalker-desktop -- --content web/_public/play/content --play
```

Verification batteries: `just test` (native + Java), `just modern-check`
(modern engine), `just check` (every gate).

## Repository

```text
java/             reviewed, buildable Java reconstruction and its evidence
transliteration/  strict Rust translation — the executable specification
crates/           formats, modern engine/content/presentation, scenes, GPU
apps/             museum WASM viewer, desktop host, and exporters
web/              encyclopedia, museum, and play frontend
tools/            preservation and verification tooling
docs/             architecture, formats, variants, and research notes
```

The modern implementation (`stalker-content`, `stalker-engine`,
`stalker-present`, `stalker-audio`) does not preserve the original Java
architecture and does not depend on the transliteration at runtime. See
[docs/REPOSITORY_STRUCTURE.md](docs/REPOSITORY_STRUCTURE.md) for boundaries
and the resource storage contract, [docs/TRANSLITERATION.md](docs/TRANSLITERATION.md)
for the verification model, and [docs/STATUS.md](docs/STATUS.md) for current
progress.

## Controls

| Action | Keys |
| --- | --- |
| Move or aim | Arrow keys or WASD, mouse |
| Centre key / fire | Enter, Space, or left mouse button |
| Left soft key | Q or Escape |
| Right soft key | E |
| Walk through | 0 or X |
| Fullscreen (browser) | F |
| Reload | R |
| Scope (Enfield only) | C |
| First aid | T |
| PDA | Z |
| Sort inventory | S |
| Pause | P |
| Phone keypad | Number row |

## License

Everything in this repository — the recovered-by-hand reconstruction, the
modern engine, the site — is dedicated to the public domain under
[CC0 1.0](LICENSE). No original game resources are included here or in any
build output of this repository alone.
