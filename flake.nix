{
  description = "S.T.A.L.K.E.R. Mobile decompilation, resource analysis, and Linux port environment";

  # Pinned to the rev flake.lock already held; tracking the moving
  # `nixos-unstable` branch re-downloaded a fresh nixpkgs + rustc/clang/llvm
  # closure (several GB) on every branch bump. Bump deliberately, together with
  # the sibling decomp flakes, so the projects share one toolchain closure.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/1559d3daa3ecc813a650b79375ea61b6741b8746";

  outputs =
    { nixpkgs, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
    in
    {
      devShells = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { inherit system; };
          runtimeLibraries = with pkgs; [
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

            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibraries;
            JAVA_HOME = "${pkgs.jdk17_headless}";
            RUST_BACKTRACE = "1";

            shellHook = ''
              echo "S.T.A.L.K.E.R. Mobile development environment"
              echo "  classify:  python3 tools/classify.py"
              echo "  catalog:   python3 tools/catalog_resources.py"
              echo "  decompile: tools/decompile.sh"
              echo "  test:      (cd port && cargo test)"
              echo "  website:   just site-build"
              echo "  all checks: just check"
            '';
          };
        }
      );

      formatter = forAllSystems (system: (import nixpkgs { inherit system; }).nixfmt);
    };
}
