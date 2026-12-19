#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../dist"
sha256sum -c tapofon-rpi5.img.zst.sha256
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
# The MBR and first partition are enough to inspect boot firmware.
# Continue reading the stream to verify decompression to EOF.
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
with open(os.devnull,"wb") as discard,open(sys.argv[1],"wb") as fat:
    transfer((start-1)*512,discard)
    transfer(length*512,fat)
    transfer((root+size-start-length)*512,discard)
    shutil.copyfileobj(src,discard)
' "$tmp/boot"
mlabel -i "$tmp/boot" -s :: | grep -i FIRMWARE
mtype -i "$tmp/boot" ::config.txt > "$tmp/config"
grep -Fx 'dtoverlay=spi0-1cs' "$tmp/config"
grep -Fx 'dtparam=cs0_pin=5' "$tmp/config"
for private in tapofon.pub tapofon.nmconnection; do
  if mdir -i "$tmp/boot" "::$private" >/dev/null 2>&1; then exit 1; fi
done
mdir -i "$tmp/boot" -/ :: > "$tmp/files"
grep -Ei 'kernel[[:space:].]+img' "$tmp/files"
grep -Ei 'initrd' "$tmp/files"
