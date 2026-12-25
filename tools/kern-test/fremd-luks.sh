#!/usr/bin/env bash
# An encrypted partition as another system makes it, in a file and without root (OFFEN-PLAN 9.6a, 9.9b): the header and the
# keys by cryptsetup with its own defaults (LUKS2, argon2id with the memory it picks on this machine), in it an ext4 with one
# file, `fremd.txt`, whose content is the passphrase. For platten.sh and geraet-laufwerke.sh.
#   fremd-luks.sh <file> <passphrase> [luksFormat options …]
# Needs: cryptsetup, mke2fs, python3 with `cryptography`.
set -euo pipefail
OUT=$1 PASS=$2; shift 2
HERE="$(cd "$(dirname "$0")" && pwd)"
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
mkdir "$W/tree"; echo "$PASS" > "$W/tree/fremd.txt"; chmod 644 "$W/tree/fremd.txt"
mke2fs -q -t ext4 -L Fremd -d "$W/tree" "$W/plain" 40M > /dev/null
head -c 64 /dev/urandom > "$W/key"
truncate -s 56M "$W/luks"
printf '%s' "$PASS" | cryptsetup luksFormat --batch-mode --type luks2 --cipher aes-xts-plain64 --key-size 512 --sector-size 512 \
  "$@" --volume-key-file "$W/key" --key-file=- "$W/luks"
[ "$(cryptsetup luksDump "$W/luks" | sed -n 's/^[[:space:]]*offset: \([0-9]*\) \[bytes\]$/\1/p' | head -1)" = 16777216 ]
python3 "$HERE/xts-enc.py" "$W/key" < "$W/plain" | python3 -c '
import sys
f = open(sys.argv[1], "r+b"); f.seek(16 << 20); f.write(sys.stdin.buffer.read())' "$W/luks"
mv "$W/luks" "$OUT"
