{
  description = "S.T.A.L.K.E.R. Mobile decompilation, resource analysis, and Linux port environment";

  # Pinned to the rev flake.lock already held; tracking the moving
  # `nixos-unstable` branch re-downloaded a fresh nixpkgs + rustc/clang/llvm
  # closure (several GB) on every branch bump. Bump deliberately, together with
  # the sibling decomp flakes, so the projects share one toolchain closure.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/1559d3daa3ecc813a650b79375ea61b6741b8746";

  outputs =
    { self, nixpkgs, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      runtimeLibraries =
        pkgs: with pkgs; [
          alsa-lib
          libGL
          libpulseaudio
          libxkbcommon
          udev
          vulkan-loader
          wayland
          libx11
          libxcursor
          libxi
          libxrandr
        ];
      resourceManifest = builtins.fromJSON (builtins.readFile ./tools/originals/resources.json);
      resourceBundle =
        pkgs:
        pkgs.fetchurl {
          url = resourceManifest.url;
          sha256 = resourceManifest.sha256;
        };
      stalkerLinux =
        system:
        let
          pkgs = import nixpkgs { inherit system; };
          libraries = runtimeLibraries pkgs;
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = "stalker-linux";
          version = "0.1.0";
          src = ./.;

          # Git filtering excludes the working resource copies. Supply the
          # pinned release explicitly for compile-time audio embeds.
          postPatch = ''
            mkdir -p crates/stalker-audio/assets
            tar -xJf ${resourceBundle pkgs} --strip-components=1 \
              -C crates/stalker-audio/assets --wildcards 'audio/*'
          '';

          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [
            "--package"
            "stalker-linux"
          ];
          doCheck = false;

          nativeBuildInputs = with pkgs; [
            makeWrapper
            xz
            pkg-config
          ];
          buildInputs = libraries;

          postFixup = ''
            wrapProgram "$out/bin/stalker-linux" \
              --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.xdg-utils ]} \
              --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath libraries}
          '';

          meta = {
            description = "Native Linux transliteration of Qplaze's Stalker 1.1.0";
            mainProgram = "stalker-linux";
            platforms = systems;
          };
        };
    in
    {
      packages = forAllSystems (
        system:
        let
          game = stalkerLinux system;
        in
        {
          stalker-linux = game;
          default = game;
        }
      );

      apps = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { inherit system; };
          game = {
            type = "app";
            program = "${self.packages.${system}.stalker-linux}/bin/stalker-linux";
            meta.description = "Run Stalker 1.1.0 over the N70 archive (see fetch-resources)";
          };
          # Default to the public, hash-pinned release. Explicit local sources
          # remain useful offline and do not force a Nix resource download.
          fetchResources = {
            type = "app";
            program = toString (
              pkgs.writeShellScript "fetch-resources" ''
                set -euo pipefail
                if [ ! -f java/reconstruction/builds.toml ]; then
                  echo "run from the repository root" >&2
                  exit 1
                fi
                export PATH="${pkgs.lib.makeBinPath [ pkgs.git ]}:$PATH"
                export SSL_CERT_FILE="''${SSL_CERT_FILE:-${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt}"
                exec ${pkgs.python3}/bin/python3 tools/originals/fetch.py "$@"
              ''
            );
            meta.description = "Download and verify the pinned public resource release, or use a local source";
          };
        in
        {
          stalker-linux = game;
          fetch-resources = fetchResources;
          default = game;
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { inherit system; };
          libraries = runtimeLibraries pkgs;
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              # Rust implementation and native debugging.
              cargo
              cargo-audit
              cargo-deny
              cargo-nextest
              clippy
              rust-analyzer
              rustc
              rustfmt
              clang
              cmake
              gdb
              lldb
              lld
              mold
              ninja
              pkg-config

              # Java ME bytecode inspection and decompilation.
              cfr
              jadx
              jdk17_headless
              ant
              gradle
              graalvmPackages.graalvm-ce

              # In-process audio output. cpal links libasound through
              # pkg-config, which is what previously pushed the desktop host
              # onto an external ffplay process.
              alsa-lib

              # AMR-NB bit-exact reference decoder. The 3GPP fixed-point
              # oracle `tools/audio/check_amr_reference.py` compares this
              # port's decoder against, sample for sample.
              opencore-amr

              # Archive, binary, database, and resource inspection.
              binutils
              bsdiff
              curl
              diffutils
              file
              ffmpeg
              graphviz
              hexyl
              imagemagick
              jq
              ltrace
              p7zip
              patchelf
              poppler-utils
              pngcheck
              python3
              radare2
              ripgrep
              rizin
              sox
              sqlite
              strace
              timidity
              tree
              unzip
              valgrind
              which
              xxd
              zip

              # Native renderer/audio experimentation.
              SDL2
              SDL2_image
              SDL2_mixer
              SDL2_ttf
              glslang
              shaderc
              vulkan-tools

              # Browser encyclopedia and Rust/WASM renderers.
              binaryen
              chromium
              firefox
              geckodriver
              nodejs
              pnpm
              trunk
              wabt
              wasm-bindgen-cli
              wasm-pack
              wasm-tools
              wasmtime

              # Workspace utilities.
              git
              just
              nixfmt
            ];

            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath libraries;
            JAVA_HOME = "${pkgs.jdk17_headless}";
            PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH = "${pkgs.chromium}/bin/chromium";
            FIREFOX_EXECUTABLE_PATH = "${pkgs.firefox}/bin/firefox";
            GECKODRIVER_EXECUTABLE_PATH = "${pkgs.geckodriver}/bin/geckodriver";
            PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD = "1";
            RUST_BACKTRACE = "1";

            shellHook = ''
              echo "S.T.A.L.K.E.R. Mobile development environment"
              echo "  build:     just build (downloads resources automatically)"
              echo "  classify:  python3 tools/corpus/classify.py"
              echo "  catalog:   python3 tools/corpus/catalog_resources.py"
              echo "  decompile: tools/corpus/decompile.sh"
              echo "  test:      cargo test --workspace"
              echo "  website:   just site-build"
              echo "  all checks: just check"
            '';
          };
        }
      );

      formatter = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { inherit system; };
        in
        pkgs.writeShellApplication {
          name = "stalker-nix-format";
          runtimeInputs = [ pkgs.nixfmt ];
          text = ''
            if [ "$#" -eq 0 ]; then
              nixfmt flake.nix
            else
              nixfmt "$@"
            fi
          '';
        }
      );
    };
}
