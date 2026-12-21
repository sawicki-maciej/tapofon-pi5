"""Rehearse FAT setup and first boot in temporary directories, without a network."""

import contextlib
import io
import os
import runpy
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
HELPER = ROOT / "tools/prepare.py"
prepare = runpy.run_path(str(HELPER))
TOKEN = b"tskey-" + b"auth-" + b"only-for-tests"
NMCLI = shutil.which("nmcli")


class FirstBoot(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.card = self.root / "boot"
        self.key = self.root / "owner.pub"
        self.access = self.root / "root/.ssh/authorized_keys"
        self.profile = self.root / "nm/system-connections/tapofon.nmconnection"
        self.ts = self.root / "local/tailscale"
        self.pending = self.ts / "auth.key"
        self.log = self.root / "calls"
        self.bin = self.root / "bin"
        self.bin.mkdir()
        (self.card / "nixos/default").mkdir(parents=True)
        (self.card / "nixos/default/cmdline.txt").touch()
        (self.card / "config.txt").write_text("dtoverlay=spi0-1cs\n")
        shutil.copy(HELPER, self.card)
        subprocess.run(
            [
                "ssh-keygen",
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-C",
                "comment",
                "-f",
                self.root / "owner",
            ],
            check=True,
        )
        self.canonical = b" ".join(self.key.read_bytes().split()[:2]) + b"\n"
        self.env = dict(
            os.environ, PATH=f"{self.bin}:{os.environ['PATH']}", TEST=str(self.root)
        )
        for name in ("seed", "tapofon-setup", "enroll"):
            script = (ROOT / "scripts" / name).read_text()
            for src, dst in (
                ("/boot/firmware", "boot"),
                ("/root/.ssh", "root/.ssh"),
                ("/etc/NetworkManager", "nm"),
                ("/var/lib/tapofon-local", "local"),
            ):
                script = script.replace(src, str(self.root / dst))
            self.tool(name, script.replace("$EUID", "0"))
        self.tool("systemctl", 'echo "$*" >> "$TEST/calls"')
        self.tool("iw", 'echo "$*" >> "$TEST/country"')
        self.tool(
            "tailscale",
            """
case "$1" in
  status) printf '{"BackendState":"%s"}' "$(cat "$TEST/backend")" ;;
  up)
    echo "$*" >> "$TEST/calls"
    echo "private diagnostic" >&2
    key=${!#}
    cat "${key#--auth-key=file:}"
    cp "$TEST/outcome" "$TEST/backend"
    exit 1 ;;
  set)
    echo "$*" >> "$TEST/calls"
    [[ ! -e $TEST/fail ]] || exit 1
    echo "${2#--ssh=}" > "$TEST/ssh" ;;
  debug)
    [[ $2 == prefs ]]
    printf '{"RunSSH":%s,"unused":"private diagnostic"}' "$(cat "$TEST/ssh")" ;;
  *) exit 2 ;;
esac
""",
        )

    def tool(self, name, script):
        path = self.bin / name
        path.write_text("#!/usr/bin/env bash\nset -eu\n" + script)
        path.chmod(0o700)

    def invoke(self, *args, data=b"", success=True):
        result = subprocess.run(
            args, input=data, capture_output=True, timeout=15, env=self.env, check=False
        )
        output = result.stdout + result.stderr
        self.assertNotIn(TOKEN, output)
        self.assertNotIn(b"private diagnostic", output)
        self.assertEqual(result.returncode == 0, success, output)
        return output

    def stage(self, *options, success=True):
        return self.invoke(
            sys.executable,
            "-I",
            self.card / "prepare.py",
            self.key,
            *options,
            success=success,
        )

    def test_refuse_missing_malformed_multiple_private_and_optioned_keys(self):
        pub = self.card / "tapofon.pub"
        for value in (
            b"",
            b"ssh-ed25519 bogus",
            self.canonical * 2,
            (self.root / "owner").read_bytes(),
            b"no-pty " + self.canonical,
        ):
            self.key.write_bytes(value)
            self.stage(success=False)
            self.assertFalse(pub.exists())
            pub.write_bytes(value)
            self.invoke("seed", success=False)
            self.assertFalse(self.access.exists())
            self.assertFalse(self.ts.exists())
            pub.unlink()
        self.invoke("seed", success=False)

    def test_one_key_survives_reboot_and_unrelated_card(self):
        self.assertIn(b"SHA256:", self.stage())
        self.stage(success=False)
        self.invoke("seed")
        self.assertEqual(self.access.read_bytes(), self.canonical)
        self.assertEqual(stat.S_IMODE(self.access.stat().st_mode), 0o600)
        self.assertFalse((self.card / "tapofon.pub").exists())
        self.invoke("seed")
        (self.card / "tapofon.pub").write_bytes(b"invalid")
        self.invoke("seed")
        self.assertEqual(self.access.read_bytes(), self.canonical)
        self.assertFalse(self.ts.exists())
        self.assertFalse(self.profile.exists())

    def test_wrong_volume_and_bad_inputs(self):
        (self.card / "config.txt").unlink()
        self.stage(success=False)
        for ssid, password in (
            ("", "A" * 10),
            ("Ł" * 17, "A" * 10),
            ("Example", "short"),
            ("Example", "a" * 63 + "\n"),
        ):
            with self.assertRaises(ValueError):
                prepare["wifi_profile"](ssid, password)
        for token in (b"", b"not-an-auth-key", TOKEN + b"\n" + TOKEN, b"x" * 1025):
            with self.assertRaises(ValueError):
                prepare["auth_key"](token)
            self.invoke("tapofon-setup", "tailscale", data=token, success=False)
        self.assertFalse(self.pending.exists())

    @unittest.skipUnless(NMCLI, "nmcli required on the ARM64 builder")
    def test_real_networkmanager_parser_and_hidden_prompts(self):
        secrets = [" Example\\pass; # ", " Example\\pass; # ", TOKEN.decode()]
        out = io.StringIO()
        with (
            patch("builtins.input", side_effect=["pl", "Łąka"]),
            patch("getpass.getpass", side_effect=secrets),
            patch("sys.argv", ["prepare.py", str(self.key), "--wifi", "--tailscale"]),
            contextlib.redirect_stdout(out),
        ):
            runpy.run_path(str(self.card / "prepare.py"), run_name="__main__")
        self.assertNotIn("Example", out.getvalue())
        self.assertNotIn(TOKEN.decode(), out.getvalue())
        self.invoke("seed")
        self.assertFalse((self.card / "tapofon.nmconnection").exists())
        self.assertFalse((self.card / "tapofon.country").exists())
        self.invoke("seed")
        self.assertEqual((self.root / "country").read_text(), "reg set PL\n" * 2)
        self.assertEqual(stat.S_IMODE(self.profile.stat().st_mode), 0o600)
        result = self.profile.read_text()
        name = next(
            line[5:] for line in result.splitlines() if line.startswith("ssid=")
        )
        # libnm can serialize non-ASCII names as an array of unsigned bytes.
        if name.endswith(";"):
            name = bytes(map(int, name[:-1].split(";"))).decode()
        self.assertEqual(name, "Łąka")
        self.assertIn("psk=\\sExample\\\\pass; # \n", result)
        self.assertTrue(self.pending.exists())
        (self.card / "tapofon.nmconnection").write_text("[corrupt")
        self.invoke("seed", success=False)
        self.assertEqual(self.profile.read_text(), result)

    def test_unattended_join_retry_and_restart(self):
        auth = self.root / "private"
        auth.write_bytes(TOKEN + b"\r\n")
        self.stage("--tailscale-file", auth)
        self.invoke("seed")
        self.assertFalse((self.card / "tapofon.authkey").exists())
        self.assertEqual(self.pending.read_bytes(), TOKEN + b"\n")
        self.assertEqual(stat.S_IMODE(self.ts.stat().st_mode), 0o700)
        self.assertEqual(stat.S_IMODE(self.pending.stat().st_mode), 0o600)
        self.assertFalse(self.log.exists())
        (self.root / "backend").write_text("Starting")
        self.invoke("enroll", success=False)
        self.assertFalse(self.log.exists())
        (self.root / "backend").write_text("NeedsLogin")
        (self.root / "outcome").write_text("NeedsLogin")
        self.invoke("enroll", success=False)
        self.assertTrue(self.pending.exists())
        (self.root / "outcome").write_text("Running")
        self.invoke("enroll")
        self.assertFalse(self.pending.exists())
        self.assertTrue((self.ts / "enrolled").exists())
        self.invoke("seed")
        self.invoke("enroll")
        self.invoke("tapofon-setup", "tailscale", data=TOKEN, success=False)
        expected = (
            "up --timeout=23s --ssh=false --accept-dns=false --accept-routes=false "
            f"--auth-key=file:{self.pending}"
        )
        self.assertEqual(self.log.read_text().splitlines(), [expected] * 2)

    def test_existing_or_awaiting_approval_does_not_repeat_authentication(self):
        self.invoke("tapofon-setup", "tailscale", data=TOKEN)
        self.assertIn(
            "start --no-block tailscaled.service tapofon-enroll.service",
            self.log.read_text(),
        )
        (self.root / "backend").write_text("NeedsMachineAuth")
        self.invoke("enroll")
        self.assertFalse(self.pending.exists())
        self.assertNotIn("up --", self.log.read_text())

    def test_explicit_tailnet_ssh_opt_in_and_pending_replacement(self):
        auth = self.root / "private"
        auth.write_bytes(TOKEN)
        self.stage("--tailscale-ssh", success=False)
        self.assertFalse((self.card / "tapofon.pub").exists())
        self.stage("--tailscale-file", auth, "--tailscale-ssh")
        requested = self.card / "tapofon-ssh.authkey"
        self.assertTrue(requested.exists())
        default = self.card / "tapofon.authkey"
        default.write_bytes(TOKEN)
        self.invoke("seed", success=False)
        self.assertFalse(self.ts.exists())
        default.unlink()
        self.invoke("seed")
        self.assertFalse(requested.exists())
        pending = self.ts / "auth-ssh.key"
        self.assertEqual(stat.S_IMODE(pending.stat().st_mode), 0o600)
        (self.root / "backend").write_text("NeedsLogin")
        (self.root / "outcome").write_text("NeedsLogin")
        self.invoke("enroll", success=False)
        self.assertIn("--ssh=true", self.log.read_text())
        self.assertIn(f"--auth-key=file:{pending}", self.log.read_text())
        self.invoke("tapofon-setup", "tailscale-ssh", "on", success=False)
        self.invoke("tapofon-setup", "tailscale", data=TOKEN)
        self.assertFalse(pending.exists())
        self.invoke("tapofon-setup", "tailscale", "--ssh", data=TOKEN)
        self.assertFalse(self.pending.exists())
        (self.root / "outcome").write_text("Running")
        self.invoke("enroll")
        self.assertFalse(pending.exists())
        self.assertTrue((self.ts / "enrolled").exists())

    def test_live_switch_changes_only_the_ssh_preference(self):
        switch = ("tapofon-setup", "tailscale-ssh")
        self.invoke(*switch, "on", success=False)
        self.ts.mkdir(parents=True)
        (self.ts / "enrolled").touch()
        (self.root / "ssh").write_text("false")
        self.invoke(*switch, "invalid", success=False)
        self.invoke(*switch, "on", "--reset", success=False)
        self.assertEqual(self.invoke(*switch, "status"), b"Tailscale SSH off\n")
        self.assertFalse(self.log.exists())
        self.assertEqual(self.invoke(*switch, "on"), b"Tailscale SSH on\n")
        self.assertEqual(self.invoke(*switch, "status"), b"Tailscale SSH on\n")
        self.assertEqual(self.invoke(*switch, "off"), b"Tailscale SSH off\n")
        self.assertEqual(
            self.log.read_text().splitlines(), ["set --ssh=true", "set --ssh=false"]
        )
        (self.root / "fail").touch()
        self.invoke(*switch, "on", success=False)
        self.assertEqual(self.invoke(*switch, "status"), b"Tailscale SSH off\n")


if __name__ == "__main__":
    unittest.main(verbosity=2)
