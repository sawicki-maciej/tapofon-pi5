"""Prepare a freshly written Tapofon FIRMWARE volume locally, without a network."""

import argparse
import getpass
import os
import re
import subprocess
import sys
import tempfile
import warnings
from pathlib import Path


def public_key(path):
    if path.suffix != ".pub" or path.stat().st_size > 16384:
        raise ValueError("Select one OpenSSH public key file ending in .pub.")
    lines = path.read_bytes().splitlines()
    if len(lines) != 1:
        raise ValueError("Expected one public key on one line.")
    fields = lines[0].split()
    if len(fields) < 2 or fields[0] not in (
        b"ssh-ed25519",
        b"ssh-rsa",
        b"ecdsa-sha2-nistp256",
        b"ecdsa-sha2-nistp384",
        b"ecdsa-sha2-nistp521",
        b"sk-ssh-ed25519@openssh.com",
        b"sk-ecdsa-sha2-nistp256@openssh.com",
    ):
        raise ValueError("Expected a plain SSH public key without options.")
    key = b" ".join(fields[:2]) + b"\n"
    check = subprocess.run(
        ["ssh-keygen", "-lf", "-"],
        input=key,
        capture_output=True,
        timeout=5,
        check=False,
    )
    if check.returncode:
        raise ValueError("OpenSSH did not recognise this key.")
    print("SSH key fingerprint", check.stdout.split()[1].decode("ascii"))
    return key


def wifi_profile(ssid, password):
    if not ssid.isprintable() or not 1 <= len(ssid.encode()) <= 32:
        raise ValueError("Use a Wi-Fi name of 1 to 32 UTF-8 bytes.")
    if not password.isprintable() or not (
        8 <= len(password.encode()) <= 63 or re.fullmatch(r"[a-fA-F0-9]{64}", password)
    ):
        raise ValueError("Use a WPA passphrase of 8 to 63 bytes or 64 hex digits.")
    # NetworkManager accepts SSID bytes, including spaces, non-ASCII and ';'.
    octets = "".join(f"{n};" for n in ssid.encode())
    escaped = password.replace("\\", "\\\\").replace(" ", "\\s")
    return f"""[connection]
id=tapofon
type=wifi
autoconnect=true

[wifi]
mode=infrastructure
ssid={octets}

[wifi-security]
key-mgmt=wpa-psk
psk={escaped}

[ipv4]
method=auto

[ipv6]
method=auto
""".encode()


def auth_key(value):
    if not re.fullmatch(rb"tskey-auth-[A-Za-z0-9_-]{1,1013}(?:\r?\n)?", value):
        raise ValueError(
            "Expected a single tskey-auth- key, not an API or OAuth secret."
        )
    return value.rstrip(b"\r\n") + b"\n"


def prepare(card, args):
    config = card / "config.txt"
    if not (card / "nixos/default/cmdline.txt").is_file() or (
        b"dtoverlay=spi0-1cs" not in config.read_bytes().splitlines()
    ):
        raise ValueError("Run prepare.py on a freshly written Tapofon FIRMWARE volume.")
    key = public_key(args.public_key)
    files = {}
    if args.wifi:
        country = input(
            "Country where the Pi will operate (two letters, e.g. PL) "
        ).upper()
        if not re.fullmatch("[A-Z]{2}", country):
            raise ValueError("Expected a two-letter Wi-Fi country code.")
        files["tapofon.country"] = (country + "\n").encode()
        ssid = input("Wi-Fi name (SSID) ")
        password = getpass.getpass("Wi-Fi password ")
        if password != getpass.getpass("Repeat Wi-Fi password "):
            raise ValueError("Passwords differ.")
        files["tapofon.nmconnection"] = wifi_profile(ssid, password)
    enrollment = "tapofon-ssh.authkey" if args.tailscale_ssh else "tapofon.authkey"
    if args.tailscale:
        files[enrollment] = auth_key(
            getpass.getpass("One-off Tailscale auth key ").encode()
        )
    if args.tailscale_file:
        with args.tailscale_file.open("rb") as source:
            files[enrollment] = auth_key(source.read(1027))

    # Publish the key last so an interrupted copy cannot enable partial access.
    files["tapofon.pub"] = key
    for name in (
        "tapofon.pub",
        "tapofon.authkey",
        "tapofon-ssh.authkey",
        "tapofon.nmconnection",
        "tapofon.country",
    ):
        if os.path.lexists(card / name):
            raise ValueError(
                f"{name} already exists. Review the files on the card first."
            )
    for name, data in files.items():
        with tempfile.NamedTemporaryFile(
            dir=card, prefix=".setup-", delete=False
        ) as out:
            try:
                out.write(data)
                out.flush()
                os.fsync(out.fileno())
                out.close()
                os.rename(out.name, card / name)
            finally:
                Path(out.name).unlink(missing_ok=True)
    print("Prepared", ", ".join(files))
    print("Eject the card safely. Keep it private. Files on FAT are unencrypted.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("public_key", type=Path, help="one OpenSSH .pub file")
    parser.add_argument(
        "--wifi", action="store_true", help="prompt for WPA-Personal Wi-Fi"
    )
    group = parser.add_mutually_exclusive_group()
    group.add_argument(
        "--tailscale", action="store_true", help="prompt for a one-off auth key"
    )
    group.add_argument(
        "--tailscale-file", type=Path, help="read one auth key from a private file"
    )
    parser.add_argument(
        "--tailscale-ssh",
        action="store_true",
        help="use tailnet policy for SSH on the Tailscale address during enrollment",
    )
    args = parser.parse_args()
    if args.tailscale_ssh and not (args.tailscale or args.tailscale_file):
        parser.error("--tailscale-ssh requires --tailscale or --tailscale-file")
    if args.tailscale_ssh:
        print(
            "Tailscale SSH will use tailnet permissions on port 22 of the Tailscale IP."
        )
    # Abort instead of letting getpass echo secrets when no terminal is available.
    warnings.simplefilter("error", getpass.GetPassWarning)
    try:
        prepare(Path(__file__).resolve().parent, args)
    except (
        OSError,
        EOFError,
        subprocess.TimeoutExpired,
        getpass.GetPassWarning,
        KeyboardInterrupt,
    ):
        sys.exit("Setup interrupted. Check the card, files, terminal and ssh-keygen.")
    except ValueError as exc:
        sys.exit(str(exc))


if __name__ == "__main__":
    main()
