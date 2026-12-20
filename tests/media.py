"""Read the actual v2 USB traffic via a pseudo-terminal, with an independent CRC."""
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import time
import zlib

master, slave = pty.openpty()
link = Path("/dev/serial/by-id/test-panel")
link.symlink_to(os.ttyname(slave))
panel = subprocess.Popen(["tapofon", "panel"])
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
            receive(lambda d: d.get("volume") == status["volume"] + 2)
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
    s = cover("01.flac")
    assert s["track"] == 1 and s["count"] == 2 and s["duration"] == 25
    subprocess.run(["tapofon", "play", "nas/Embedded/01 - Intro.mp3"], check=True)
    s = cover("Żółty liść")
    assert s["artist"] == "Ćma" and s["album"] == "Łąka"
    assert s["track"] == s["count"] == 1
    send(click=True)
    paused = receive(lambda d: d.get("state") == "pause")
    assert paused["elapsed"] == receive(lambda d: d.get("state") == "pause")["elapsed"]
    send(click=True)
    receive(lambda d: d.get("state") == "play")
    subprocess.run(["tapofon", "play", "nas/Audiobooki/Test/01.flac"], check=True)
    receive(lambda d: d.get("title") == "01.flac" and d.get("art") == "")
    send(cover=s["art"], row=0)
    assert "rgb" not in receive(lambda d: True)
finally:
    panel.terminate()
    panel.wait(timeout=4)
    link.unlink()
    os.close(master)
    os.close(slave)
print("OK - v1/v2 negotiation, complete cover.jpg and ID3 transfers, Polish labels and fallback")
