"""Read the actual v2 USB traffic via a pseudo-terminal, with an independent CRC."""
import json
import os
from pathlib import Path
import pty
import select
import socket
import subprocess
import time
import zlib

master, slave = pty.openpty()
link = Path("/dev/serial/by-id/test-panel")
link.symlink_to(os.ttyname(slave))
# A slow share. The first read hangs until the knob has been tried, then it breaks
# off and leaves a damaged picture. The first read of the MP3 breaks off too. A
# track is still being read when its picture is there. The read after /tmp/slow/hang
# was made does not end by itself. Record every read and any that overlap.
slow = Path("/tmp/slow")
slow.mkdir()
(slow / "ffmpeg").write_text("""#!/bin/sh
kill -0 "$(cat /tmp/slow/pid)" 2>/dev/null && echo overlap >> /tmp/slow/reads
echo $$ > /tmp/slow/pid
for arg; do [ "$before" != -i ] || file=$arg; before=$arg; done
echo "${file#/srv/tapofon/nas/}" >> /tmp/slow/reads
[ ! -e /tmp/slow/hang ] || { rm /tmp/slow/hang; exec sleep 30; }
[ "$(wc -l < /tmp/slow/reads)" -gt 1 ] || {
  until [ -e /tmp/slow/go ]; do sleep .1; done
  head -c 32768 /dev/zero
  exit 251
}
case $file in *.jpg) exec /tmp/bin/ffmpeg "$@";; esac
[ "$(grep -c 'mp3$' /tmp/slow/reads)" != 1 ] || exit 251
/tmp/bin/ffmpeg "$@" || exit
exec sleep 30
""")
(slow / "ffmpeg").chmod(0o755)
panel = subprocess.Popen(["tapofon", "panel"], stderr=(slow / "log").open("w"),
                         env={**os.environ, "PATH": f"{slow}:{os.environ['PATH']}"})
buffer = bytearray()


def send(**fields):
    os.write(master, (json.dumps(fields) + "\n").encode())


def receive(match, seconds=8):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if b"\n" not in buffer:
            if not select.select([master], [], [], 0.25)[0]:
                continue
            buffer.extend(os.read(master, 4096))
            continue
        split = buffer.index(10)
        assert split <= 1023
        data = json.loads(buffer[:split])
        del buffer[:split + 1]
        if match(data):
            return data
    raise AssertionError("timed out waiting for v2 record")


def reads(seen=[0]):
    """Files read since the last call."""
    files = (slow / "reads").read_text().splitlines()[seen[0]:]
    seen[0] += len(files)
    return files


def mpd(command):
    with socket.create_connection(("127.0.0.1", 6600), 3) as s, s.makefile("rw") as f:
        assert f.readline().startswith("OK MPD ")
        print(command, file=f, flush=True)
        assert f.readline() == "OK\n"


def cover(title):
    status = receive(lambda d: d.get("title") == title and d.get("art"), 14)
    assert status["v"] == 2 and status["elapsed"] <= status["duration"]
    key = status["art"]
    image = bytearray()
    for start in range(0, 128, 4):
        send(cover=key, row=start)
        for row in range(start, start + 4):
            part = receive(lambda d: "rgb" in d)
            assert part["row"] == row and part["cover"] == key
            assert len(part["rgb"]) == 512
            image.extend(bytes.fromhex(part["rgb"]))
        if start == 0:
            # Controls still take priority while the image is in flight.
            send(step=1)
            receive(lambda d: d.get("volume") == status["volume"] + 3)
            send(step=-1)
            receive(lambda d: d.get("volume") == status["volume"])
    assert len(image) == 32768 and f"{zlib.crc32(image):08x}" == key
    red = int.from_bytes(image[:2], "big")
    assert red >> 11 >= 28 and red & 31 < 3
    return status


try:
    v1 = receive(lambda d: d.get("state") == "play")
    assert set(v1) == {"title", "state", "volume"}
    send(panel=2)
    # The knob works while a cover is being read.
    volume = receive(lambda d: "art" in d)["volume"]
    send(step=1)
    receive(lambda d: d.get("volume", 0) > volume)
    send(step=-1)
    receive(lambda d: d.get("volume") == volume)
    (slow / "go").touch()
    s = cover("01.flac")
    assert s["track"] == 1 and s["count"] == 2 and s["duration"] == 25
    assert reads() == ["Łódź/cover.jpg", "Łódź/01.flac", "Łódź/cover.jpg"]
    # The same file serves the next track at once, without another read.
    mpd("next")
    for _ in range(2):
        assert receive(lambda d: d.get("title") == "02.flac")["art"] == s["art"]
    assert reads() == []
    # ffmpeg reports a real read error, and the player tries again.
    subprocess.run(["tapofon", "play", "nas/Fault"], check=True)
    fault = []
    deadline = time.monotonic() + 8
    while fault.count("Fault/cover.jpg") < 2:
        assert time.monotonic() < deadline, fault
        assert receive(lambda d: d.get("title") == "03.flac")["art"] == ""
        fault += reads()
    receive(lambda d: d.get("title") == "03.flac")
    receive(lambda d: d.get("title") == "03.flac")
    subprocess.run(["tapofon", "play", "nas/Embedded"], check=True)
    s = cover("Żółty liść")
    assert s["artist"] == "Ćma" and s["album"] == "Łąka"
    assert s["track"] == 1 and s["count"] == 2
    send(click=True)
    paused = receive(lambda d: d.get("state") == "pause")
    assert paused["elapsed"] == receive(lambda d: d.get("state") == "pause")["elapsed"]
    send(click=True)
    receive(lambda d: d.get("state") == "play")
    # An embedded picture serves only its own track.
    mpd("next")
    assert receive(lambda d: d.get("title") == "02.flac" and d.get("art"))["art"] != s["art"]
    # The cover of another album does not wait for a read that hangs.
    (slow / "hang").touch()
    subprocess.run(["tapofon", "play", "nas/Łódź"], check=True)
    files = reads()
    deadline = time.monotonic() + 8
    while files[-1:] != ["Łódź/cover.jpg"]:
        assert time.monotonic() < deadline, files
        receive(lambda d: True)
        files += reads()
    subprocess.run(["tapofon", "play", "nas/Embedded"], check=True)
    assert receive(lambda d: d.get("title") == "Żółty liść" and d.get("art"), 5)["art"] == s["art"]
    assert "overlap" not in fault + files + reads()
    # One line for each of the three tracks with a failed read.
    assert (slow / "log").read_text().count("No answer for the cover.") == 3
    subprocess.run(["tapofon", "play", "nas/Audiobooki/Test/01.flac"], check=True)
    receive(lambda d: d.get("title") == "01.flac" and d.get("art") == "")
    send(cover=s["art"], row=0)
    assert "rgb" not in receive(lambda d: True)
finally:
    panel.terminate()
    panel.wait(timeout=4)
    print((slow / "log").read_text(), end="")
    link.unlink()
    os.close(master)
    os.close(slave)
print("OK - v1/v2 negotiation, complete cover.jpg and ID3 transfers, a late cover, one read"
      " per folder, a change of album during a read, Polish labels and fallback")
