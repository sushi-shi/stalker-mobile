# S.T.A.L.K.E.R. Mobile

A native Linux port and preservation project for Qplaze's 2007 Java ME game
`Stalker` 1.1.0. The repository contains a playable Rust transliteration, a
reviewed Java reconstruction, reusable format and rendering crates, and a
browser-based resource museum.

The surviving releases are device, resolution, language, and engine variants
of the same game. Russian Nokia N70 is the current gameplay fidelity baseline.

## Install

The native game supports x86-64 and AArch64 Linux. Install it from a checkout
using Nix with flake support:

```sh
nix profile install .#stalker-linux
```

Run it with your own compatible game JAR:

```sh
stalker-linux --jar /path/to/Stalker_ru_nokn70.jar
```

The game reads the JAR directly; no manual extraction or conversion is needed.

For a one-off run without installing:

```sh
nix run .#stalker-linux -- --jar /path/to/Stalker_ru_nokn70.jar
```

To produce a standalone Nix build result:

```sh
nix build .#stalker-linux
./result/bin/stalker-linux --jar /path/to/Stalker_ru_nokn70.jar
```

## Controls

The Qplaze splash advances automatically after roughly three seconds.

| Action | Keys |
| --- | --- |
| Move or aim | Arrow keys or WASD |
| Centre key / fire | Enter or Space |
| Left soft key | Q or Backspace |
| Right soft key | E or Escape |
| Walk through | F |
| Reload | R |
| First aid | H |
| Scope | Z |
| Phone keypad | Number row |

## Repository

```text
transliteration/  strict Rust translation and current native game
java/             reviewed, buildable Java reconstruction
crates/           formats, modern engine/content/presentation, scenes, GPU
apps/             museum viewer and site exporter
web/              encyclopedia and museum frontend
tools/            development and preservation tooling
docs/             architecture, formats, variants, and research notes
```

The transliteration is an executable behavioral specification. The new
maintainable implementation lives in `stalker-content`, `stalker-engine`,
`stalker-present`, and `stalker-exhibit`; it does not preserve the original
Java architecture or depend on the transliteration at runtime. Its staged
implementation contract is [docs/MODERN_ENGINE_PLAN.md](docs/MODERN_ENGINE_PLAN.md).

## Development

Enter the complete environment and use the short top-level workflows:

```sh
nix develop
just game /path/to/Stalker_ru_nokn70.jar
just website
just modern-check
just test
just check
```

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for the complete command guide,
[docs/TRANSLITERATION.md](docs/TRANSLITERATION.md) for the verification model,
and [docs/REPOSITORY_STRUCTURE.md](docs/REPOSITORY_STRUCTURE.md) for
architectural boundaries. Current progress is tracked in
[docs/STATUS.md](docs/STATUS.md).

## Legal note

No original game resources are included in this repository or its Nix package.
Users must provide their own compatible game JAR.
