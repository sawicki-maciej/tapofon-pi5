{ config, lib, pkgs, ... }:
let
  app = pkgs.callPackage ./package.nix { };
  local = "/var/lib/tapofon-local";
  tools = with pkgs; [ coreutils gnugrep gnused util-linux bluez bluez-alsa mpc cifs-utils systemd ];
  script = name: pkgs.writeShellApplication {
    inherit name;
    runtimeInputs = tools;
    text = builtins.readFile (../scripts + "/${name}");
  };
  generator = pkgs.writeShellScript "tapofon-mount-generator" ''
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    ${builtins.readFile ../scripts/mount-generator}
  '';
in {
  # The locked package builds the daemon and the ALSA plugin but omits
  # the PCM discovery tool used by the player and the reconnect timer.
  nixpkgs.overlays = [
    (_: prev: {
      bluez-alsa = prev.bluez-alsa.overrideAttrs (old: {
        configureFlags = old.configureFlags ++ [ "--enable-cli" ];
        postInstall = (old.postInstall or "") + ''
          test -x "$out/bin/bluealsa-cli"
        '';
      });
    })
  ];
  system.stateVersion = "26.05";
  image.baseName = lib.mkForce "tapofon-rpi5";
  sdImage.compressImage = true;
  nix.settings.experimental-features = [ "nix-command" "flakes" ];
  boot.loader.raspberry-pi.configurationLimit = 3;
  services.journald.extraConfig = "SystemMaxUse=64M";
  time.timeZone = "Europe/Warsaw";
  environment.variables.MPD_HOST = "127.0.0.1";
  hardware.raspberry-pi.config.all.dt-overlays."spi0-1cs" = {
    enable = true;
    params.cs0_pin = { enable = true; value = 5; };
  };
  boot.kernelModules = [ "spidev" "cifs" ];
  boot.supportedFilesystems = { cifs = true; zfs = false; };
  networking.networkmanager.enable = true;
  networking.useDHCP = false;
  services.avahi = {
    enable = true;
    openFirewall = true;
    publish = { enable = true; addresses = true; };
  };
  services.openssh = {
    enable = true;
    authorizedKeysInHomedir = true;
    settings = {
      PermitRootLogin = "prohibit-password";
      PasswordAuthentication = false;
      KbdInteractiveAuthentication = false;
    };
  };
  # Provision the first SSH public key from the FAT partition.
  systemd.services.tapofon-seed = {
    wantedBy = [ "multi-user.target" ];
    before = [ "sshd.service" "NetworkManager.service" ];
    after = [ "local-fs.target" ];
    unitConfig.RequiresMountsFor = "/boot/firmware";
    serviceConfig.Type = "oneshot";
    path = [ pkgs.coreutils pkgs.openssh ];
    script = builtins.readFile ../scripts/seed;
  };
  environment.systemPackages = tools ++ [
    app (script "tapofon-setup") (script "tapofon-check")
    pkgs.alsa-utils pkgs.nano pkgs.iw pkgs.usbutils
  ];
  users.users.tapofon = {
    isSystemUser = true;
    group = "tapofon";
    extraGroups = [ "spi" "dialout" "audio" ];
  };
  users.groups.tapofon = {};
  services.udev.extraRules = ''
    SUBSYSTEM=="spidev", KERNEL=="spidev0.0", MODE="0660", GROUP="spi"
  '';
  systemd.tmpfiles.rules = [
    "d ${local} 0755 root root -"
    "d ${local}/bookmarks 0700 tapofon tapofon -"
    "d /srv/tapofon 0755 root root -"
    "d /srv/tapofon/nas 0755 root root -"
  ];
  systemd.generators.tapofon-nas = generator;
  hardware.bluetooth = { enable = true; powerOnBoot = true; };
  hardware.alsa = { enable = true; enableBluetooth = true; };
  services.dbus.packages = [ pkgs.bluez-alsa ];
  systemd.services.bluealsa = {
    after = [ "bluetooth.service" ];
    wants = [ "bluetooth.service" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      ExecStart = [ "" "${pkgs.bluez-alsa}/bin/bluealsa -p a2dp-source --keep-alive=3" ];
      Restart = "on-failure";
      RestartSec = 4;
    };
  };
  services.mpd = {
    enable = true;
    openFirewall = false;
    settings = {
      music_directory = "/srv/tapofon";
      bind_to_address = "127.0.0.1";
      port = 6600;
      auto_update = false;
      restore_paused = true;
      state_file = "/run/mpd/state";
      zeroconf_enabled = false;
      audio_output = [{
        type = "alsa";
        name = "Edifier D12";
        device = "bluealsa:DEV=00:00:00:00:00:00,PROFILE=a2dp";
        mixer_type = "software";
      }];
    };
  };
  systemd.services.mpd = {
    after = [ "bluealsa.service" "srv-tapofon-nas.automount" ];
    serviceConfig = { Restart = "on-failure"; RestartSec = 4; };
    postStart = ''
      export MPD_HOST=127.0.0.1
      ${pkgs.coreutils}/bin/timeout 5 ${pkgs.mpc}/bin/mpc volume 25 >/dev/null
    '';
    preStart = lib.mkAfter ''
      # Never restore a queue or a stale volume after a restart.
      rm -f /run/mpd/state
      if [[ -s ${local}/speaker ]]; then
        mac=$(<${local}/speaker)
        [[ $mac =~ ^([A-F0-9]{2}:){5}[A-F0-9]{2}$ ]] || exit 1
        ${pkgs.gnused}/bin/sed -i "s/DEV=00:00:00:00:00:00/DEV=$mac/" /run/mpd/mpd.conf
      fi
    '';
  };
  systemd.services.tapofon-connect = {
    after = [ "bluetooth.service" "bluealsa.service" ];
    unitConfig.ConditionPathExists = "${local}/speaker";
    path = tools;
    serviceConfig = { Type = "oneshot"; TimeoutStartSec = "25s"; };
    script = builtins.readFile ../scripts/connect;
  };
  systemd.timers.tapofon-connect = {
    wantedBy = [ "timers.target" ];
    timerConfig = { OnBootSec = "10s"; OnUnitInactiveSec = "15s"; AccuracySec = "1s"; };
  };
  systemd.services.tapofon = {
    wantedBy = [ "multi-user.target" ];
    wants = [ "mpd.service" "bluealsa.service" ];
    after = [ "mpd.service" "bluealsa.service" ];
    path = tools;
    serviceConfig = {
      User = "tapofon";
      ExecStart = "${app}/bin/tapofon run";
      Restart = "on-failure";
      RestartSec = 5;
      PrivateTmp = true;
      NoNewPrivileges = true;
      ProtectHome = true;
      ProtectSystem = "strict";
    };
    unitConfig = {
      ConditionPathExists = "${local}/cards.json";
      StartLimitIntervalSec = 0;
    };
  };
  systemd.services.tapofon-bookmarks = {
    wantedBy = [ "multi-user.target" ];
    wants = [ "mpd.service" ];
    after = [ "mpd.service" ];
    unitConfig.StartLimitIntervalSec = 0;
    serviceConfig = {
      User = "tapofon";
      ExecStart = "${app}/bin/tapofon bookmarks";
      Restart = "always";
      RestartSec = 4;
      PrivateTmp = true;
      NoNewPrivileges = true;
      ProtectHome = true;
      ProtectSystem = "strict";
      ReadWritePaths = [ "${local}/bookmarks" ];
      UMask = "0077";
    };
  };
  systemd.services.tapofon-paneld = {
    path = [ pkgs.coreutils pkgs.ffmpeg-headless ];
    wantedBy = [ "multi-user.target" ];
    after = [ "mpd.service" ];
    wants = [ "mpd.service" ];
    unitConfig = {
      ConditionPathExists = "${local}/panel";
      StartLimitIntervalSec = 0;
    };
    serviceConfig = {
      User = "tapofon";
      ExecStart = "${app}/bin/tapofon panel";
      Restart = "always";
      RestartSec = 4;
      PrivateTmp = true;
      NoNewPrivileges = true;
      ProtectHome = true;
      ProtectSystem = "strict";
    };
  };
}
