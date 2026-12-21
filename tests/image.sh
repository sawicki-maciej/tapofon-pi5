#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/device
select_device "$@"
helper=$PWD/tools/prepare.py
cd "$output_dir"
sha256sum -c tapofon-rpi5.img.zst.sha256
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
# Inspect both partitions without mounting the image. Read to EOF to validate zstd.
zstd -dc tapofon-rpi5.img.zst | python3 -c '
import struct,sys,shutil,os
src=sys.stdin.buffer
mbr=src.read(512)
assert mbr[-2:]==b"\x55\xaa"
start,length=struct.unpack_from("<II",mbr,454)
root,size=struct.unpack_from("<II",mbr,470)
assert 0<start<root and start+length<=root and 0<length<4_194_304 and size>0
def transfer(n,out):
    while n:
        data=src.read(min(n,1024**2))
        if not data:
            raise ValueError("truncated image")
        out.write(data)
        n-=len(data)
with (open(os.devnull,"wb") as discard, open(sys.argv[1],"wb") as fat,
      open(sys.argv[2],"wb") as system):
    transfer((start-1)*512,discard)
    transfer(length*512,fat)
    transfer((root-start-length)*512,discard)
    transfer(size*512,system)
    shutil.copyfileobj(src,discard)
' "$tmp/boot" "$tmp/system"
mlabel -i "$tmp/boot" -s :: | grep -i FIRMWARE
mtype -i "$tmp/boot" ::config.txt > "$tmp/config"
grep -Fx 'dtoverlay=spi0-1cs' "$tmp/config"
grep -Fx 'dtparam=cs0_pin=5' "$tmp/config"
mtype -i "$tmp/boot" ::prepare.py | cmp - "$helper"
for private in tapofon.pub tapofon.nmconnection tapofon.country tapofon.authkey tapofon-ssh.authkey; do
  if mdir -i "$tmp/boot" "::$private" >/dev/null 2>&1; then exit 1; fi
done
prefix=$(sed -n 's/^os_prefix=//p' "$tmp/config")
[[ $prefix == nixos/default/ ]]
for file in kernel.img initrd bcm2712-rpi-5-b.dtb overlays/spi0-1cs.dtbo; do
  mdir -i "$tmp/boot" "::$prefix$file"
done
mtype -i "$tmp/boot" "::${prefix}cmdline.txt" > "$tmp/cmdline"
init=$(tr ' ' '\n' < "$tmp/cmdline" | sed -n 's/^init=//p')
[[ $init =~ ^/nix/store/[a-z0-9]+-nixos-system-[a-zA-Z0-9.-]+/init$ ]]
e2fsck -fn "$tmp/system"
debugfs -R "stat $init" "$tmp/system" | grep '^Inode:'
echo 'OK - the boot command points at an init on the root filesystem'
