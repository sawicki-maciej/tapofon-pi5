#!/usr/bin/env bash
# Evaluate the pinned hardware and services as one JSON document.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/device
select_device
[[ $(device_nix eval .networking.hostName --raw) == tapofon ]]
select_device bench-1
[[ $(device_nix eval .networking.hostName --raw) == bench-1 ]]
select_device player-1 examples/devices.json
[[ $(device_nix eval .services.tapofon.cardRemovalMs --json) == 1500 ]]
select_device player-2 examples/devices.json
device_nix eval "" --json --apply '
  c: {
    inherit (c.networking) hostName;
    delay = c.environment.etc."tapofon/card-removal-ms".text;
    inherit (c.sdImage) firmwarePartitionName;
    overlay = c.hardware.raspberry-pi.config.all.dt-overlays."spi0-1cs";
    mpd = c.services.mpd.settings;
    ssh = c.services.openssh.settings;
    inherit (c.services.openssh) authorizedKeysFiles authorizedKeysCommand startWhenNeeded;
    sshCondition = c.systemd.services.sshd.unitConfig.ConditionFileNotEmpty;
    fat = c.fileSystems."/boot/firmware".options;
    seed = c.systemd.services.tapofon-seed.before;
    wifi = c.networking.networkmanager.enable;
    ports = c.networking.firewall.allowedTCPPorts;
    tailscale = {
      inherit (c.services.tailscale) enable openFirewall authKeyFile disableTaildrop;
      state = c.systemd.services.tailscaled.unitConfig.ConditionPathIsDirectory;
      pending = c.systemd.services.tapofon-enroll.unitConfig.ConditionFileNotEmpty;
      enroll = c.systemd.services.tapofon-enroll.serviceConfig;
    };
    groups = c.users.users.tapofon.extraGroups;
    mpdGroups = c.users.users.mpd.extraGroups;
    audioFlags = (builtins.head (builtins.filter
      (pkg: (pkg.pname or "") == "bluez-alsa") c.systemd.services.tapofon.path)).configureFlags;
    audio = c.systemd.services.bluealsa.serviceConfig.ExecStart;
    connect = c.systemd.services.tapofon-connect.serviceConfig;
    player = c.systemd.services.tapofon.serviceConfig.User;
    panelPath = c.systemd.services.tapofon-paneld.environment.PATH;
    bookmarks = c.systemd.services.tapofon-bookmarks.serviceConfig;
    panel = c.systemd.services.tapofon-paneld.serviceConfig.User;
  }
' | python3 -c '
import json,sys
c=json.load(sys.stdin)
assert c["hostName"]=="player-2"
assert c["delay"]=="2500\n"
assert c["firmwarePartitionName"]=="FIRMWARE"
cs=c["overlay"]["params"]["cs0_pin"]
assert c["overlay"]["enable"] and cs["enable"] and cs["value"]==5
assert c["mpd"]["music_directory"]=="/srv/tapofon"
assert c["mpd"]["bind_to_address"]=="127.0.0.1"
assert c["mpd"]["state_file"]=="/run/mpd/state"
ssh=c["ssh"]
assert ssh["AllowUsers"] == ["root"] and ssh["PermitRootLogin"] == "prohibit-password"
assert ssh["AuthenticationMethods"] == "publickey" and ssh["PubkeyAuthentication"]
assert not ssh["PasswordAuthentication"] and not ssh["KbdInteractiveAuthentication"]
assert c["authorizedKeysFiles"] == [c["sshCondition"]] == ["/root/.ssh/authorized_keys"]
assert c["authorizedKeysCommand"] == "none" and not c["startWhenNeeded"]
assert c["ports"] == [22] and c["wifi"] and "umask=0077" in c["fat"]
assert {"sshd.service","NetworkManager.service","tailscaled.service"}.issubset(c["seed"])
ts=c["tailscale"]
assert ts["enable"] and ts["disableTaildrop"] and not ts["openFirewall"]
assert ts["authKeyFile"] is None
assert ts["state"] == "/var/lib/tapofon-local/tailscale"
assert ts["pending"] == ["|" + ts["state"] + "/" + key for key in ("auth.key", "auth-ssh.key")]
assert ts["enroll"]["Restart"] == "on-failure" and ts["enroll"]["TimeoutStartSec"] == "45s"
assert {"spi","audio","dialout"}.issubset(c["groups"])
assert "audio" in c["mpdGroups"]
assert "--enable-cli" in c["audioFlags"]
assert "a2dp-source" in " ".join(c["audio"])
# The link and the MPD output must use the same rate.
assert "--a2dp-force-audio-cd" in c["audio"][-1].split()
assert [o["format"] for o in c["mpd"]["audio_output"]] == ["44100:16:2"]
assert c["connect"]["RuntimeDirectory"] == "tapofon-connect"
assert c["connect"]["RuntimeDirectoryPreserve"] is True
assert c["player"]==c["panel"]=="tapofon"
assert "ffmpeg-headless" in c["panelPath"]
assert c["bookmarks"]["User"] == "tapofon"
assert c["bookmarks"]["ReadWritePaths"] == ["/var/lib/tapofon-local/bookmarks"]
assert c["bookmarks"]["ExecStart"].endswith("/bin/tapofon bookmarks")
print("NixOS configuration checks passed")
'

tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
select_device test-unit "$tmp/devices.json"
for delay in 499 10001 '"1500"'; do
  printf '{"test-unit":{"cardRemovalMs":%s}}\n' "$delay" > "$profile_file"
  if device_nix eval .services.tapofon.cardRemovalMs --json > "$tmp/value" 2> "$tmp/log"; then
    echo "Unexpected acceptance of $delay" >&2
    exit 1
  fi
  grep -q 'cardRemovalMs' "$tmp/log"
done
echo 'Device name, profile selection and timing limits passed'
