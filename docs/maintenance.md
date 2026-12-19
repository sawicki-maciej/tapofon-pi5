# Operating and maintaining Tapofon

## Everyday use

Power on the D12 in Bluetooth mode and start the player with an empty reader.
Place one known card. Lift it and wait one second before choosing it again.
Turn the knob to adjust volume and press once to pause or continue. After a
network or speaker failure, restore connectivity and tap again. The Pi cannot
switch the D12 from AUX or turn on the speaker.

## Player controls

The Pi owns volume and pause behaviour. At MPD startup the service sets 25%.
For each serial read the Pi sums detents, clamps the net count to ten in
either direction and applies two percentage points per step. The knob range
is 0–65%. The player also caps the current MPD volume before starting a new
selection. Direct MPD clients and the speaker have independent controls.
An odd number of clicks toggles play and pause. Stopped playback stays silent.

Tune `CAP`, `STEP_PERCENT` and `MAX_BATCH` in [music.rs](../src/music.rs)
and the startup value in [pi.nix](../nix/pi.nix). Keep the tests and both
READMEs in sync. The firmware only sends raw inputs and displays the actual
MPD percentage.

## Private diagnostics

Run `tapofon-check` locally. Its output includes device and network details.
Never paste an unredacted report into a public issue.

| Symptom | Next check on the Pi |
| --- | --- |
| No SSH | Verify DHCP over Ethernet, `tapofon.pub` on FIRMWARE, correct private key and no .txt extension. The seed service preserves existing access. |
| Wi-Fi down | `nmcli device status`, `journalctl -b -u tapofon-seed -u NetworkManager` |
| SPI node missing | `ls /dev/spidev*`, `grep -E 'spi0-1cs\|cs0_pin' /boot/firmware/config.txt`, `id tapofon` |
| No firmware response | Power off. Check 3.3 V, ground, SPI mode switches, pin 29 and cable length. Test out of the case. |
| No D12 PCM | `systemctl status bluetooth bluealsa`, `bluealsa-cli list-pcms`, `journalctl -b -u tapofon-connect`. Disconnect other sources. |
| Empty share | `findmnt -M /srv/tapofon/nas`, `journalctl -b -u srv-tapofon-nas.mount`. Check SMB 3.1.1 and the read-only account, rerun `tapofon-setup`. |
| Playback fails | `mpc outputs`, `mpc status`, `journalctl -b -u mpd -u tapofon`. Check the path in `mpc listall nas` and try one file. |
| No card playback | `systemctl status tapofon`. Stop it before `tapofon scan`, then start it again. Repair an invalid map before rebinding. |
| Panel waiting | `ls -l /dev/serial/by-*/`, `journalctl -b -u tapofon-paneld`. Re-select the link after changing USB sockets. |
| Cooling | Read `/sys/class/thermal/thermal_zone0/temp` in millidegrees Celsius during indexing and an hour of playback. Check kernel logs for throttling. |

The reader gates new selections after three empty polls and ignores a card held
at boot. A worker retains the newest known choice, checking its age and whether
it was superseded before starting playback. A timed-out selection is never
retried automatically. Speaker and active path checks are periodic. Short
outages between polls can go undetected. Test actual disconnects before daily use.

## State and recovery

Version 1 of the local state layout lives under `/var/lib/tapofon-local/`.
`cards.json` is a flat JSON object, uppercase UID (8, 14 or 20 hex characters)
to a relative `nas/...` path. `speaker`, `share` and `panel` hold one validated
value per file. `smb` holds plaintext credentials, mode 0600. The SD card is
unencrypted. Never put this state, a Wi-Fi profile or SSH material into a flake.

Keep a private encrypted backup of the card map, local setup, NetworkManager
profiles, SSH keys and BlueZ pairing state before updates. Shut down cleanly
and keep the working card intact during the first trial on another card.
For a new device, provision its own key, network, pairing and SMB account.
Restore just the map for the same cards and paths (root owned, mode 0644),
reindex the reachable share, and start `tapofon`. MPD's index is persistent.
Its queue and volume are reset at service startup.

For an in-place update on the Pi, use a reviewed checkout with the same hostname.
Keep a second SSH session open, record the current system generation and have
a known working card available before switching. Build only on sufficient storage.

```sh
nix-env -p /nix/var/nix/profiles/system --list-generations
nixos-rebuild build --flake .#tapofon
nixos-rebuild switch --flake .#tapofon
```

For a customised host, set `export TAPOFON_HOSTNAME=player-2` and include
`--impure` on both rebuild commands. If a switch breaks playback but SSH still
works, run `nixos-rebuild switch --rollback`, then check the hostname, network,
mount, cards and panel. If access is lost, power down and recover on the spare
card. A generation rollback does not roll back state. Update and recovery
procedures still require a physical rehearsal.

## Development

On Debian or Ubuntu use Bash, GNU coreutils, OpenSSH, systemd-analyze, MPD,
MPC, FFmpeg, bubblewrap, Python 3, ShellCheck, curl, tar and Rust with rustfmt
and Clippy. CI uses Rust 1.100.1 for host checks. The Nix build uses Rust from
the locked nixpkgs input. Linux user namespaces must permit bubblewrap.

```sh
bash scripts/check
rustup target add aarch64-unknown-linux-gnu
cargo check --locked --target aarch64-unknown-linux-gnu
bash scripts/check-protocol
nix flake check
nix build --dry-run .#sdImage
bash tests/config.sh
```

For a quick edit run `cargo test --locked`. The integration test isolates
localhost, generates two FLAC files, simulates BlueALSA, exercises a real MPD
with null output and opens a pseudo-terminal twice. A missing initial MPD
database and a broken pipe at deliberate unplug are expected. Hosted Ubuntu
uses sudo to create the network and mount namespaces, then setpriv to run
the test as the unprivileged runner. Local tests use rootless bubblewrap.
No household credentials or devices are used.

[The panel repository](https://github.com/sawicki-maciej/tapofon-panel/blob/d22d3aea625a235293aee69ba286fbc03b6f3f90/PROTOCOL.md)
owns protocol v1. The files under protocol/ are a verbatim test snapshot.
Update PANEL_COMMIT, that link and the fixtures together after an upstream change.
The networked comparison is separate so Rust and Nix tests work offline after
dependencies are cached.

The [Pi flake](https://github.com/nvmd/nixos-raspberrypi) pins the kernel,
firmware and nixpkgs. The SD workflow uses its signed Cachix cache. Only add
its public key and substituter from the workflow locally if you trust that cache.
The workflow builds on native ARM64. To repeat the additional image checks on
an ARM64 builder, keep the same hostname environment and Nix store as the build.
Install mtools, e2fsprogs, jq and the integration test dependencies. Allow at
least 6 GB free in the temporary directory.

```sh
bash tests/image.sh
bash tests/native.sh
```

The first test checks the compressed stream, partition boundaries, FAT label,
Pi 5 device tree, SPI overlay, kernel, initrd, ext4 consistency and the init
path in the kernel command line. The second runs the Nix-built player and
MPD, including the service's setup and volume scripts in an isolated sandbox.
It substitutes null audio for the physical output and uses a simulated
speaker. Record the artifact SHA, commit, board revision and actual test
results in hardware reports. Boot, sound and radio stability require a Pi.

Dependencies are fetched via Cargo.lock and flake.lock. Rust serialport uses
MPL-2.0. See `cargo metadata --locked --format-version 1` for component sources
and licences. The MIT licence here covers Tapofon code. System packages and
firmware retain their own licences.
