{ config, lib, pkgs, ... }:
let
  state = "/var/lib/tapofon-local/tailscale";
  keys = "/root/.ssh/authorized_keys";
  setup = pkgs.writeShellApplication {
    name = "tapofon-setup";
    runtimeInputs = with pkgs; [ coreutils systemd jq config.services.tailscale.package ];
    text = builtins.readFile ../scripts/tapofon-setup;
  };
in {
  environment.systemPackages = [ setup ];
  networking.networkmanager.enable = true;
  networking.useDHCP = false;
  boot.kernelModules = [ "cfg80211" ];
  services.avahi = {
    enable = true;
    openFirewall = true;
    publish = { enable = true; addresses = true; };
  };

  # Ship the offline helper alone. The computer supplies all per-device data.
  sdImage.populateFirmwareCommands = lib.mkAfter ''
    cp ${../tools/prepare.py} ./firmware/prepare.py
  '';
  # Retain the pinned Pi module's automount and restrict FAT access on the Pi.
  fileSystems."/boot/firmware".options = lib.mkOverride 40 [
    "noatime" "noauto" "x-systemd.automount" "x-systemd.idle-timeout=1min"
    "umask=0077" "nodev" "nosuid" "noexec"
  ];

  services.openssh = {
    enable = true;
    authorizedKeysFiles = lib.mkForce [ keys ];
    settings = {
      AllowUsers = [ "root" ];
      PermitRootLogin = "prohibit-password";
      AuthenticationMethods = "publickey";
      PubkeyAuthentication = true;
      PasswordAuthentication = false;
      KbdInteractiveAuthentication = false;
    };
  };
  systemd.services.sshd.unitConfig.ConditionFileNotEmpty = keys;
  systemd.services.tapofon-seed = {
    description = "Import private first-boot settings from FIRMWARE";
    wantedBy = [ "multi-user.target" ];
    before = [ "sshd.service" "NetworkManager.service" "tailscaled.service" ];
    after = [ "local-fs.target" ];
    unitConfig.RequiresMountsFor = "/boot/firmware";
    serviceConfig = { Type = "oneshot"; TimeoutStartSec = "30s"; UMask = "0077"; };
    path = [ pkgs.coreutils pkgs.openssh pkgs.networkmanager pkgs.iw setup ];
    script = builtins.readFile ../scripts/seed;
  };

  # Stay off the tailnet until the owner explicitly requests enrollment.
  # Keep the secret out of the Nix store, command line and systemd environment.
  services.tailscale = {
    enable = true;
    disableTaildrop = true;
    disableUpstreamLogging = true;
    openFirewall = false;
  };
  systemd.services.tailscaled.unitConfig.ConditionPathIsDirectory = state;
  systemd.timers.tapofon-enroll = {
    wantedBy = [ "timers.target" ];
    timerConfig.OnBootSec = "15s";
  };
  systemd.services.tapofon-enroll = {
    description = "Join Tailscale with a pending one-off auth key";
    after = [ "tapofon-seed.service" "tailscaled.service" ];
    wants = [ "tailscaled.service" ];
    unitConfig.ConditionFileNotEmpty = [ "|${state}/auth.key" "|${state}/auth-ssh.key" ];
    path = [ pkgs.coreutils pkgs.jq config.services.tailscale.package ];
    script = builtins.readFile ../scripts/enroll;
    serviceConfig = {
      Type = "oneshot";
      TimeoutStartSec = "45s";
      Restart = "on-failure";
      RestartSec = "60s";
      UMask = "0077";
      NoNewPrivileges = true;
      ProtectHome = true;
      ProtectSystem = "strict";
      ReadWritePaths = [ state ];
      PrivateTmp = true;
    };
  };
}
