"""Exercise the actual serial process against a pseudo-terminal and null MPD."""
import json
import os
from pathlib import Path
import pty
import select
import socket
import subprocess
import time
import tty

link = Path("/dev/serial/by-id/test-panel")
link.parent.mkdir(parents=True, exist_ok=True)
Path("/var/lib/tapofon-local/panel").write_text(f"{link}\n")


def receive(master, wanted):
    deadline = time.monotonic() + 4
    line = bytearray()
    while time.monotonic() < deadline:
        if not select.select([master], [], [], 0.3)[0]:
            continue
        byte = os.read(master, 1)
        if byte == b"\n":
            assert len(line) <= 383
            data = json.loads(line.decode())
            if wanted.items() <= data.items():
                return
            line.clear()
        else:
            line.extend(byte)
    raise AssertionError(f"no snapshot matching {wanted}")


def mpd(command):
    """The answer of MPD to one command."""
    with socket.create_connection(("127.0.0.1", 6600), 3) as s, s.makefile("rw") as f:
        assert f.readline().startswith("OK MPD ")
        print(command, file=f, flush=True)
        answer = {}
        while (line := f.readline()) != "OK\n":
            key, value = line.rstrip("\n").split(": ", 1)
            answer[key] = value
        return answer


# MPD plays at 25%, and 80% is the end of the knob range. The panel shows 31%, one detent later 34%.
for cycle in range(2):
    master, slave = pty.openpty()
    tty.setraw(slave)  # A serial port does not echo.
    link.symlink_to(os.ttyname(slave))
    # Input from before the start is never replayed, not even a record cut in two.
    os.write(master, b'{"step":1}\n{"click":true}\n{"swipe":-1}\n{"cli')
    panel = subprocess.Popen(["tapofon", "panel"])
    try:
        receive(master, {"state": "play", "volume": 31, "title": "01.flac"})
        time.sleep(0.3)
        os.write(master, b'ck":true}\n')
        time.sleep(0.4)
        assert mpd("status")["state"] == "play"
        if cycle == 0:
            os.write(master, b'{"step":1}' + b" " * 300 + b'\n{"click":false}\n')
            receive(master, {"volume": 31, "state": "play"})
            os.write(master, b'{"step":')
            time.sleep(0.1)
            os.write(master, b'1}\n')
            receive(master, {"volume": 34})
            os.write(master, b'{"click":true}\r\n')
            receive(master, {"state": "pause"})
            os.write(master, b'{"step":-1}\n{"click":true}\n')
            receive(master, {"volume": 31, "state": "play"})
            # The queue holds two tracks. A swipe to the left brings the next one.
            os.write(master, b'{"swipe":-1}\n')
            receive(master, {"title": "02.flac", "state": "play"})
            # The last track plays on, and a turn in the same moment counts.
            time.sleep(1.2)
            os.write(master, b'{"swipe":-1}\n{"step":1}\n')
            receive(master, {"title": "02.flac", "state": "play", "volume": 34})
            assert float(mpd("status")["elapsed"]) > 1
            # A swipe to the right goes back, also from a pause, and music plays.
            os.write(master, b'{"step":-1}\n{"click":true}\n')
            receive(master, {"title": "02.flac", "state": "pause", "volume": 31})
            os.write(master, b'{"swipe":1}\n')
            receive(master, {"title": "01.flac", "state": "play"})
            # The first track starts again.
            time.sleep(1.2)
            assert float(mpd("status")["elapsed"]) > 1
            os.write(master, b'{"swipe":1}\n')
            time.sleep(0.4)
            status = mpd("status")
            assert status["state"] == "play" and status["song"] == "0"
            assert float(status["elapsed"]) < 1
            # Nothing starts from a stop.
            mpd("stop")
            receive(master, {"state": "stop"})
            os.write(master, b'{"swipe":-1}\n{"swipe":1}\n{"swipe":1}\n')
            time.sleep(0.4)
            assert mpd("status")["state"] == "stop"
            mpd("play 0")
            receive(master, {"title": "01.flac", "state": "play"})
        os.close(master)
        assert panel.wait(timeout=4) != 0
    finally:
        if panel.poll() is None:
            panel.kill()
            panel.wait()
        os.close(slave)
        link.unlink()
print("OK - USB status, malformed and old input, volume, pause, swipes, disconnect and reopen")
