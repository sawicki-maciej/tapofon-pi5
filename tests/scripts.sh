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
grep -q '^Options=.*,rsize=65536,' "$mount"
grep -Fxq 'StartLimitIntervalSec=0' "$mount"
! grep -q 'example-only' "$mount" || exit 1
[[ -f "$t/out/multi-user.target.wants/srv-tapofon-nas.automount" ]]
if command -v systemd-analyze >/dev/null; then
  systemd-analyze verify "$mount" "$t/out/srv-tapofon-nas.automount"
fi
echo '//nas.example/Music,foo' > "$t/config/share"
if bash "$t/gen" "$t/out"; then exit 1; fi
echo "OK - SMB generator"
python3 -I tests/access.py

mkdir -p "$t/bin"
export CALLS="$t/calls"
for tool in systemctl bluetoothctl mpc bluealsa-cli; do
  cat > "$t/bin/$tool" <<'STUB'
#!/usr/bin/env bash
echo "${0##*/} $*" >> "$CALLS"
if [[ ${0##*/} == bluealsa-cli ]]; then echo "${PCM:-}"; fi
if [[ ${0##*/} == mpc && $* == *' current' ]]; then echo "${CURRENT:-}"; fi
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
mkdir -p "$t"/{run,slow,music/nas}
sed -e "s|/var/lib/tapofon-local|$t/device|g" -e "s|/run/tapofon-connect|$t/run|g" \
  -e "s|/srv/tapofon/|$t/music/|g" scripts/connect > "$t/connect"
: > "$CALLS"
bash "$t/connect"
grep -Fxq 'mpc stop' "$CALLS"
grep -Fq 'connect 00:00:5E:00:53:01' "$CALLS"
: > "$CALLS"
PCM=/org/bluealsa/hci0/dev_00_00_5E_00_53_01/a2dpsrc/sink bash "$t/connect"
! grep -Eq 'bluetoothctl|mpc (play|stop)' "$CALLS" || exit 1
# Check of the playing file. An error stops at once. A missing answer stops
# only on the second run in a row, and an answer in between starts over.
: > "$t/music/nas/01.flac"
cat > "$t/slow/timeout" <<'STUB'
#!/usr/bin/env bash
# Stand in for a path check that gets no answer within its limit.
[[ " $* " != *' stat '* ]] || exit 124
[[ $1 != -k ]] || shift 2
shift
exec "$@"
STUB
chmod +x "$t/slow/timeout"
export PCM=/org/bluealsa/hci0/dev_00_00_5E_00_53_01/a2dpsrc/sink
check() {
  : > "$CALLS"
  CURRENT=$1 PATH="${2:+$t/slow:}$PATH" bash "$t/connect" > /dev/null
}
stopped() { grep -Fxq 'mpc stop' "$CALLS"; }
check nas/01.flac
! stopped || exit 1
check nas/01.flac unanswered
! stopped || exit 1
[[ -e $t/run/slow ]]
check nas/01.flac
! stopped || exit 1
[[ ! -e $t/run/slow ]]
check nas/01.flac unanswered
! stopped || exit 1
check nas/01.flac unanswered
stopped
[[ ! -e $t/run/slow ]]
check nas/missing.flac
stopped
! grep -q bluetoothctl "$CALLS" || exit 1
unset PCM
source scripts/device
select_device
[[ $device == tapofon && $output_dir == dist ]]
select_device player-2 examples/devices.json
[[ $device == player-2 && $output_dir == dist/player-2 && $profile_file == examples/devices.json ]]
for invalid in invalid.example 1unit -bad bad- path/name "host name" "bad'quote" "$(printf '%064d' 0 | tr 0 a)"; do
  if select_device "$invalid" 2>/dev/null; then exit 1; fi
done
echo 'OK - private setup, speaker loss and recovery, path check, hostname validation'
