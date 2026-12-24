#!/usr/bin/env bash
# Run only on a Linux development machine. Isolate localhost by default.
set -euo pipefail
cd "$(dirname "$0")/.."
bin=${TAPOFON_BIN:-$PWD/target/debug/tapofon}
[[ -x $bin ]] || { echo 'First run cargo build --locked'; exit 1; }
mpd=${TAPOFON_MPD:-$(command -v mpd)}
ffmpeg=${TAPOFON_FFMPEG:-$(command -v ffmpeg)}
net=(--unshare-net)
launcher=(bwrap)
# Ubuntu hosted runners restrict unprivileged user namespace creation. Let the
# runner create only the sandbox, then drop privileges before running the test.
inner=(/bin/bash /tmp/test)
if [[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_ENVIRONMENT:-} == github-hosted ]]; then
  launcher=(sudo -n bwrap)
  inner=(/usr/bin/setpriv --reuid="$(id -u)" --regid="$(id -g)" --clear-groups --no-new-privs "${inner[@]}")
fi
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
cp tests/panel.py "$t/panel.py"
cp tests/media.py "$t/media.py"
mkdir -p "$t"/{local,bin,serial,music/nas/empty,mpd/playlists,run} "$t/music/nas/Łódź"
ffmpeg -nostdin -loglevel error -f lavfi -i 'sine=frequency=440:duration=25' "$t/music/nas/Łódź/01.flac"
cp "$t/music/nas/Łódź/01.flac" "$t/music/nas/Łódź/02.flac"
# Local reference library. Include spaces, tags, a cover file and an embedded picture.
mkdir -p "$t"/{local/bookmarks,music/nas/{Audiobooki/Test,Playlists,Embedded}}
cp "$t/music/nas/Łódź/01.flac" "$t/music/nas/Audiobooki/Test/01.flac"
cp "$t/music/nas/Łódź/01.flac" "$t/music/nas/Audiobooki/Test/02.flac"
printf '#EXTM3U\r\n../Łódź/02.flac\r\n../Łódź/01.flac\r\n../Łódź/02.flac\r\n' > "$t/music/nas/Playlists/Test.m3u8"
printf '../Łódź/01.flac\n../missing.mp3\n' > "$t/music/nas/Playlists/Bad.m3u"
printf '../../outside.mp3\n' > "$t/music/nas/Playlists/Escape.m3u"
ffmpeg -nostdin -loglevel error -f lavfi -i 'color=c=red:s=64x64' -frames:v 1 -threads 1 "$t/music/nas/Łódź/cover.jpg"
ffmpeg -nostdin -loglevel error -f lavfi -i 'sine=frequency=550:duration=45' \
  -i "$t/music/nas/Łódź/cover.jpg" -c:a libmp3lame -c:v copy -map 0:a -map 1:v \
  -metadata title="Żółty liść" -metadata artist="Ćma" -metadata album="Łąka" \
  -metadata:s:v comment="Cover (front)" -id3v2_version 3 "$t/music/nas/Embedded/01 - Intro.mp3"
printf 'broken' > "$t/music/nas/Embedded/cover.jpg"
ffmpeg -nostdin -loglevel error -f lavfi -i 'color=c=blue:s=64x64' -frames:v 1 -threads 1 "$t/blue.jpg"
ffmpeg -nostdin -loglevel error -i "$t/music/nas/Łódź/01.flac" -i "$t/blue.jpg" -map 0 -map 1 \
  -c copy -disposition:v attached_pic "$t/music/nas/Embedded/02.flac"
# The kernel answers every read of this cover with EIO.
mkdir "$t/music/nas/Fault"
cp "$t/music/nas/Łódź/01.flac" "$t/music/nas/Fault/03.flac"
ln -s /proc/self/mem "$t/music/nas/Fault/cover.jpg"
echo '00:00:5E:00:53:01' > "$t/local/speaker"
cat > "$t/bin/bluealsa-cli" <<'EOF'
#!/bin/sh
echo /org/bluealsa/hci0/dev_00_00_5E_00_53_01/a2dpsrc/sink
EOF
chmod +x "$t/bin/bluealsa-cli"
cat > "$t/test.conf" <<'EOF'
music_directory "/srv/tapofon"
db_file "/tmp/db"
bind_to_address "127.0.0.1"
port "6600"
auto_update "no"
restore_paused "yes"
zeroconf_enabled "no"
audio_output {
  type "null"
  name "Tapofon test"
  mixer_type "software"
}
EOF
cat > "$t/test" <<'EOF'
set -eu
if [[ -n $TAPOFON_PRE ]]; then
  # Exercise the generated service scripts using a synthetic speaker and
  # a stale queue. Replace only the physical ALSA output in the runtime copy.
  touch /run/mpd/state
  "$TAPOFON_PRE"
  [[ ! -e /run/mpd/state ]]
  grep -F 'bluealsa:DEV=00:00:5E:00:53:01,PROFILE=a2dp' /run/mpd/mpd.conf
  sed -n '/^audio_output/,/}/p' /run/mpd/mpd.conf |
    grep -E '^[[:space:]]*format[[:space:]]+"44100:16:2"[[:space:]]*$'
  sed -E '/device[[:space:]]+"bluealsa:/d; s/type[[:space:]]+"alsa"/type "null"/' \
    /run/mpd/mpd.conf > /tmp/test.conf
  grep -F 'type "null"' /tmp/test.conf
fi
mpd --no-daemon /tmp/test.conf > /tmp/log 2>&1 &
pid=$!
trap 'kill "$pid" || true; cat /tmp/log' EXIT
query() {
  exec 3<>/dev/tcp/127.0.0.1/6600 || return 1
  read -r -t 3 hello <&3 || return 1
  [[ $hello == "OK MPD "* ]] || return 1
  printf '%s\n' "$1" >&3
  while read -r -t 3 line <&3; do
    case "$line" in OK) break;; ACK*) echo "$line" >&2; return 1;; *) echo "$line";; esac
  done
  [[ $line == OK ]] || return 1
  exec 3>&-
}
for n in {1..50}; do
  if query status >/dev/null 2>&1; then break; fi
  sleep .1
done
kill -0 "$pid"
query 'update nas'
# MPD adds the files one by one. On a busy machine that takes a while.
for n in {1..600}; do
  state=$(query status) && [[ $state != *updating_db* ]] && break
  sleep .1
done
if [[ -n $TAPOFON_POST ]]; then
  "$TAPOFON_POST"
else
  query 'setvol 25'
fi
[[ $(query status) == *'state: stop'* ]]
[[ $(query status) == *'volume: 25'* ]]
tapofon play 'nas/Łódź/02.flac'
[[ $(query status) == *'state: play'* ]]
[[ $(query playlist) == '0:file: nas/Łódź/02.flac' ]]
tapofon play 'nas/Łódź'
[[ $(query playlist) == $'0:file: nas/Łódź/01.flac\n1:file: nas/Łódź/02.flac' ]]
echo '00:00:5E:00:53:02' > /var/lib/tapofon-local/speaker
if tapofon play 'nas/Łódź/02.flac' 2>/dev/null; then exit 1; fi
[[ $(query status) == *'playlistlength: 2'* ]]
echo '00:00:5E:00:53:01' > /var/lib/tapofon-local/speaker
for path in nas/missing nas/empty nas/../test; do
  if tapofon play "$path" 2>/dev/null; then exit 1; fi
done
[[ $(query status) == *'playlistlength: 2'* ]]
tapofon bind 00112233 'nas/Łódź'
python3 /tmp/panel.py
[[ $(query status) == *'state: play'* ]]
python3 /tmp/media.py
tapofon play 'nas/Playlists/Test.m3u8'
[[ $(query playlist) == $'0:file: nas/Łódź/02.flac\n1:file: nas/Łódź/01.flac\n2:file: nas/Łódź/02.flac' ]]
for bad in Bad Escape; do
  if tapofon play "nas/Playlists/$bad.m3u" 2>/dev/null; then exit 1; fi
  [[ $(query status) == *'playlistlength: 3'* ]]
done
echo 'OK - M3U order, repeats and rejected entries without losing the queue'
tapofon bookmarks &
observer=$!
tapofon play nas/Audiobooki/Test
query 'seek 1 11'
query 'pause 1'
sleep 2
kill -0 "$observer"
test -n "$(find /var/lib/tapofon-local/bookmarks -name '*.json' -perm 0600 -print -quit)"
kill "$observer"
wait "$observer" || true
tapofon play nas/Łódź
sleep 1
query stop
tapofon bookmarks &
observer=$!
tapofon play nas/Audiobooki/Test
query status
[[ $(query status) == *'state: play'* ]]
[[ $(query status) == *'song: 1'* ]]
[[ $(query status | awk '/^elapsed:/ {print int($2)}') -ge 10 ]]
# A skip keeps the place, also when the service starts again in the new chapter.
query 'play 0'
sleep 2
kill "$observer"
wait "$observer" || true
sleep 2
tapofon bookmarks &
observer=$!
sleep 1
tapofon play nas/Audiobooki/Test
[[ $(query status) == *'song: 1'* ]]
[[ $(query status | awk '/^elapsed:/ {print int($2)}') -ge 10 ]]
query 'seek 1 23'
sleep 4
[[ $(query status) == *'state: stop'* ]]
tapofon play nas/Audiobooki/Test
[[ $(query status) == *'song: 0'* ]]
kill "$observer"
wait "$observer" || true
echo 'OK - independent audiobook observer, chapter, seek, pause, skip and natural end'
query 'stop'
echo 'OK - MPD, file, sorted album, missing speaker, empty library and bad paths'
EOF
opts=()
# An implicit parent is 0700 in bubblewrap. The unprivileged test process
# needs to traverse /nix to run its interpreter and shared libraries.
[[ ! -d /nix/store ]] || opts+=(--perms 0755 --dir /nix --ro-bind /nix/store /nix/store)
"${launcher[@]}" "${net[@]}" --die-with-parent --ro-bind /usr /usr --ro-bind /etc /etc \
  --ro-bind /bin /bin --ro-bind /lib /lib --ro-bind-try /lib64 /lib64 \
  "${opts[@]}" --proc /proc --dev /dev --bind "$t/serial" /dev/serial --bind "$t" /tmp \
  --perms 0755 --dir /srv --perms 0755 --dir /var --perms 0755 --dir /var/lib \
  --perms 0755 --dir /run --bind "$t/run" /run/mpd --bind "$t/mpd" /var/lib/mpd \
  --bind "$t/local" /var/lib/tapofon-local --ro-bind "$t/music" /srv/tapofon \
  --ro-bind "$bin" /tmp/bin/tapofon --ro-bind "$mpd" /tmp/bin/mpd --ro-bind "$ffmpeg" /tmp/bin/ffmpeg \
  --setenv TAPOFON_PRE "${TAPOFON_PRE:-}" --setenv TAPOFON_POST "${TAPOFON_POST:-}" \
  --setenv PATH /tmp/bin:/usr/bin:/bin --setenv HOME /tmp --chdir /tmp \
  "${inner[@]}"
