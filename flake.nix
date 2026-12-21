{
  description = "Tapofon NFC album player for Raspberry Pi 5";
  inputs.rpi.url = "github:nvmd/nixos-raspberrypi/3b89730ac5a2db89858efe45952c3fe4ca8e7b8b";

  # Public, declarative build settings. Never put device state here.
  inputs.profiles = { url = "path:./profiles"; flake = false; };

  outputs = { self, rpi, profiles }:
    let
      inherit (rpi.inputs) nixpkgs;
      inherit (nixpkgs) lib;
      linux = lib.genAttrs [ "aarch64-linux" "x86_64-linux" ];
      devices = builtins.fromJSON (builtins.readFile (profiles + "/devices.json"));
      mkPlayer = name: settings:
        if builtins.match "[a-z]([a-z0-9-]{0,61}[a-z0-9])?" name == null then
          throw "Invalid Tapofon device name"
        else rpi.lib.nixosSystem {
          modules = [
            rpi.nixosModules.raspberry-pi-5.base
            rpi.nixosModules.raspberry-pi-5.bluetooth
            rpi.nixosModules.sd-image
            ./nix/pi.nix
            ./nix/device.nix
            {
              networking.hostName = name;
              services.tapofon = settings;
            }
          ];
        };
      players = lib.mapAttrs mkPlayer devices;
    in {
      nixosConfigurations = players;
      packages = linux (system: {
        default = self.packages.${system}.tapofon;
        tapofon = nixpkgs.legacyPackages.${system}.callPackage ./nix/package.nix { };
      } // lib.optionalAttrs (players ? tapofon) {
        sdImage = players.tapofon.config.system.build.sdImage;
      });
      checks = linux (system: { inherit (self.packages.${system}) tapofon; });
      devShells = linux (system:
        let pkgs = nixpkgs.legacyPackages.${system};
        in {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo rustc clippy rustfmt shellcheck mpd mpc ffmpeg-headless
              openssh python3 zstd systemd jq networkmanager
            ];
          };
        });
    };
}
