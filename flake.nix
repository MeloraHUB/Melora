{
  description = "Melora — independent native Spotify client";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      pkgsFor = system: nixpkgs.legacyPackages.${system};
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;

      meloraFor = system:
        let
          pkgs = pkgsFor system;
          inherit (pkgs) lib;
          runtimeLibs = with pkgs; [
            alsa-lib
            fontconfig
            freetype
            libGL
            libX11
            libXcursor
            libXi
            libXinerama
            libXrandr
            libxkbcommon
            openssl
            vulkan-loader
            wayland
            zlib
            zstd
          ];
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = "melora";
          inherit version;
          src = self;

          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "--workspace" ];
          doCheck = false;
          # The build has no repository to ask.
          env.RUSTIFY_COMMIT = self.shortRev or self.dirtyShortRev or "";

          nativeBuildInputs = with pkgs; [
            pkg-config
            makeWrapper
          ];
          buildInputs = with pkgs; [
            alsa-lib
            fontconfig
            freetype
            libGL
            libX11
            libxkbcommon
            openssl
            vulkan-loader
            wayland
            zlib
            zstd
          ];

          postInstall = ''
            install -Dm644 packaging/linux/hicolor/scalable/apps/melora.svg \
              $out/share/icons/hicolor/scalable/apps/melora.svg
            install -Dm644 packaging/linux/io.github.melorahub.Melora.desktop \
              $out/share/applications/io.github.melorahub.Melora.desktop
            install -Dm644 packaging/linux/io.github.melorahub.Melora.metainfo.xml \
              $out/share/metainfo/io.github.melorahub.Melora.metainfo.xml
            install -Dm644 LICENSE $out/share/licenses/melora/LICENSE
            install -Dm644 ATTRIBUTION.md $out/share/doc/melora/ATTRIBUTION.md
            install -Dm644 crates/rustify-playplay/src/data/NOTICE.md \
              $out/share/licenses/melora/PLAYPLAY_NOTICE.md

            wrapProgram $out/bin/melora \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
          '';

          meta = with lib; {
            description = "Independent native Spotify client with a Liquid Glass UI";
            homepage = "https://github.com/MeloraHUB/Melora";
            license = with licenses; [ mit cc-by-nc-sa-40 ];
            platforms = platforms.linux;
            mainProgram = "melora";
          };
        };
    in
    {
      packages = forAllSystems (system:
        let melora = meloraFor system;
        in {
          default = melora;
          inherit melora;
        });

      apps = forAllSystems (system:
        let melora = meloraFor system;
        in {
          default = {
            type = "app";
            program = "${melora}/bin/melora";
          };
        });

      devShells = forAllSystems (system:
        let
          pkgs = pkgsFor system;
          melora = meloraFor system;
        in {
          default = pkgs.mkShell {
            inputsFrom = [ melora ];
          };
        });

      overlays.default = final: prev: {
        melora = meloraFor final.stdenv.hostPlatform.system;
      };
    };
}
