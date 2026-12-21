# Network access and first boot

[Polski](access.pl.md) · [Image and wiring](../README.md) · [Recovery](maintenance.md)

## Choose how to provision

The public image has no owner key, password, wireless credentials or tailnet
identity. Write it first and reinsert the microSD. On the computer run one
of the commands below. Set the path to the freshly written FIRMWARE volume.
The [helper](../tools/prepare.py) uses Python 3.9+ and OpenSSH locally.
Do not run programs from an untrusted card.

```sh
card=/Volumes/FIRMWARE
pub="$HOME/.ssh/id_ed25519.pub"
ssh-keygen -lf "$pub"
```

| First boot | Run on the computer |
| --- | --- |
| Ethernet only | `python3 -I "$card/prepare.py" "$pub"` |
| Wi-Fi, no cable | `python3 -I "$card/prepare.py" "$pub" --wifi` |
| Wi-Fi and automatic enrollment | `python3 -I "$card/prepare.py" "$pub" --wifi --tailscale` |
| Ethernet and unattended enrollment | `python3 -I "$card/prepare.py" "$pub" --tailscale-file "$HOME/.secrets/device.authkey"` |

Choose your own key path. Compare the printed SHA-256 fingerprints before
booting. To make a dedicated key, use `ssh-keygen -t ed25519 -f ~/.ssh/tapofon`
with a new filename and a passphrase. Use its .pub file here and its private
half with `ssh -i`. Keep the private key on the computer. There is no GitHub
key download, default password or fallback login. Keep a safe backup.

The helper refuses to overwrite a prepared volume. If interrupted before
boot, inspect the files below and remove only the incomplete setup files
and any leftover `.setup-*` files before retrying. Eject safely. The card
is **unencrypted**. Anyone holding it can read or change it. Successful
imports remove their FAT copies, which does not guarantee erasure. Never
submit keys, network details or prepared images to Git, Nix or Actions.

## What the Pi imports

For manual preparation put only the required files at the root of FIRMWARE.
Use plain text without extra filename extensions. The seed service runs before
NetworkManager, OpenSSH and tailscaled. It also checks for new files on reboot.

| File | Format and effect |
| --- | --- |
| `tapofon.pub` | Required on first boot. Exactly one plain OpenSSH public key, preferably Ed25519. Options, certificates, private keys and multiple lines are rejected. Only the key type and data go to `/root/.ssh/authorized_keys` (0600). An existing nonempty file is preserved. |
| `tapofon.country` | Two uppercase letters for the country where the radio operates. The Pi saves the code locally and requests it with `iw reg set` before connecting on every boot. |
| `tapofon.nmconnection` | Optional [NetworkManager profile](../examples/tapofon.nmconnection.example). Fill in the SSID and WPA2 Personal passphrase on the card. The helper handles spaces and escaping. NetworkManager parses it offline before installation under `/etc/NetworkManager/system-connections/` (0600). |
| `tapofon.authkey` | Optional, one plain Tailscale auth key on one line. Keep the source file outside the repository with mode 0600. The helper leaves the source file on the computer. |
| `tapofon-ssh.authkey` | Optional variant requesting Tailscale SSH. Supply only one of the two .authkey files. |

If there is no valid administrator key on a fresh card, SSH stays off and
the remaining inputs stay on FAT. Correct the public key before retrying.
Rewriting the public key on FAT cannot rotate an installed key. On an existing
installation check the authorized keys file before upgrading. Keep an active
session and test a second one before closing it. Lost the only key? Recover
locally from a trusted backup or prepare a spare card with a new key.

## Verify the first connection

Use a trusted LAN. Check the Pi's host key against an independent trusted
record if available. A new installation generates a new host key. Stop and
investigate unexpected changes. If mDNS fails, use the DHCP lease address.

```sh
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@tapofon.local
```

On the Pi check `systemctl status tapofon-seed sshd`, `nmcli device status`
and `iw reg get`. Compare `ssh-keygen -lf /root/.ssh/authorized_keys` with
the **client** fingerprint from the computer. Record the **server** fingerprint
from `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` for later connections
over a different address. Keep these details private.

To set up or change Wi-Fi over wired SSH, substitute your actual country
and network name. Use the same country code in both commands. The example
uses Poland. The password prompt keeps it out of shell history.

```sh
iw reg set PL
printf 'PL\n' > /var/lib/tapofon-local/wifi-country
nmcli radio wifi on
nmcli device wifi list
nmcli --ask device wifi connect "YOUR_SSID"
nmcli device status
```

For corrected credentials on an existing profile, use `nmtui` to edit the
profile, then reconnect. Verify a new connection to the wireless IP before
removing Ethernet. If Wi-Fi fails, check `journalctl -b -u tapofon-seed -u NetworkManager`
privately. A valid profile cannot establish that the password is correct.

## Tailscale without a browser on the Pi

Generate a short-lived, **one-off** [auth key](https://login.tailscale.com/admin/settings/keys)
per player. Turn off Reusable and Ephemeral. If your tailnet requires device
approval, select Pre-approved when policy allows, or approve it later in
Machines. Follow your tailnet's signing policy if Tailnet Lock is enabled.
The helper expects a plain `tskey-auth-` key. Never provide an API key or
OAuth client secret. [Tailscale's auth key guide](https://tailscale.com/docs/features/access-control/auth-keys)
covers expiration, revocation and approval.

Either use the helper above or run `tapofon-setup tailscale` on the Pi
as root for a hidden prompt over SSH. To automate this later from a trusted
computer with a verified host key, stream the key over SSH.

```sh
ssh -T -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@tapofon.local \
  tapofon-setup tailscale < "$HOME/.secrets/device.authkey"
```

Without a key the daemon stays off on a fresh card. The enrollment service
uses the [file form of tailscale up](https://tailscale.com/docs/reference/tailscale-cli/up)
and retries failed attempts in the background after 60 seconds. The pending
file is root-only at `/var/lib/tapofon-local/tailscale/auth.key`. A connected
device or one awaiting machine approval no longer needs it. The service
removes it, writes an enrollment marker and keeps the persistent node state
in `/var/lib/tailscale`. Never clone this state to another player.

On the Pi check `tailscale status`, `tailscale ip -4` and
`journalctl -b -u tapofon-enroll`. If enrollment is pending, check Internet
access, `timedatectl`, key validity and device approval. Replace an expired
pending key with `tapofon-setup tailscale`. After enrollment, node expiry
is independent. Use the Tailscale console and a trusted LAN session for
reauthentication. Revoke unused keys and remove retired devices.

Only allow trusted administrators to reach TCP 22 in your tailnet policy.
With Tailscale SSH off, run the following command on an authorized client.
Replace TAILSCALE_IP with the Pi's Tailscale IP.
Compare the same host key fingerprint you recorded on the LAN.

```sh
ssh -o IdentitiesOnly=yes -i ~/.ssh/id_ed25519 root@TAILSCALE_IP
```

By default [OpenSSH](https://man.openbsd.org/sshd_config) verifies the same
owner key over the LAN and the Tailscale IP. The Pi keeps its LAN DNS for
TrueNAS, declines advertised routes and does not act as a router or exit node.

## Optional Tailscale SSH

**Off by default.** With [Tailscale SSH](https://tailscale.com/docs/features/tailscale-ssh)
on, the Tailscale daemon handles port 22 on its own IP. The tailnet policy
decides who can log in and which system accounts they may use. A permitted
user can log in **without your OpenSSH key**. LAN connections to the Pi
still require the selected root key. Keep it as a recovery path.

1. Review the tailnet policy before enabling the switch. Restrict both
   TCP 22 access and the SSH rule to trusted identities and this player.
   Allow the local user `root` only for the intended administrator. Consider
   a `check` rule for reauthentication. The switch leaves policy unchanged.
2. Keep a working session over the LAN open. After enrollment run these
   commands on the Pi through that session.

```sh
tapofon-setup tailscale-ssh on
tapofon-setup tailscale-ssh status
```

3. From an allowed client, test a second session with
   `tailscale ssh root@TAILSCALE_IP`. The two servers use different host
   keys. Independently verify any host key change. The status command
   reports the device preference. Test a login to confirm policy access.
4. To return to key-only OpenSSH on the Tailscale IP, run
   `tapofon-setup tailscale-ssh off` **over the LAN** and test the original
   SSH command. Switching can interrupt tailnet sessions. The setting is
   stored by tailscaled across restarts. There is no need to re-enroll.

For unattended first boot, add `--tailscale-ssh` to the helper together with
`--tailscale` or `--tailscale-file`. To opt in during enrollment over SSH use
`tapofon-setup tailscale --ssh`. On replacement of a pending key, opt in
again explicitly. Credentials are staged in `auth-ssh.key` for this option
and in `auth.key` otherwise. Both variants use the same cleanup rules.
