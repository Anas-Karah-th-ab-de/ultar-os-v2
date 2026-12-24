#!/usr/bin/env bash
# Encrypted drives and partitions of other systems (OFFEN-PLAN 9.9b, 9.6a) against cryptsetup, on image files and
# without root: what cryptsetup makes in both versions of LUKS – key lengths, hashes, key derivations, encryption
# blocks, a second passphrase – opens with ultar-luks with the very same key, offset and block; a wrong passphrase and
# an old cipher do not; a drive ultar-luks makes opens with cryptsetup; destroyed keys open nothing and leave the data.
# With DM=1 (needs sudo, luks-interop.sh) the decrypted data is compared with dm-crypt's as well.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --locked --release -q -p ultar-luks --example laufwerk
TOOL="${CARGO_TARGET_DIR:-$PWD/target}/release/examples/laufwerk"
W=$(mktemp -d)
MAP="ultar-luks-l$$"
trap '[ -z "${DM:-}" ] || sudo -n cryptsetup close "$MAP" 2>/dev/null || true; rm -rf "$W"' EXIT
PASS="laufwerk-kennwort-1"
printf '%s' "$PASS" >"$W/pass"
fail() { echo "FAIL  LUKS-LAUFWERKE ($*)"; exit 1; }

# <name> <luksFormat options …>
check() {
  local name=$1 img key offset said block
  shift; img="$W/$name.img"
  truncate -s 48M "$img"
  cryptsetup luksFormat --batch-mode "$@" --key-file "$W/pass" "$img" 2>/dev/null || fail "$name: luksFormat"
  key=$(cryptsetup luksDump --batch-mode --dump-volume-key --key-file "$W/pass" "$img" |
    sed -n '/^M\?K dump:\|^MK dump:/,$p' | sed 's/^MK dump://' | tr -d ' \t\n')
  said=$(echo "$PASS" | "$TOOL" oeffnen "$img") || fail "$name: not opened"
  offset=$(cryptsetup luksDump "$img" | sed -n 's/^Payload offset:[[:space:]]*\([0-9]*\)$/\1 512/p;s/^[[:space:]]*offset: \([0-9]*\) \[bytes\]$/\1 1/p' | head -1)
  offset=$((${offset% *} * ${offset#* }))
  block=$(cryptsetup luksDump "$img" | sed -n 's/^[[:space:]]*sector: \([0-9]*\) \[bytes\]$/\1/p' | head -1)
  [ "$(cut -d' ' -f2- <<<"$said")" = "$offset ${block:-512} $key" ] || fail "$name: $said, not $offset ${block:-512} $key"
  if echo falsch | "$TOOL" oeffnen "$img" 2>/dev/null; then fail "$name: a wrong passphrase opens it"; fi
  if [ -n "${DM:-}" ]; then
    sudo -n cryptsetup open --key-file "$W/pass" "$img" "$MAP"
    head -c 6291456 /dev/urandom >"$W/data"
    sudo -n tee "/dev/mapper/$MAP" <"$W/data" >/dev/null; sudo -n cryptsetup close "$MAP"
    echo "$PASS" | "$TOOL" lesen "$img" "$W/back" 6291456
    cmp "$W/data" "$W/back" || fail "$name: other data than dm-crypt"
  fi
  echo "ok    $name (version ${said%% *}, offset $offset, block ${block:-512})"
}

X="--cipher aes-xts-plain64"; FAST="--pbkdf-force-iterations 1000"; ARGON="--pbkdf-memory 1024 --pbkdf-force-iterations 4"
# shellcheck disable=SC2086
{
  check alt-sha1 --type luks1 $X --key-size 256 --hash sha1 $FAST
  check alt-sha256 --type luks1 $X --key-size 512 --hash sha256 $FAST
  check alt-sha512 --type luks1 $X --key-size 512 --hash sha512 $FAST
  check neu-512 --type luks2 $X --key-size 512 --sector-size 512 --pbkdf argon2id $ARGON
  check neu-4096 --type luks2 $X --key-size 512 --sector-size 4096 --pbkdf argon2i $ARGON
  check neu-kurz --type luks2 $X --key-size 256 --sector-size 4096 --hash sha512 --pbkdf pbkdf2 $FAST
}
# a second passphrase in another keyslot, the first one taken away
printf 'zweites-kennwort' >"$W/zwei"
# shellcheck disable=SC2086
cryptsetup luksAddKey --batch-mode $ARGON --key-file "$W/pass" "$W/neu-4096.img" "$W/zwei"
echo zweites-kennwort | "$TOOL" oeffnen "$W/neu-4096.img" >/dev/null || fail "the second passphrase"
cryptsetup luksRemoveKey --batch-mode "$W/neu-4096.img" "$W/pass"
if echo "$PASS" | "$TOOL" oeffnen "$W/neu-4096.img" 2>/dev/null; then fail "a removed passphrase opens it"; fi
echo "ok    second passphrase"
# an old cipher is said to be one
truncate -s 48M "$W/cbc.img"
# shellcheck disable=SC2086
cryptsetup luksFormat --batch-mode --type luks1 --cipher aes-cbc-essiv:sha256 --key-size 256 $FAST --key-file "$W/pass" "$W/cbc.img"
echo "$PASS" | "$TOOL" oeffnen "$W/cbc.img" 2>&1 | grep -q Unsupported || fail "cbc-essiv"
# made here, read there; then its keys destroyed
truncate -s 48M "$W/unser.img"
echo "$PASS" | "$TOOL" anlegen "$W/unser.img"
cryptsetup open --test-passphrase --key-file "$W/pass" "$W/unser.img" || fail "cryptsetup does not open ours"
for img in unser alt-sha1 neu-kurz; do
  tail -c $((48 * 1048576 - 16777216)) "$W/$img.img" >"$W/vorher"
  "$TOOL" vernichten "$W/$img.img" >/dev/null
  if cryptsetup isLuks "$W/$img.img"; then fail "$img: still a LUKS volume"; fi
  if cryptsetup repair --batch-mode "$W/$img.img" 2>/dev/null && cryptsetup isLuks "$W/$img.img"; then fail "$img: repaired"; fi
  if echo "$PASS" | "$TOOL" oeffnen "$W/$img.img" 2>/dev/null; then fail "$img: opens after its keys were destroyed"; fi
  tail -c $((48 * 1048576 - 16777216)) "$W/$img.img" | cmp - "$W/vorher" || fail "$img: the data was changed"
done
echo "ok    destroyed keys"
echo "LUKS-LAUFWERKE: ALLES OK"
