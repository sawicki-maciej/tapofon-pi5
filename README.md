# Tapofon · Raspberry Pi 5

[Polski](README.pl.md) · [Panel](https://github.com/sawicki-maciej/tapofon-panel) · [Case and card stands](https://github.com/sawicki-maciej/tapofon-case) · [Tests and maintenance](docs/maintenance.md)

Place an NFC card on the player to start a track or album. The PN532 reads
its UID over SPI. A Rust service selects files from a read-only TrueNAS SMB
share. MPD plays through BlueALSA to an Edifier D12 over Bluetooth A2DP.
An optional USB CrowPanel controls volume, pause and the change of tracks.

[Prepare your library](docs/library.md) for individual tracks, folders, local
M3U/M3U8 playlists, artwork and audiobook resume. Panel v2 shows the cover,
title, artist, album, time, queue position and a progress ring. Older panels
continue to work with basic status. Both devices need v2 for rich metadata.

**Tried on one Pi 5 so far.** What is still open is in the
[bench record](docs/bench.md). Start on the bench with Wi-Fi or Ethernet, a small
music folder, a low speaker volume and the case open. Keep the panel disconnected
until you can hear one song selected by a card. You need a Pi 5 with cooling,
its power supply, a microSD card (64 GB used for planning), a PN532 with 3.3 V
SPI, ISO 14443A cards, the separately powered speaker and a trusted LAN.

## 1. Get an SD image

On a computer open [Actions → Tapofon SD](https://github.com/sawicki-maciej/tapofon-pi5/actions/workflows/image.yml).
Select the newest successful run on `main` that matches your device. Images of
`e9c3835` and older cannot wake the card reader after power-up. Check the
artifact name before downloading. The image file inside each ZIP uses
the same name, even for custom hosts. The artifact is named
`tapofon-rpi5-<device>-<commit>`. Sign in to GitHub to download artifacts. They expire
after 14 days. Maintainers can run the workflow again, including with an optional
hostname and `card_removal_ms`. Defaults are `tapofon` and 1500 ms.
The workflow input and logs are public.
Use a neutral name and never enter a key, password or network identifier there.

Unzip the artifact and run these beside the .zst file. Install zstd first
(`brew install zstd` on macOS). Stop if any check fails.

```sh
shasum -a 256 -c tapofon-rpi5.img.zst.sha256  # or sha256sum -c
zstd -t tapofon-rpi5.img.zst
zstd -d tapofon-rpi5.img.zst
```

For local builds use Linux ARM64 with Nix 2.26 or newer, Bash, GNU coreutils,
zstd and tens of GB free. On Apple Silicon use an ARM64 Linux VM. On x86 Linux
use an ARM builder or emulation. Run `bash scripts/build-image` for the
generic image in `dist/`. For a named player run `bash scripts/build-image player-2`.

For multiple players, keep their build settings together. Copy
[devices.json](examples/devices.json) outside this checkout, choose neutral
device names and run one command per device. Each name becomes its hostname.
Use only public settings. The file enters the Nix store.

```sh
bash scripts/build-image player-1 examples/devices.json
bash scripts/build-image player-2 examples/devices.json
```

These examples write separate images to `dist/player-1/` and `dist/player-2/`.
Substitute your file path to use your profiles. The second example uses
`cardRemovalMs` of 2500 instead of the default 1500 ms. Provision SSH,
network, speaker and card data separately. [Build details and updates](docs/maintenance.md).

## 2. Configure SSH, Wi-Fi and Tailscale

In Raspberry Pi Imager select **Use custom** and the decompressed
`tapofon-rpi5.img`. Double-check the target card. **Writing destroys its
previous contents.** Skip Raspberry Pi OS customisation, wait for verification,
eject and reinsert the microSD.

On the computer, use Python 3.9+ and OpenSSH to run the offline helper on
the freshly written FAT volume. This example uses macOS. On Linux replace
`/Volumes/FIRMWARE` with the actual mount point, often
`/run/media/$USER/FIRMWARE`. Pick one public key whose private half you hold.
The private key stays on your computer.

```sh
ssh-keygen -lf ~/.ssh/id_ed25519.pub
python3 -I /Volumes/FIRMWARE/prepare.py ~/.ssh/id_ed25519.pub --wifi --tailscale
```

Check the fingerprint. Supply your two-letter country code, SSID and WPA2
Personal passphrase. For Tailscale, create a **one-off, non-ephemeral**
[auth key](https://login.tailscale.com/admin/settings/keys) with a short
validity. Paste it only at the hidden prompt. If device approval is enabled,
use a pre-approved key when permitted or approve the device later.

- Omit `--wifi` for wired DHCP. Omit `--tailscale` to leave Tailscale off.
- For unattended enrollment, replace `--tailscale` with
  `--tailscale-file /private/path/device.authkey`. Use a fresh key per device.
- **FAT is unencrypted.** Keep the card private. To avoid staging secrets on
  FAT, supply just the public key and use Ethernet and SSH for the rest.
- Eject the card safely, put it in the unpowered Pi, then connect the reader.

By default only root with the selected SSH key can sign in. To allow access
by tailnet identity on the Tailscale IP, review the [Tailscale SSH instructions](docs/access.md#optional-tailscale-ssh).
Use `tapofon-setup tailscale-ssh on`, `off` or `status` over the LAN after
enrollment, or add `--tailscale-ssh` at provisioning. The image contains no
administrator key. A missing or invalid key on first boot leaves SSH off.
[Network setup, headless enrollment and recovery](docs/access.md) covers
manual preparation, host verification and changing Wi-Fi later.

## 3. Wire and test the PN532

Disconnect power before moving wires or switches. Verify the module voltage
and SPI switch legend. For an [Elechouse V3](https://www.elechouse.com/elechouse/images/product/PN532_module_V3/PN532_%20Manual_V3.pdf)
layout the SPI setting is 1 OFF, 2 ON. Confirm against your exact board.
Keep all [Pi GPIO](https://www.raspberrypi.com/documentation/computers/raspberry-pi.html)
signals at 3.3 V. IRQ and RST are unused.

| PN532 | Physical Pi pin | Signal |
| --- | ---: | --- |
| VCC | 1 | 3.3 V |
| GND | 6 | Ground |
| MOSI | 19 | GPIO10 |
| MISO | 21 | GPIO9 |
| SCK | 23 | GPIO11 |
| SS / SSEL | **29** | **GPIO5** |

The first player uses pins 17 (3.3 V) and 25 (ground) in place of 1 and 6. They
carry the same signals, and all wires then sit in the row of odd pins. That row has
no 5 V pin, so a connector moved by a few pins cannot bring 5 V to the module or to
a GPIO. Five pins (31 to 39) stay free after the SS wire. If a film covers the mode
switches, pull it off before you set them. With power on, the PWR LED of the module
must light up. If it stays dark, disconnect the power and count the pins again.

The `spi0-1cs` overlay moves CS0 to GPIO5. Leave physical pin 24 unused.
The [driver](src/nfc.rs) uses mode 0, 500 kHz and software bit reversal for
the [PN532 LSB-first protocol](https://www.nxp.com/docs/en/user-guide/141520.pdf).

Power on, wait a few minutes, then connect from your computer. Replace the
hostname if customised. If mDNS fails, find the DHCP lease on your router.

```sh
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@tapofon.local
```

Run the rest **on the Pi as root**. Check `nmcli device status` and, if
enrolled, `tailscale status`. Use `tapofon-setup tailscale` to join later.

```sh
systemctl stop tapofon
ls -l /dev/spidev0.0
tapofon scan
```

Look for `PN532 firmware`. Leave the reader empty until `Ready for a card`.
First leave a covered card still for two minutes on the bench, then repeat
through the printed wall. Expect one UID per placement. `Read gap` reports
missed reads and time until recovery. If `Ready for a card` appears with
a card still in place, check alignment and distance. Increase `cardRemovalMs`
if needed and repeat this test before using the player.

Lift the card and wait for `Ready for a card` before presenting it again.
Read all ten cards, then repeat in reverse. Store UIDs privately. Check
they are stable and distinct before printing covers. Tapofon only reads tags.
Two cards with the same UID select the same path. Exit with Ctrl+C.

## 4. Pair the D12

Put the speaker in Bluetooth pairing mode. Disconnect phones that might grab
the connection. Check `systemctl is-active bluetooth bluealsa`, then start
`bluetoothctl`. At its prompt run the following.

```text
power on
agent on
default-agent
scan on
```

Wait until the D12 appears. Substitute its actual MAC in **every** command
below. The example is reserved for documentation. Skip pairing if already paired.

```text
scan off
pair 00:00:5E:00:53:01
trust 00:00:5E:00:53:01
connect 00:00:5E:00:53:01
info 00:00:5E:00:53:01
quit
```

Run `bluealsa-cli list-pcms`. Require the path for that address ending in
`/dev_00_00_5E_00_53_01/a2dpsrc/sink` with your own digits. Resolve missing
PCM before proceeding. Pairing alone does not establish an audio path.

## 5. Play the first file

On [TrueNAS](https://www.truenas.com/docs/scale/shares/smb/addmanagesmbshares/)
create a small SMB 3.1.1 share with a dedicated account allowed to traverse
directories and read files only. Use a simple share name without spaces.
Subdirectories may contain spaces and Unicode. Number album files `01`, `02`, …
for path ordering.

```sh
tapofon-setup
tapofon-check
```

Enter the paired MAC, share such as `//nas.example/Music`, account and password
interactively. The credentials stay on the Pi. Confirm `cifs` on
`/srv/tapofon/nas` and readable files. The card and panel services can still be
inactive. **Only update the MPD index with the share mounted and reachable.**

```sh
mpc update --wait nas
mpc listall nas | head -20
mpc volume 25
tapofon play 'nas/Album/01.flac'
mpc status
```

Use a real relative path from the listing. Confirm **audible music**. Try
`mpc pause`, `mpc play`, `mpc stop` and `tapofon play 'nas/Album'`.
A directory selects all indexed tracks below it, sorted by path.

## 6. Bind the cards and add the panel

Replace these synthetic UIDs and paths with your readings and indexed music.

```sh
tapofon bind 00112233 'nas/Album'
tapofon bind 11223344 'nas/Other/01.flac'
systemctl start tapofon
systemctl status tapofon
```

With the defaults, leave the field empty for about two seconds before the
first tap or a repeat. Short read gaps are ignored. Removal leaves the music
playing. A different card switches immediately, even beside one that stays on
the reader. A card starts again only after the reader has not seen it for about
two seconds, even if another one played in between. Re-tapping the same card
after confirmed removal restarts ordinary music. Audiobooks resume when the
entire queue is under `Audiobooki/` or `Audiobooks/` on the share.
An unknown card leaves the queue alone. Rebinding updates the next tap.
Start the service again after using `scan`. Automatic startup requires a map.

Now follow the [CrowPanel backup and installation guide](https://github.com/sawicki-maciej/tapofon-panel).
Use `tapofon-setup panel` with its stable USB link. The separate
`tapofon-paneld` service controls MPD. Turning the knob by one detent moves the
MPD volume by two points, up to 80%. The panel shows this range as 0–100%.
A press pauses or resumes and stopped playback stays stopped.
The limit applies to the knob. The D12 and direct MPD clients have their own
controls. A swipe across the middle of the screen to the left plays the next
track, to the right the previous one.

## 7. Check before assembly

- Play a track with a card left on the reader. Watch `mpc status` for
  unexpected restarts, especially with the case closed.
- Reboot with a card present. Expect silence until removal and a new tap.
  Confirm the album ends without repeating.
- Switch the D12 off for half a minute. Check the PCM returns after powering
  it back on. Connection attempts run roughly every 15 seconds. Select again.
- Play a whole album where the player will stand. A stop early in a track
  points to a slow link to the share. See `journalctl -b -u tapofon-connect`.
- Interrupt NAS access and restore it. Check the mount and retry with a tap.
  Test panel disconnect and reconnect during music.
- Repeat after two hours idle, the next day and through the printed wall.
  Check cooling and throttling with the enclosure closed. Shut down using
  `systemctl poweroff` before disconnecting power.

See [diagnostics, development, backups and rollback](docs/maintenance.md).
[MIT licence](LICENSE). Dependencies retain their original licences.
