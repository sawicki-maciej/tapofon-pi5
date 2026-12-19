#!/usr/bin/env bash
# Run after build-image on the ARM64 builder. Resolve the actual service paths
# from the same Nix configuration, including any public hostname override.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -m) == aarch64 ]]
flags=()
if [[ -n ${TAPOFON_HOSTNAME:-} ]]; then flags+=(--impure); fi
config=$(nix --extra-experimental-features 'nix-command flakes' eval \
  --no-update-lock-file "${flags[@]}" --json .#nixosConfigurations.tapofon.config --apply '
  c: {
    system = c.system.build.toplevel.outPath;
    player = c.systemd.services.tapofon.serviceConfig.ExecStart;
    mpd = c.systemd.services.mpd.serviceConfig;
  }')
system=$(jq -er '.system' <<< "$config")
for tool in tapofon tapofon-setup tapofon-check bluealsa bluealsa-cli bluetoothctl mpc nmcli mount.cifs; do
  test -x "$system/sw/bin/$tool"
done
"$system/sw/bin/bluealsa-cli" --help | grep -F list-pcms
player=$(jq -er '.player | split(" ")[0]' <<< "$config")
mpd=$(jq -er '.mpd.ExecStart[-1] | split(" ")[0]' <<< "$config")
pre=$(jq -er '.mpd.ExecStartPre[0]' <<< "$config")
post=$(jq -er '.mpd.ExecStartPost[0]' <<< "$config")
"$player" --help
"$mpd" --version
TAPOFON_BIN="$player" TAPOFON_MPD="$mpd" TAPOFON_PRE="$pre" TAPOFON_POST="$post" bash tests/playback.sh
