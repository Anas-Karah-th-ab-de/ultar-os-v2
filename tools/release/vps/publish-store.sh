#!/bin/bash
# Release server: signs the packages of a staging directory (from build-apps.sh) through the
# signing service, fills sizes and digests into the catalogue, signs it, and switches
# https://ultar.code-craft.tech/store/v1/ to the new set atomically (symlink swap).
# Usage: publish-store.sh <staging-dir>
# An upload needs only the apps that change: every app of the current set that the staging does not
# name is carried over (its catalogue table and its signed .uap, hard-linked), so one app can be
# updated without rebuilding the others. ULTAR_STORE_REPLACE=1 publishes the staging alone instead.
# The runtime components of the current set (`[[component]]` tables, published by publish-component.sh)
# are carried over: their tables are appended to the new catalogue and their files hard-linked into the
# new set, so publishing apps never drops a component.
# Rollback: store-rollback.sh (points v1 back to the previous set).
# The ULTAR_* variables below exist for test-portal-publish.sh (a scratch tree and a stand-in signer) and for the
# GitHub delivery (tools/release/deliver.sh, docs/archiv/integration/delivery.md), which sets
#   ULTAR_SIGN_SOCK=ext:               the keys of the key service (ULTAR_SIGNER) instead of the signing service
#   ULTAR_STORE_CURRENT=<dir>          the current set's ultar-catalog.toml (from the newest store release)
#   ULTAR_STORE_CARRY=1                carried files are not copied: they stay in the release that holds them, and
#                                      ultar-delivery.json points there
#   ULTAR_REVOKED_LIST=<file>          the list of revoked keys (default: $BASE/ultar-revoked.list)
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
IN=$(realpath "${1:?staging dir}")
SOCK=${ULTAR_SIGN_SOCK:-/run/ultar-sign/sign.sock}
SIGN=${ULTAR_SIGND:-/usr/local/lib/ultar-sign/ultar-signd}
BASE=${ULTAR_STORE_BASE:-/opt/ultar/store}
WEB=${ULTAR_STORE_WEB:-/opt/ultar/web/store}
CARRY=${ULTAR_STORE_CARRY:-0}
NEW=
fail() { echo "PUBLISH-STORE: ERROR ($*)" >&2; [ -z "$NEW" ] || rm -rf "$NEW"; exit 1; }
if [ "$SOCK" = ext: ]; then [ -n "${ULTAR_SIGNER:-}" ] || fail "ext: needs ULTAR_SIGNER (the signer program)"
else [ -S "$SOCK" ] || fail "signing service not running"; fi
[ -f "$IN/apps.tsv" ] && [ -f "$IN/ultar-catalog.in.toml" ] || fail "staging incomplete"
(cd "$IN" && sha256sum -c --quiet SHA256SUMS) || fail "staging damaged in transit"
# apps and components taken out of the store (OFFEN-PLAN 2.16): only a list the build's checksums cover; the ids of
# the runtime components begin with "foreign."
DROP=(); DROP_PARTS=()
if [ -f "$IN/remove.list" ]; then
  grep -qE '^[0-9a-f]{64}  (\./)?remove\.list$' "$IN/SHA256SUMS" || fail "remove.list is not covered by SHA256SUMS"
  while read -r id; do
    case "$id" in foreign.*) DROP_PARTS+=("$id") ;; *) DROP+=("$id") ;; esac
  done <"$IN/remove.list"
fi
# one publisher at a time (publish-component.sh takes the same lock)
mkdir -p "$BASE/releases"
exec 8>"$BASE/.publish.lock"; flock 8
TS=$(date -u +%Y%m%d-%H%M%S); NEW=$BASE/releases/$TS; n=1
while [ -e "$NEW" ]; do NEW=$BASE/releases/$TS-$n; n=$((n + 1)); done
mkdir -p "$NEW"
cp "$IN/ultar-catalog.in.toml" "$NEW/ultar-catalog.toml.in"
while IFS=$'\t' read -r id ver role stem; do
  case "$role" in system|store) ;; *) fail "role of $id" ;; esac
  "$SIGN" sign-uap "$SOCK" "$role" "$IN/$stem.manifest.toml" "$IN/$stem.payload.tar.gz" "$NEW/$stem.uap" >/dev/null \
    || fail "signing $stem"
  size=$(stat -c %s "$NEW/$stem.uap"); sum=$(sha256sum "$NEW/$stem.uap" | cut -d' ' -f1)
  sed -i -e "s|@SIZE:$stem.uap@|$size|g" -e "s|@SHA256:$stem.uap@|$sum|g" "$NEW/ultar-catalog.toml.in"
  echo "PUBLISH-STORE: $stem.uap $size $sum ($role)"
done <"$IN/apps.tsv"
grep -v '^#' "$NEW/ultar-catalog.toml.in" | grep -q '@SIZE:\|@SHA256:' && fail "unfilled placeholders"
CUR=${ULTAR_STORE_CURRENT:-$(readlink -f "$WEB/v1" 2>/dev/null || true)}
# carry <file> <what>: a file of the current set goes into the new one (hard link), or – ULTAR_STORE_CARRY=1 – stays
# in the release that holds it
carry() {
  if [ "$CARRY" = 1 ]; then echo "PUBLISH-STORE: carried $2 $1 (stays in its release)"; return 0; fi
  [ -f "$CUR/$1" ] && [ ! -e "$NEW/$1" ] || fail "$2 file $1"
  ln "$CUR/$1" "$NEW/$1" 2>/dev/null || cp "$CUR/$1" "$NEW/$1"
  echo "PUBLISH-STORE: kept $2 $1"
}
# the apps of the current set that this upload does not bring stay
if [ "${ULTAR_STORE_REPLACE:-0}" != 1 ] && [ -n "$CUR" ] && [ -f "$CUR/ultar-catalog.toml" ]; then
  kept=$(python3 -I "$D/component-catalog.py" carry-apps "$CUR/ultar-catalog.toml" "$NEW/ultar-catalog.toml.in" "${DROP[@]}") \
    || fail "carrying the apps of the current set over"
  for f in $kept; do carry "$f" app; done
  for id in "${DROP[@]}"; do echo "PUBLISH-STORE: removed app $id"; done
elif [ ${#DROP[@]} -gt 0 ] && [ "${ULTAR_STORE_REPLACE:-0}" != 1 ]; then
  fail "remove.list without a current set to remove from"
fi
# the components of the current set stay (their files as hard links: archives are hundreds of MB)
if [ -n "$CUR" ] && [ -f "$CUR/ultar-catalog.toml" ]; then
  carried=$(python3 -I "$D/component-catalog.py" carry "$CUR/ultar-catalog.toml" "$NEW/ultar-catalog.toml.in" "${DROP_PARTS[@]}") \
    || fail "carrying the components of the current set over"
  for f in $carried; do carry "$f" component; done
  for id in "${DROP_PARTS[@]}"; do echo "PUBLISH-STORE: removed component $id"; done
elif [ ${#DROP_PARTS[@]} -gt 0 ]; then
  fail "remove.list without a current set to remove from"
fi
mv "$NEW/ultar-catalog.toml.in" "$NEW/ultar-catalog.toml"
"$SIGN" sign-catalog "$SOCK" "$NEW/ultar-catalog.toml" >/dev/null || fail "signing catalogue"
# Public keys next to the catalogue (devices get them from the image; these are for checking).
mkdir -p "$NEW/keys"
"$SIGN" pubkey "$SOCK" store >"$NEW/keys/km-code-craft.ed25519"
"$SIGN" pubkey "$SOCK" system >"$NEW/keys/system-km-code-craft.ed25519"
# The list of revoked keys (server/ultar-signd/SIGNING.md §5): kept by the operator at
# $BASE/ultar-revoked.list (serial raised with every change), signed with the system key and served
# with every set; the Store app hands it to the launcher, which takes it only if it is newer.
REVOKED=${ULTAR_REVOKED_LIST:-$BASE/ultar-revoked.list}
if [ -f "$REVOKED" ]; then
  cp "$REVOKED" "$NEW/ultar-revoked.list"
  "$SIGN" sign-revoked "$SOCK" "$NEW/ultar-revoked.list" >/dev/null || fail "signing revoked list"
fi
find "$NEW" -type d -exec chmod 0755 {} +; find "$NEW" -type f -exec chmod 0644 {} +
mkdir -p "$WEB"
ln -sfn "$NEW" "$WEB/v1.new" && mv -T "$WEB/v1.new" "$WEB/v1"
echo "$(basename "$NEW") apps" >>"$BASE/published.log"
# keep the last 5 sets
ls -1d "$BASE"/releases/* | sort | head -n -5 | while read -r old; do [ "$(readlink -f "$WEB/v1")" = "$old" ] || rm -rf "$old"; done
echo "PUBLISH-STORE: OK $(basename "$NEW") -> $WEB/v1"
