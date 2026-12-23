"""Exercise the actual serial process against a pseudo-terminal and null MPD."""
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import time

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


# MPD plays at 25%, and 80% is the end of the knob range. The panel shows 31%, one detent later 34%.
for cycle in range(2):
    master, slave = pty.openpty()
    link.symlink_to(os.ttyname(slave))
    panel = subprocess.Popen(["tapofon", "panel"])
    try:
        receive(master, {"state": "play", "volume": 31, "title": "01.flac"})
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
        os.close(master)
        assert panel.wait(timeout=4) != 0
    finally:
        if panel.poll() is None:
            panel.kill()
            panel.wait()
        os.close(slave)
        link.unlink()
print("OK - USB status, malformed input, volume, pause, disconnect and reopen")
