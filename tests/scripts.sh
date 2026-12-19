#!/usr/bin/env bash
# No root, no network and no device files. Rewrite fixed production paths in temporary copies.
set -euo pipefail
cd "$(dirname "$0")/.."
for file in scripts/*; do bash -n "$file"; done
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
mkdir -p "$t"/{out,config,boot,root}
sed "s|/var/lib/tapofon-local|$t/config|g" scripts/mount-generator > "$t/gen"
bash "$t/gen" "$t/out"
[[ ! -e "$t/out/srv-tapofon-nas.mount" ]]
echo '//nas.example/Music' > "$t/config/share"
echo 'password=example-only' > "$t/config/smb"
bash "$t/gen" "$t/out"
mount="$t/out/srv-tapofon-nas.mount"
grep -Fxq 'What=//nas.example/Music' "$mount"
grep -q '^Options=ro,nosuid,nodev,noexec,' "$mount"
! grep -q 'example-only' "$mount" || exit 1
[[ -f "$t/out/multi-user.target.wants/srv-tapofon-nas.automount" ]]
if command -v systemd-analyze >/dev/null; then
  systemd-analyze verify "$mount" "$t/out/srv-tapofon-nas.automount"
fi
echo '//nas.example/Music,foo' > "$t/config/share"
if bash "$t/gen" "$t/out"; then exit 1; fi
sed -e "s|/boot/firmware|$t/boot|g" -e "s|/root/.ssh|$t/root/.ssh|g" \
    -e "s|/etc/NetworkManager|$t/nm|g" scripts/seed > "$t/seed"
ssh-keygen -q -t ed25519 -N '' -f "$t/key"
cp "$t/key" "$t/boot/tapofon.pub"
if bash "$t/seed" 2>/dev/null; then exit 1; fi
[[ ! -e "$t/root/.ssh/authorized_keys" ]]
cp "$t/key.pub" "$t/boot/tapofon.pub"
cp examples/tapofon.nmconnection.example "$t/boot/tapofon.nmconnection"
bash "$t/seed"
cmp "$t/key.pub" "$t/root/.ssh/authorized_keys"
[[ ! -e $t/boot/tapofon.nmconnection ]]
[[ $(stat -c %a "$t/nm/system-connections/tapofon.nmconnection") == 600 ]]
echo invalid > "$t/boot/tapofon.pub"
bash "$t/seed"
cmp "$t/key.pub" "$t/root/.ssh/authorized_keys"
echo "OK - SMB generator, public key and Wi-Fi import"
[[ $(stat -c %a "$t/root/.ssh/authorized_keys") == 600 ]]
mv "$t/root/.ssh/authorized_keys" "$t/saved"
cat "$t/key.pub" "$t/key.pub" > "$t/boot/tapofon.pub"
if bash "$t/seed"; then exit 1; fi
[[ ! -e "$t/root/.ssh/authorized_keys" ]]

mkdir -p "$t/bin"
export CALLS="$t/calls"
for tool in systemctl bluetoothctl mpc bluealsa-cli; do
  cat > "$t/bin/$tool" <<'STUB'
#!/usr/bin/env bash
echo "${0##*/} $*" >> "$CALLS"
if [[ ${0##*/} == bluealsa-cli ]]; then echo "${PCM:-}"; fi
STUB
  chmod +x "$t/bin/$tool"
done
export PATH="$t/bin:$PATH"
# The literal variable name is replaced only in the temporary test copy.
# shellcheck disable=SC2016
sed -e "s|/var/lib/tapofon-local|$t/device|g" -e 's/\$EUID/0/g' scripts/tapofon-setup > "$t/setup"
if bash "$t/setup" <<< 'invalid'; then exit 1; fi
if bash "$t/setup" panel /dev/ttyACM0; then exit 1; fi
bash "$t/setup" <<'INPUT'
00:00:5e:00:53:01
//nas.example/Music
reader
example only,with spaces
INPUT
[[ $(stat -c %a "$t/device/smb") == 600 && $(stat -c %a "$t/device/share") == 600 ]]
grep -Fxq 'password=example only,with spaces' "$t/device/smb"
grep -Fxq '00:00:5E:00:53:01' "$t/device/speaker"
grep -Fxq 'systemctl start srv-tapofon-nas.automount' "$CALLS"
! grep -q 'example only' "$CALLS" || exit 1
sed "s|/var/lib/tapofon-local|$t/device|g" scripts/connect > "$t/connect"
: > "$CALLS"
bash "$t/connect"
grep -Fxq 'mpc stop' "$CALLS"
grep -Fq 'connect 00:00:5E:00:53:01' "$CALLS"
: > "$CALLS"
PCM=/org/bluealsa/hci0/dev_00_00_5E_00_53_01/a2dpsrc/sink bash "$t/connect"
! grep -Eq 'bluetoothctl|mpc (play|stop)' "$CALLS" || exit 1
source scripts/device
select_device
[[ $device == tapofon && $output_dir == dist ]]
select_device player-2 examples/devices.json
[[ $device == player-2 && $output_dir == dist/player-2 && $profile_file == examples/devices.json ]]
for invalid in invalid.example 1unit -bad bad- path/name "host name" "bad'quote" "$(printf '%064d' 0 | tr 0 a)"; do
  if select_device "$invalid" 2>/dev/null; then exit 1; fi
done
echo 'OK - private setup, speaker loss and recovery, hostname validation'
