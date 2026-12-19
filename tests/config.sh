#!/usr/bin/env bash
# Evaluate the pinned hardware and services as one JSON document.
set -euo pipefail
cd "$(dirname "$0")/.."
TAPOFON_HOSTNAME=bench-1 nix eval --impure --json .#nixosConfigurations.tapofon.config --apply '
  c: {
    inherit (c.networking) hostName;
    inherit (c.sdImage) firmwarePartitionName;
    overlay = c.hardware.raspberry-pi.config.all.dt-overlays."spi0-1cs";
    mpd = c.services.mpd.settings;
    ssh = c.services.openssh.settings.PasswordAuthentication;
    groups = c.users.users.tapofon.extraGroups;
    mpdGroups = c.users.users.mpd.extraGroups;
    audioFlags = (builtins.head (builtins.filter
      (pkg: (pkg.pname or "") == "bluez-alsa") c.systemd.services.tapofon.path)).configureFlags;
    audio = c.systemd.services.bluealsa.serviceConfig.ExecStart;
    player = c.systemd.services.tapofon.serviceConfig.User;
    panel = c.systemd.services.tapofon-paneld.serviceConfig.User;
  }
' | python3 -c '
import json,sys
c=json.load(sys.stdin)
assert c["hostName"]=="bench-1"
assert c["firmwarePartitionName"]=="FIRMWARE"
cs=c["overlay"]["params"]["cs0_pin"]
assert c["overlay"]["enable"] and cs["enable"] and cs["value"]==5
assert c["mpd"]["music_directory"]=="/srv/tapofon"
assert c["mpd"]["bind_to_address"]=="127.0.0.1"
assert c["mpd"]["state_file"]=="/run/mpd/state"
assert c["ssh"] is False
assert {"spi","audio","dialout"}.issubset(c["groups"])
assert "audio" in c["mpdGroups"]
assert "--enable-cli" in c["audioFlags"]
assert "a2dp-source" in " ".join(c["audio"])
assert c["player"]==c["panel"]=="tapofon"
print("NixOS configuration checks passed")
'
