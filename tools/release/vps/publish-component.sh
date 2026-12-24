#!/bin/bash
# Release server: publishes ONE runtime component („Linux programs“, „Windows programs“, „Android apps“)
# from an unpacked components ZIP (tools/release/pack-upload.sh components; docs/archiv/integration/portal-publish.md):
#
#   publish-component.sh <dir>     dir: component.manifest.toml, component.payload.tar.gz, <stem>.tar.gz,
#                                  component.catalog.toml, BUILD-INFO.txt, SHA256SUMS
#
#  1. SHA256SUMS covers exactly the other files and matches; manifest, catalogue table and archive agree
#     (component-catalog.py check – read as text, nothing from the directory is executed);
#  2. the small file <stem>.uap is signed through ultar-signd with the STORE key – the key devices trust
#     for components (/etc/ultar/trusted-keys/km-code-craft.ed25519: ultar-pkg reads only the top level
#     of that directory, so the Store and ultar-foreign never accept the system key there);
#  3. a NEW set = the current set hard-linked (cp -al; archives are hundreds of MB) + the .uap + the
#     archive; the [[component]] table replaces one of the same id and arch, its @SIZE:package@ and
#     @SHA256:package@ filled in; files of a replaced component leave the new set;
#  4. the catalogue is signed again, v1 switches atomically, the last 5 sets stay, the set v1 points to is
#     never deleted. Rollback: store-rollback.sh.
# Needs a published store (the apps); publish-store.sh carries the components over to every later set.
# The ULTAR_* variables exist for test-portal-publish.sh (a scratch tree and a stand-in signer) and for the GitHub
# delivery (ULTAR_SIGN_SOCK=ext:, ULTAR_STORE_CURRENT, ULTAR_STORE_CARRY=1 as in publish-store.sh: the new set holds
# only what changed, ultar-delivery.json points to the release of every other file).
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
IN=$(realpath "${1:?the unpacked component}")
SOCK=${ULTAR_SIGN_SOCK:-/run/ultar-sign/sign.sock}
SIGN=${ULTAR_SIGND:-/usr/local/lib/ultar-sign/ultar-signd}
BASE=${ULTAR_STORE_BASE:-/opt/ultar/store}
WEB=${ULTAR_STORE_WEB:-/opt/ultar/web/store}
CARRY=${ULTAR_STORE_CARRY:-0}
NEW=
fail() { echo "PUBLISH-COMPONENT: ERROR ($*)" >&2; [ -z "$NEW" ] || rm -rf "$NEW"; exit 1; }
if [ "$SOCK" = ext: ]; then [ -n "${ULTAR_SIGNER:-}" ] || fail "ext: needs ULTAR_SIGNER (the signer program)"
else [ -S "$SOCK" ] || fail "signing service not running"; fi
cd "$IN"
for f in component.manifest.toml component.payload.tar.gz component.catalog.toml SHA256SUMS; do
  [ -f "$f" ] && [ ! -L "$f" ] || fail "$f missing"
done
others=$(ls -A | grep -v -x -e component.manifest.toml -e component.payload.tar.gz -e component.catalog.toml \
  -e SHA256SUMS -e BUILD-INFO.txt || true)
[ "$(printf '%s\n' "$others" | grep -c .)" = 1 ] || fail "exactly one archive besides the component files (found: $(echo $others))"
ARCHIVE=$others
[[ $ARCHIVE == foreign.linux-runtime-*.tar.gz ]] && [ -f "$ARCHIVE" ] && [ ! -L "$ARCHIVE" ] || fail "archive $ARCHIVE"
# SHA256SUMS lists exactly the other files, and they match
[ "$(sed -E 's/^[0-9a-f]{64}  //' SHA256SUMS | sort)" = "$(ls -A | grep -v -x SHA256SUMS | sort)" ] \
  || fail "SHA256SUMS does not list exactly the files"
sha256sum -c --quiet SHA256SUMS || fail "checksums"
[ "$(stat -c %s component.manifest.toml)" -le 65536 ] && [ "$(stat -c %s component.payload.tar.gz)" -le 3145728 ] \
  || fail "manifest or payload too large for a component"
SUM=$(awk -v f="$ARCHIVE" '$2 == f { print $1 }' SHA256SUMS)
INFO=$(python3 -I "$D/component-catalog.py" check component.manifest.toml component.catalog.toml "$ARCHIVE" "$SUM") \
  || fail "the component does not check"
read -r CID CARCH CVER STEM <<<"$INFO"
echo "PUBLISH-COMPONENT: $CID $CVER $CARCH ($STEM)"

mkdir -p "$BASE/releases"
exec 8>"$BASE/.publish.lock"; flock 8
CUR=${ULTAR_STORE_CURRENT:-$(readlink -f "$WEB/v1" 2>/dev/null || true)}
[ -n "$CUR" ] && [ -f "$CUR/ultar-catalog.toml" ] || fail "no published store set (publish the apps first)"
TS=$(date -u +%Y%m%d-%H%M%S); NEW=$BASE/releases/$TS; n=1
while [ -e "$NEW" ]; do NEW=$BASE/releases/$TS-$n; n=$((n + 1)); done
if [ "$CARRY" = 1 ]; then mkdir -p "$NEW"; else cp -al "$CUR" "$NEW" || fail "linking the current set"; fi
# never write into a linked file: whatever changes is removed first and written anew
rm -f "$NEW/ultar-catalog.toml" "$NEW/ultar-catalog.toml.sig" "$NEW/$STEM.uap" "$NEW/$ARCHIVE"
rm -rf "$NEW/keys"
"$SIGN" sign-uap "$SOCK" store component.manifest.toml component.payload.tar.gz "$NEW/$STEM.uap" >/dev/null \
  || fail "signing $STEM.uap"
size=$(stat -c %s "$NEW/$STEM.uap"); sum=$(sha256sum "$NEW/$STEM.uap" | cut -d' ' -f1)
ln "$IN/$ARCHIVE" "$NEW/$ARCHIVE" 2>/dev/null || cp "$IN/$ARCHIVE" "$NEW/$ARCHIVE"
TABLE=$(mktemp); trap 'rm -f "$TABLE"' EXIT
cp component.catalog.toml "$TABLE"
python3 -I "$D/component-catalog.py" fill "$TABLE" "$size" "$sum" || fail "the signed file does not fit the table"
files=$(python3 -I "$D/component-catalog.py" put "$CUR/ultar-catalog.toml" "$TABLE" "$NEW/ultar-catalog.toml.in") \
  || fail "the catalogue with the component"
# a replaced component's files leave the new set; every listed file is there
for f in "$NEW"/foreign.linux-runtime-*.uap "$NEW"/foreign.linux-runtime-*.tar.gz; do
  [ -e "$f" ] || continue
  grep -q -x -F "$(basename "$f")" <<<"$files" || { rm -f "$f"; echo "PUBLISH-COMPONENT: replaced $(basename "$f")"; }
done
# (ULTAR_STORE_CARRY=1: the other components' files stay in their releases)
for f in $files; do [ -f "$NEW/$f" ] || [ "$CARRY" = 1 ] || fail "component file $f missing in the set"; done
echo "PUBLISH-COMPONENT: $STEM.uap $size $sum (store), $ARCHIVE $(stat -c %s "$NEW/$ARCHIVE")"
mv "$NEW/ultar-catalog.toml.in" "$NEW/ultar-catalog.toml"
"$SIGN" sign-catalog "$SOCK" "$NEW/ultar-catalog.toml" >/dev/null || fail "signing catalogue"
mkdir -p "$NEW/keys"
"$SIGN" pubkey "$SOCK" store >"$NEW/keys/km-code-craft.ed25519" || fail "store key"
"$SIGN" pubkey "$SOCK" system >"$NEW/keys/system-km-code-craft.ed25519" || fail "system key"
find "$NEW" -type d -exec chmod 0755 {} +; find "$NEW" -type f -exec chmod 0644 {} +
ln -sfn "$NEW" "$WEB/v1.new" && mv -T "$WEB/v1.new" "$WEB/v1"
echo "$(basename "$NEW") component $CID $CVER $CARCH" >>"$BASE/published.log"
# keep the last 5 sets
ls -1d "$BASE"/releases/* | sort | head -n -5 | while read -r old; do [ "$(readlink -f "$WEB/v1")" = "$old" ] || rm -rf "$old"; done
echo "PUBLISH-COMPONENT: OK $(basename "$NEW") -> $WEB/v1"
