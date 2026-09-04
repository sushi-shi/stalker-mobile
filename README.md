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

Install Nix with flakes enabled, then from a clone on Linux run:

```sh
nix develop --command just build
```

This downloads the pinned [resource release](https://github.com/sushi-shi/stalker-mobile/releases/tag/resources-v1),
verifies its SHA-256 and every file, rebuilds the catalogs, installs locked web
dependencies, and builds the native executables, named Java JAR, and complete
local website. No GitHub account or separate resources repository is needed.
The Git source tree stays resource-free; downloaded binaries are git-ignored.

For subsequent work, enter `nix develop` and use `just game` or `just website`
(to serve the built site). `just bootstrap` prepares resources and dependencies
without compiling. An existing local resource checkout still works with
`just bootstrap ../_resources/stalker-resources` or `$STALKER_RESOURCES`.

For the browser game and metadata-only encyclopedia, use
`nix develop --command just build-web`.
Then run `nix develop --command just website` and open
`http://localhost:4321/play/`. The static website is written to `web/_dist/`.

The browser build has a native Windows command path; Nix and WSL are not
required. Install Git, Python 3.12+, Node.js 24+,
[FFmpeg](https://ffmpeg.org/download.html) with Opus support, and
[Rust through rustup](https://rust-lang.org/tools/install/) (including the
Visual Studio C++ build tools offered by the installer). Then in PowerShell:

```powershell
rustup target add wasm32-unknown-unknown
cargo install --locked just --version 1.57.0
cargo install --locked wasm-pack --version 0.15.0
npm.cmd install --global pnpm@11.18.0

git clone https://github.com/sushi-shi/stalker-mobile.git
cd stalker-mobile
just build-web
just website
```

Open `http://localhost:4321/play/` in your Windows browser. The build fetches
and verifies the resources automatically. C++ build tools are needed because
Rust also compiles host-side build scripts and the content exporters, even
when the game itself targets WASM. `just build-web` and `just website` use
Windows PowerShell and `pnpm.cmd` automatically. The complete Nix development
environment and preservation workflows remain available on Linux. These
Windows instructions have not been validated on a Windows machine.

`just build-web` uses the safe site profile, which includes the playable game
and avoids the full museum's MIDI preview dependency. For the full research
museum, also install TiMidity++ with a General MIDI soundbank and run
`just site-build`. All tools must be available on `PATH`.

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

The source in this repository — the recovered-by-hand reconstruction, the
modern engine, the site — is dedicated to the public domain under
[CC0 1.0](LICENSE). Original game resources are distributed separately as release
assets and are not covered by this CC0 dedication. Local game and full museum
builds use those downloaded resources.
