# Operating and maintaining Tapofon

## Everyday use

Power on the D12 in Bluetooth mode and start the player with an empty reader.
Place one known card. With default settings, lift it for about two seconds before choosing it again.
Turn the knob to adjust volume and press once to pause or continue. Swipe across
the middle of the screen to the left for the next track and to the right for the
previous one. After a network or speaker failure, restore connectivity and tap
again. The Pi cannot switch the D12 from AUX or turn on the speaker.

To switch the player off, press the power button of the Pi briefly or run
`systemctl poweroff`. Unplug it only when its light has changed from green to red.
A cut without this can damage the SD card over time. The command has been tried, the
button has not.

## Player controls

The Pi owns volume and pause behaviour. At MPD startup the service sets 25%.
For each serial read the Pi sums detents, clamps the net count to ten in
either direction and applies two percentage points per step. The knob covers
0–80% of the MPD volume, and the panel shows that range as 0–100%. The player
also caps the current MPD volume before starting a new selection. Direct MPD
clients and the speaker have independent controls. A higher volume set by such
a client is shown as 100% until the next detent brings it back to 80%.
An odd number of clicks toggles play and pause. Several swipes in one read are
added up. The last track plays on, because MPD would stop after it. The first one
starts again. A swipe during a pause starts the track it leads to. Stopped
playback stays silent.

Tune `CAP`, `STEP_PERCENT` and `MAX_BATCH` in [music.rs](../src/music.rs)
and the startup value in [pi.nix](../nix/pi.nix). Keep the tests and both
READMEs in sync. The firmware sends turns, presses and swipes and displays the
percentage it gets. The first input on a dark screen only wakes it and is not sent.

## Audio link and slow networks

BlueALSA runs with `--a2dp-force-audio-cd` and the MPD output has the fixed
format `44100:16:2`. The link and the player then agree on 44.1 kHz and MPD
converts files in any other format. Change both values together in
[pi.nix](../nix/pi.nix). Without the option BlueALSA 4.3.1 selects 48 kHz.
Opening the PCM at another rate makes it renegotiate the link. With BlueZ
5.86 and the D12 that failed and removed the PCM until the speaker was
disconnected and connected again.

The share is mounted with `rsize=65536`. While a large read is in transit,
other requests on the share wait for it. At about 1.4 MB/s over Wi-Fi a
`stat` waited up to 16 seconds behind 4 MiB reads and up to 3 seconds
behind 64 KiB reads, at the same transfer rate. The reconnect timer checks
the playing file with a ten-second limit. It stops playback at once on an
error, and after two checks in a row without an answer. It also runs during a
pause. If the share does not answer or the speaker is switched off, a paused
album is stopped, and a press does not bring it back. Place its card again.

## Private diagnostics

Run `tapofon-check` locally. Its output includes device and network details.
Never paste an unredacted report into a public issue.

| Symptom | Next check on the Pi |
| --- | --- |
| No SSH | Use [the network guide](access.md). Check DHCP and the selected private key. The first import removes tapofon.pub from FIRMWARE. |
| Wi-Fi down | `nmcli device status`, `journalctl -b -u tapofon-seed -u NetworkManager` |
| Tailscale pending | `journalctl -b -u tapofon-enroll`, `tailscale status`, `timedatectl` and device approval. Keep the output private. |
| SPI node missing | `ls /dev/spidev*`, `grep -E 'spi0-1cs\|cs0_pin' /boot/firmware/config.txt`, `id tapofon` |
| No firmware response, `SAMConfiguration failed` | A dark PWR LED on the module means no power. Power off. Check 3.3 V, ground, SPI mode switches, pin 29 and cable length. Test out of the case. Images of `e9c3835` and older always end like this after power-up. |
| No D12 PCM | `systemctl status bluetooth bluealsa`, `bluealsa-cli list-pcms`, `journalctl -b -u tapofon-connect`. Disconnect other sources. |
| Empty share | `findmnt -M /srv/tapofon/nas`, `journalctl -b -u srv-tapofon-nas.mount`. Check SMB 3.1.1 and the read-only account, rerun `tapofon-setup`. |
| Playback fails | `mpc outputs`, `mpc status`, `journalctl -b -u mpd -u tapofon`. Check the path in `mpc listall nas` and try one file. |
| Output fails to open | `journalctl -b -u bluealsa`, then `bluealsa-cli info` with the PCM path. The link must report 44100 Hz. Restore a lost PCM with `bluetoothctl disconnect` and `connect`. |
| Music stops by itself | `journalctl -b -u tapofon-connect` names an unreachable file or two unanswered checks. Measure the read speed from the share where the player stands. |
| Sound breaks up | Wi-Fi and Bluetooth of the Pi share one radio, so a busy 2.4 GHz band can disturb both. `journalctl -b -u tapofon-connect \| grep wall` shows how long each check of the playing file took. Tenths of a second are normal. On the first player many took 2 to 10 seconds while the sound broke up. Pause large transfers and move other computers to 5 GHz. A network cable or 5 GHz for the Pi should help, but neither has been tried. |
| No card playback | `systemctl status tapofon`. Stop it before `tapofon scan`, then start it again. Repair an invalid map before rebinding. |
| Panel waiting | `ls -l /dev/serial/by-*/`, `journalctl -b -u tapofon-paneld`. Re-select the link after changing USB sockets. `MPD unavailable. Retrying.` stands for every failed request: MPD does not run, needs more than two seconds or refuses a command. After five seconds without an answer the panel waits, although the link is fine. |
| Cooling | Read `/sys/class/thermal/thermal_zone0/temp` in millidegrees Celsius during indexing and an hour of playback. Check kernel logs for throttling. |

## Card removal and read gaps

On boot the reader must see an empty field before accepting a card. It confirms
the removal of a card only after at least three consecutive successful polls
without it, spanning `cardRemovalMs` from the first of them. The default is
1500 ms. A positive read resets the interval. Each poll makes two attempts,
because a resting card ignores the first one. The chip reports two ordinary cards
in turn, so each has its own interval and starts once. A phone or a bank card next
to another card is a [known fault](bench.md#known-faults). Any other UID can
select immediately once armed. A card that returns within its interval stays
silent, even if another one was selected in between.
A command without an ACK is sent up to five times. After that, or on any other
communication error, the reader restarts with the initial gate closed.

Stop the service with `systemctl stop tapofon`, then use `tapofon scan`.
Test a stationary covered card on the bench and inside the closed case.
Record the longest `Read gap` without sharing UIDs. A sustained loss of signal
looks like a real removal and can restart a track. If the reader says
`Ready for a card` prematurely, check antenna clearance, wiring and alignment
first. Set the profile delay above observed gaps with margin, rebuild, and
repeat the test. Longer delays also slow deliberate repeats. Confirm the
deployed setting with `cat /etc/tapofon/card-removal-ms`. After scanning,
restart the configured service with `systemctl start tapofon`.

A worker retains the newest known choice, checking its age and whether
it was superseded before starting playback. A timed-out selection is never
retried automatically. Speaker and active path checks are periodic. Short
outages between polls can go undetected. Test actual disconnects before daily use.

## Library services

See the [library guide](library.md). `tapofon-paneld` runs the pinned
FFmpeg headless binary in a background worker. It accepts local JPEG files
and attached pictures in MP3 and FLAC. Each attempt has a ten-second timeout. It
ends early when playback stops or music from another folder is selected. If the
library does not answer, the service logs `No answer for the cover` once per
track. It tries again after pauses of 2, 4, 8, 16 and from then on 32 seconds
while the track is selected. A `cover.jpg` stays in memory until playback stops
or music from another folder is selected. The player and bookmark observer work
without the panel.
For an empty image, check file name case, permissions for user tapofon
and the firmware version. No cover or media file is cached on the SD card.

`tapofon-bookmarks` observes MPD without changing playback. Check
`systemctl status tapofon-bookmarks` and its private journal for failures.
Files in `/var/lib/tapofon-local/bookmarks/` belong to tapofon (directory
0700, files 0600). Each JSON record stores a version, the ordered paths,
zero-based chapter and elapsed seconds. The version is 1. File names use a
stable queue fingerprint. The player checks the full list and version
before restoring. Incomplete or invalid records are ignored. Stop the
observer before backing up or restoring these files and preserve ownership.
Use a private backup because the files contain media names.

## State and recovery

Version 1 of the local state layout lives under `/var/lib/tapofon-local/`.
`cards.json` is a flat JSON object, uppercase UID (8, 14 or 20 hex characters)
to a relative `nas/...` path. `speaker`, `share` and `panel` hold one validated
value per file. `smb` holds plaintext credentials, mode 0600. The SD card is
unencrypted. Never put this state, a Wi-Fi profile or SSH material into a flake.

The optional `wifi-country` holds a two-letter code. The optional `tailscale/`
directory (0700) enables the daemon. A pending `auth.key` or `auth-ssh.key` (0600) is replaced
by an empty `enrolled` marker on enrollment. Never clone pending credentials
or the node state at `/var/lib/tailscale`. The client comes from locked
nixpkgs (Tailscale 1.104.5, BSD-3-Clause). Check the [Tailscale SSH setting](access.md#optional-tailscale-ssh) over the LAN before changing remote access.

Keep a private encrypted backup of the card map, local setup, NetworkManager
profiles, SSH keys and BlueZ pairing state before updates. Shut down cleanly
and keep the working card intact during the first trial on another card.
For a new device, provision its own key, network, pairing and SMB account.
Restore just the map for the same cards and paths (root owned, mode 0644),
reindex the reachable share, and start `tapofon`. MPD's index is persistent.
Its queue and volume are reset at service startup.

For an in-place update on the Pi, use a reviewed commit and the same hostname. The
image has no Git, so Nix fetches the commit from GitHub. The build loads the Pi and
the network, so do it while no music plays. Keep a second SSH session open, record
the current system generation and have a known working card available before
switching. Build only on sufficient storage.

```sh
cd /root
src=github:sawicki-maciej/tapofon-pi5/COMMIT#tapofon
nix-env -p /nix/var/nix/profiles/system --list-generations
nixos-rebuild build --flake "$src"
nixos-rebuild test --flake "$src"
```

`test` starts the new system until the next restart. Try a card, the knob, a press
and a swipe. If something is wrong, restart the Pi, and the old system comes back.
Otherwise keep the new one, in the same session:

```sh
nixos-rebuild switch --flake "$src"
```

For a folder copied to the Pi use `path:/root/FOLDER#tapofon`. Both forms have
worked on one device.

### Named players

The flake reads a non-flake input called `profiles`. Its `devices.json` maps
hostnames to typed Nix options. The only tuning option is `cardRemovalMs`,
an integer between 500 and 10000. Use lowercase letters, digits and hyphens
for names, starting with a letter and ending with a letter or digit, up to 63
characters. Use public names because profile data enters the Nix store.

For updates, keep a dedicated directory containing only `devices.json` with
the same profiles used at image build time. For a one-off named build, the
equivalent file is `{"player-2": {}}`. Replace the name and directory below.
Run the build first and inspect the result before switching. Without a checkout,
replace `.` with `github:sawicki-maciej/tapofon-pi5/COMMIT`. This has not been tried
with a named player.

```sh
nixos-rebuild build --flake .#player-2 --override-input profiles "path:$HOME/tapofon-profiles"
nixos-rebuild switch --flake .#player-2 --override-input profiles "path:$HOME/tapofon-profiles"
```

Each device reuses the same locked Pi modules and application. The override
does not edit the project lock. Never pass a home directory as a flake input.

If a switch breaks playback but SSH still works, run
`nixos-rebuild switch --rollback`, then check the hostname, network,
mount, cards and panel. If access is lost, power down and recover on the spare
card. A generation rollback does not roll back state. Updates in place worked on
one device, see the [bench record](bench.md). Rollback and recovery still
require a physical rehearsal.

## Development

On Debian or Ubuntu use Bash, GNU coreutils, OpenSSH, systemd-analyze, MPD,
MPC, FFmpeg, bubblewrap, Python 3.9+, jq, nmcli, ShellCheck, curl, tar and Rust with rustfmt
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

For first boot run `python3 -I tests/access.py`. It stages disposable keys,
uses a simulated tailnet backend and exercises the NetworkManager parser
when installed. The native job requires nmcli, checks the effective OpenSSH
configuration and verifies the helper file on the FAT partition.

For a quick edit run `cargo test --locked`. The integration test isolates
localhost, generates FLAC, MP3 and JPEG fixtures, simulates BlueALSA and a slow
library and exercises a real null-output MPD. Pseudo-terminals test v1 fallback, v2
negotiation, Unicode, artwork CRC and USB recovery. The suite also checks
ordered playlists and bookmark recovery across a process restart. A missing initial MPD
database, a broken pipe at deliberate unplug and three covers without an answer
are expected. Hosted Ubuntu
uses sudo to create the network and mount namespaces, then setpriv to run
the test as the unprivileged runner. Local tests use rootless bubblewrap.
No household credentials or devices are used.

[The panel repository](https://github.com/sawicki-maciej/tapofon-panel/blob/fb3c851001cd6430535d8f63fe4f3b212ce6e724/PROTOCOL.md)
owns protocol v2 and the v1 fallback. The files under protocol/ are a verbatim test snapshot.
Update PANEL_COMMIT, that link and the fixtures together after an upstream change.
The networked comparison is separate so Rust and Nix tests work offline after
dependencies are cached.

The [Pi flake](https://github.com/nvmd/nixos-raspberrypi) pins the kernel,
firmware and nixpkgs. The SD workflow uses its signed Cachix cache. Only add
its public key and substituter from the workflow locally if you trust that cache.
The workflow builds on native ARM64. To repeat the additional image checks on
an ARM64 builder, use the same Nix store and the same optional name and JSON
arguments as for `scripts/build-image`.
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
