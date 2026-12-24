#!/usr/bin/env bash
# Signs and publishes a system update on the release server (docs/archiv/SYSTEM-UPDATE.md). Run as root.
#
#   publish-update.sh keygen                      one time: makes the update key, prints the public key (hex)
#   publish-update.sh publish <dir> [channel]     <dir> from tools/release/build-release.sh (update-<edition>/:
#                                                 kernel.efi, system.ext4.xz, manifest.txt, uupdate-sign, uverity-mk,
#                                                 uverity-sign, SHA256SUMS)
# Before the manifest is signed, kernel.efi gets its start-image signature (sign-verity.sh kernel) and the verity
# area of system.ext4 is signed (sign-verity.sh image: the release kernel
# mounts a slot only with it, OFFEN-PLAN 7.3) and the manifest's digest of system.ext4 is made anew (size and
# verity root stay; only the signature in the area changed the bytes).
#
# The secret key stays here: /var/lib/ultar-sign/update/update.secret (root, 0400, directory 0700). Devices trust
# the public key from rootfs/etc/ultar/update-keys/. Nothing is built here: the manifest, the payloads and the
# signing tool come from the builder; this script only checks them, signs the manifest, joins the bundle (.uup),
# verifies it with the public key and hands it to ultraos-server (`admin publish-release`), which serves it at
# /v1/update/latest and /v1/update/file/<id>.
# ULTAR_UPDATE_KEYDIR and ULTAR_UPDATE_VOLUME exist for the staging run with throw-away keys
# (tools/release/sign-chain-staging.sh); the keys a device trusts are built into the checking tools, not chosen here.
# The GitHub delivery (tools/release/deliver.sh, docs/archiv/integration/delivery.md) sets
#   ULTAR_UPDATE_KEY=ext:update        the update key in the key service (ULTAR_SIGNER), not a file on this machine
#   ULTAR_UPDATE_PUBLIC=<file>         the public key the bundle is checked with (the one built into the devices)
#   ULTAR_UPDATE_OUT=<dir>             the bundle and its <bundle>.json go there instead of to ultraos-server
#   ULTAR_UPDATE_ROTATIONS=<dir>       every update-rotation-*.uuk there (name order) goes into the bundle: the key
#                                      rotations a device in the field needs to trust the signing key (SYSTEM-UPDATE.md §2.3)
# and then needs no root (there is no secret key file to protect).
set -euo pipefail
KEYDIR=${ULTAR_UPDATE_KEYDIR:-/var/lib/ultar-sign/update}
SECRET=${ULTAR_UPDATE_KEY:-$KEYDIR/update.secret}
PUBLIC=${ULTAR_UPDATE_PUBLIC:-$KEYDIR/km-code-craft.ed25519}
VOLUME=${ULTAR_UPDATE_VOLUME:-/var/lib/docker/volumes/ultar_ultar_daten/_data}
OUT=${ULTAR_UPDATE_OUT:-}
fail() { echo "PUBLISH-UPDATE: FEHLER ($*)"; exit 1; }
case "$SECRET" in
ext:?*) [ -n "${ULTAR_SIGNER:-}" ] || fail "$SECRET needs ULTAR_SIGNER (the signer program)" ;;
*) [ "$(id -u)" = 0 ] || fail "run as root" ;;
esac

case "${1:-}" in
keygen)
  TOOL=${2:?the uupdate-sign program}
  [ -e "$SECRET" ] && fail "$SECRET exists; rotate with uupdate-sign rotate, never overwrite"
  install -d -m 0700 -o root -g root "$KEYDIR"
  (umask 077; "$TOOL" keygen --secret "$SECRET" --public "$PUBLIC" --lang en >/dev/null)
  chmod 0400 "$SECRET"; chmod 0444 "$PUBLIC"
  cat "$PUBLIC"
  ;;
publish)
  DIR=$(realpath "${2:?the update directory}")
  CHANNEL=${3:-stable}
  case "$SECRET" in ext:?*) ;; *) [ -r "$SECRET" ] || fail "no update key; run: publish-update.sh keygen <uupdate-sign>" ;; esac
  [ -r "$PUBLIC" ] || fail "no public update key $PUBLIC"
  [ -z "$OUT" ] || { OUT=$(realpath "$OUT"); [ -d "$OUT" ] || fail "no directory $OUT"; }
  cd "$DIR"
  [ -f system.ext4 ] || xz -d -k system.ext4.xz
  sha256sum -c --quiet SHA256SUMS || fail "checksums"
  # The signing program: the one the builder sent along, or – UUPDATE_SIGN, set by the portal's publish agent –
  # the program installed on this server (then nothing that was uploaded is executed).
  if [ -n "${UUPDATE_SIGN:-}" ]; then
    [ -x "$UUPDATE_SIGN" ] || fail "UUPDATE_SIGN is not a program: $UUPDATE_SIGN"
    TOOL=$UUPDATE_SIGN
  else
    chmod 0755 uupdate-sign; TOOL=./uupdate-sign
  fi
  # the verity programs: as for uupdate-sign – installed here (UVERITY_SIGN, UVERITY_MK; the portal's agent sets them,
  # then nothing uploaded runs) or sent along by the builder
  if [ -n "${UUPDATE_SIGN:-}" ] && { [ -z "${UVERITY_SIGN:-}" ] || [ -z "${UVERITY_MK:-}" ]; }; then
    fail "UUPDATE_SIGN is set, UVERITY_SIGN/UVERITY_MK are not (install them with install-portal-publish.sh)"
  fi
  VSIGN=${UVERITY_SIGN:-./uverity-sign}; VMK=${UVERITY_MK:-./uverity-mk}
  [ -n "${UVERITY_SIGN:-}" ] || chmod 0755 uverity-sign
  [ -n "${UVERITY_MK:-}" ] || chmod 0755 uverity-mk
  SIZE=$(stat -c %s system.ext4)
  grep -Eq "^payload=system $SIZE [0-9a-f]{64} [0-9a-f]{64}\$" manifest.txt || fail "manifest: system payload without verity root"
  VERITY_SECRET=$SECRET bash "$(dirname "$0")/sign-verity.sh" image "$VSIGN" "$VMK" system.ext4 || fail "verity signature of system.ext4"
  NEW=$(sha256sum system.ext4 | cut -d' ' -f1)
  sed -i -E "s/^payload=system $SIZE [0-9a-f]{64} /payload=system $SIZE $NEW /" manifest.txt
  grep -q "^payload=system $SIZE $NEW " manifest.txt || fail "manifest: digest of the signed system.ext4"
  # the start-image signature of the kernel (the A/B loader starts no unsigned kernel, P3.2/P3.5): 256 bytes behind
  # the PE image, version = the manifest's rollback_index; size and digest of the kernel payload are made anew
  RBI=$(sed -n 's/^rollback_index=//p' manifest.txt)
  KSIZE=$(stat -c %s kernel.efi)
  grep -Eq "^payload=kernel $KSIZE [0-9a-f]{64} -\$" manifest.txt || fail "manifest: kernel payload"
  VERITY_SECRET=$SECRET bash "$(dirname "$0")/sign-verity.sh" kernel "$VMK" kernel.efi kernel "$RBI" || fail "start-image signature of kernel.efi"
  KNEW=$(sha256sum kernel.efi | cut -d' ' -f1); KNSIZE=$(stat -c %s kernel.efi)
  sed -i -E "s/^payload=kernel $KSIZE [0-9a-f]{64} -\$/payload=kernel $KNSIZE $KNEW -/" manifest.txt
  grep -q "^payload=kernel $KNSIZE $KNEW -\$" manifest.txt || fail "manifest: digest of the signed kernel.efi"
  VER=$(sed -n 's/^version=//p' manifest.txt)
  EDITION=$(sed -n 's/^edition=//p' manifest.txt)
  ARCH=$(sed -n 's/^arch=//p' manifest.txt)
  [ "$(sed -n 's/^channel=//p' manifest.txt)" = "$CHANNEL" ] || fail "the manifest is for another channel"
  OUTF=ultar-os-$VER-$EDITION-$ARCH.uup
  "$TOOL" sign --manifest manifest.txt --key "$SECRET" --out manifest.sig --lang en >/dev/null
  ROTS=()
  if [ -n "${ULTAR_UPDATE_ROTATIONS:-}" ]; then
    for r in "$ULTAR_UPDATE_ROTATIONS"/update-rotation-*.uuk; do [ -f "$r" ] && ROTS+=(--rotation "$r"); done
  fi
  "$TOOL" bundle --signed manifest.sig --out "$OUTF" "${ROTS[@]}" --payload kernel=kernel.efi --payload system=system.ext4 --lang en >/dev/null
  KEYS=$(mktemp -d); cp "$PUBLIC" "$KEYS/km-code-craft.ed25519"
  "$TOOL" verify --bundle "$OUTF" --keys "$KEYS" --lang en || fail "the bundle does not verify with the public key"
  rm -rf "$KEYS"
  # ultraos-server keeps two legacy fields per release (the device checks the bundle itself): the
  # manifest's digest and the Ed25519 signature from the signed manifest (its last 64 bytes).
  ROOTHASH=$(sha256sum manifest.txt | cut -d' ' -f1)
  SIG=$(tail -c 64 manifest.sig | base64 -w0)
  if [ -n "$OUT" ]; then
    # the GitHub delivery: bundle + description; ultar-delivery.json and the portal serve them (no server here)
    cp "$OUTF" "$OUT/$OUTF.part" && mv "$OUT/$OUTF.part" "$OUT/$OUTF"
    printf '{"channel":"%s","version":"%s","arch":"%s","edition":"%s","roothash":"%s","sig":"%s","file":"%s","size":%s,"sha256":"%s"}\n' \
      "$CHANNEL" "$VER" "$ARCH" "$EDITION" "$ROOTHASH" "$SIG" "$OUTF" "$(stat -c %s "$OUTF")" \
      "$(sha256sum "$OUTF" | cut -d' ' -f1)" >"$OUT/$OUTF.json"
    echo "PUBLISH-UPDATE: ALLES OK ($VER, $CHANNEL, $EDITION) -> $OUT/$OUTF"
    exit 0
  fi
  INC=$VOLUME/incoming; install -d -m 0755 "$INC"
  cp "$OUTF" "$INC/"
  printf '{"channel":"%s","version":"%s","arch":"%s","edition":"%s","roothash":"%s","sig":"%s"}\n' \
    "$CHANNEL" "$VER" "$ARCH" "$EDITION" "$ROOTHASH" "$SIG" >"$INC/$OUTF.json"
  chmod 0644 "$INC/$OUTF" "$INC/$OUTF.json"
  docker exec ultar_server ultraos-server admin publish-release "/var/lib/ultraos/incoming/$OUTF.json" \
    "/var/lib/ultraos/incoming/$OUTF" || fail "ultraos-server publish-release"
  rm -f "$INC/$OUTF" "$INC/$OUTF.json"
  sha256sum "$OUTF"
  curl -fsS "http://127.0.0.1:8096/v1/update/latest?channel=$CHANNEL&arch=$ARCH&edition=$EDITION"; echo
  echo "PUBLISH-UPDATE: ALLES OK ($VER, $CHANNEL, $EDITION)"
  ;;
*)
  sed -n '2,7p' "$0"; exit 2 ;;
esac
