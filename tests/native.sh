#!/usr/bin/env bash
# Run after build-image on the ARM64 builder. Resolve the actual service paths
# from the same Nix configuration, including any public hostname override.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -m) == aarch64 ]]
source scripts/device
select_device "$@"
config=$(device_nix eval "" --json --apply '
  c: {
    system = c.system.build.toplevel.outPath;
    sshd = c.services.openssh.package.outPath + "/bin/sshd";
    sshConfig = c.environment.etc."ssh/sshd_config".source.outPath;
    firmware = c.hardware.firmware.outPath;
    panelPath = c.systemd.services.tapofon-paneld.environment.PATH;
    player = c.systemd.services.tapofon.serviceConfig.ExecStart;
    mpd = c.systemd.services.mpd.serviceConfig;
  }')
system=$(jq -er '.system' <<< "$config")
for tool in tapofon tapofon-setup tapofon-check bluealsa bluealsa-cli bluetoothctl mpc nmcli mount.cifs tailscale; do
  test -x "$system/sw/bin/$tool" || { echo "Missing system tool $tool" >&2; exit 1; }
done
# Parse the deployed SSH configuration without opening a listening socket.
sshd=$(jq -er '.sshd' <<< "$config")
ssh_config=$(jq -er '.sshConfig' <<< "$config")
# OpenSSH 10.6 prints mixed-case keywords. Keep key paths and users case-sensitive.
effective=$("$sshd" -G -f "$ssh_config" | awk '{$1=tolower($1); print}')
for rule in 'allowusers root' 'authenticationmethods publickey' 'pubkeyauthentication yes' \
            'authorizedkeysfile /root/.ssh/authorized_keys' 'passwordauthentication no' \
            'kbdinteractiveauthentication no' 'authorizedkeyscommand none'; do
  grep -Fx "$rule" <<< "$effective" || { echo "Missing SSH rule $rule" >&2; exit 1; }
done
firmware=$(jq -er '.firmware' <<< "$config")
compgen -G "$firmware/lib/firmware/brcm/brcmfmac43455-sdio.bin*" ||
  { echo 'Missing onboard Wi-Fi firmware' >&2; exit 1; }
PATH="$system/sw/bin:$PATH" python3 -I tests/access.py
help=$("$system/sw/bin/tailscale" up --help 2>&1)
for flag in --auth-key file: --timeout --accept-dns --accept-routes --ssh; do
  grep -Fq -- "$flag" <<< "$help" || { echo "Missing Tailscale option $flag" >&2; exit 1; }
done
"$system/sw/bin/bluealsa-cli" --help | grep -F list-pcms
panel_path=$(jq -er '.panelPath' <<< "$config")
decoder=$(PATH="$panel_path" command -v ffmpeg)
test -x "$decoder"
player=$(jq -er '.player | split(" ")[0]' <<< "$config")
mpd=$(jq -er '.mpd.ExecStart[-1] | split(" ")[0]' <<< "$config")
pre=$(jq -er '.mpd.ExecStartPre[0]' <<< "$config")
post=$(jq -er '.mpd.ExecStartPost[0]' <<< "$config")
"$player" --help
"$mpd" --version
TAPOFON_FFMPEG="$decoder" TAPOFON_BIN="$player" TAPOFON_MPD="$mpd" TAPOFON_PRE="$pre" TAPOFON_POST="$post" bash tests/playback.sh
