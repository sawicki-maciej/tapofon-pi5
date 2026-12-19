{
  description = "Tapofon NFC album player for Raspberry Pi 5";
  inputs.rpi.url = "github:nvmd/nixos-raspberrypi/3b89730ac5a2db89858efe45952c3fe4ca8e7b8b";

  outputs = { self, rpi }:
    let
      inherit (rpi.inputs) nixpkgs;
      inherit (nixpkgs) lib;
      linux = lib.genAttrs [ "aarch64-linux" "x86_64-linux" ];
      # Pure builds always use the generic default. Only the optional,
      # non-secret build parameter needs --impure.
      hostname = builtins.getEnv "TAPOFON_HOSTNAME";
      pi = rpi.lib.nixosSystem {
        modules = [
          rpi.nixosModules.raspberry-pi-5.base
          rpi.nixosModules.raspberry-pi-5.bluetooth
          rpi.nixosModules.sd-image
          ./nix/pi.nix
          { networking.hostName = if hostname == "" then "tapofon" else hostname; }
        ];
      };
    in {
      nixosConfigurations.tapofon = pi;
      packages = linux (system: {
        default = self.packages.${system}.tapofon;
        tapofon = nixpkgs.legacyPackages.${system}.callPackage ./nix/package.nix { };
        sdImage = pi.config.system.build.sdImage;
      });
      checks = linux (system: { inherit (self.packages.${system}) tapofon; });
      devShells = linux (system:
        let pkgs = nixpkgs.legacyPackages.${system};
        in {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo rustc clippy rustfmt shellcheck mpd mpc ffmpeg-headless
              openssh python3 zstd systemd
            ];
          };
        });
    };
}
