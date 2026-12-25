#!/usr/bin/env bash
# Key ceremony of the GitHub delivery with the keys as GitHub secrets (docs/archiv/integration/delivery.md, "Key ceremony").
# Run by the OWNER on his own computer, from the repository root. No AWS, no server of his own.
#
#   key-ceremony.sh keys <dir>
#       makes the seven online keys in <dir> (0700, refuses to overwrite): Ed25519 store, system, os, update,
#       boot-kernel, boot-rescue; RSA 2048 sb-db (PKCS#8 PEM). <dir> is the only copy besides GitHub: keep it on an
#       encrypted USB stick, not on a network drive.
#   key-ceremony.sh github <dir> <owner/repo>
#       stores each key as a secret of the environment ultar-release (ULTAR_KEY_STORE, …, ULTAR_KEY_SB_DB) with `gh`
#       (gh auth login first; the environment must exist). GitHub keeps them encrypted and hands them only to a job
#       of that environment – main only, after the owner's approval.
#   key-ceremony.sh files <dir> <offline-root.secret> <from> <until>
#   key-ceremony.sh anchors
#   key-ceremony.sh rotation <old-update.secret> <serial>
#       as in kms-ceremony.sh (certificates of the start subkeys by the OFFLINE root, db certificate,
#       ultar-allowed-signers, public keys into tools/release/keys; device anchors; rotation document of the update
#       key), with the keys of <dir> through tools/release/secret-signer.sh.
#   key-ceremony.sh all <dir> <root.secret> <old-update.secret> <from> <until> <serial>
#       files, anchors and rotation in one go – what the workflow "Key setup" (.github/workflows/key-setup.yml)
#       runs in GitHub with the secrets of ultar-release; the owner needs no tools on his own computer.
#   key-ceremony.sh fresh <dir> <from> <until>
#       new start without the old update key (the owner's decision 2026-12-12): the new update key becomes the root
#       of the start chain (boot-root.ed25519) and the only update anchor; no rotation. Installed devices do not
#       take it – they are installed again with a medium of the delivery. Refused once the root is an offline key:
#       it would put an online key back in its place.
#   key-ceremony.sh wurzel <offline-dir>
#       the OFFLINE root of the start chain (OFFEN-PLAN 7.26 a, B32): a new Ed25519 secret in <offline-dir>/boot-root.secret
#       (0600, refuses to overwrite; on a computer without a network, the directory on an encrypted stick that never
#       goes online), its public half into boot-root.ed25519 and, for the updater, into
#       rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519 (images built from then on also take a key rotation from it).
#   key-ceremony.sh zertifikate <offline-dir> <from> <until>
#       second half, on the same computer without a network: the root certifies the start subkeys the delivery uses
#       now (their public halves are taken from tools/release/keys/boot-*.cert; no online key is needed there) for the
#       release numbers <from>..<until>. Then `tools/release/freigabe.sh wurzel` passes and the Release workflow
#       publishes normal releases again (with root = update key only pre-releases "not for production").
#       With a verity subkey (tools/release/keys/verity.ed25519, its public half) also verity.cert, the certificate of
#       the role `system`: sign-verity.sh signs with it once VERITY_KEY and VERITY_CERT name them (OFFEN-PLAN 7.34 b).
#   key-ceremony.sh rotation-wurzel <offline-dir> <serial> <public key file>...
#       the root replaces the update keys of the devices by the given ones (the update key is lost or stolen):
#       tools/release/keys/update-rotation-<serial>.wurzel.uuk. Devices whose image does not name the root refuse
#       it; for them the old update key signs the same serial (kms-ceremony.sh rotation) and stands first in the bundle.
#   key-ceremony.sh geraete-wurzel <offline-dir>
#       the KM root for device certificates (OFFEN-PLAN 7.17; docs/archiv/DEVICE-IDENTITY.md §12): a secret of its own in
#       <offline-dir>/km-root.secret, like the start chain's root on a computer without a network and never the same key; its
#       public half into rootfs/etc/ultar/km-roots/ultar.ed25519 (images built from then on know KM devices).
#   key-ceremony.sh geraete-linie <offline-dir> <line's public key> <model> <from> <until> <days>
#       allows a production line to certify the devices <from>..<until> of one model for <days> days:
#       <offline-dir>/line-<model>-<from>.cert. The line's key is made at the line (`ultar-fertigung keygen`) and stays there.
#
# The roots stay offline as before: the start-chain root (system/core/ultar-secure/keys/boot-root.ed25519 holds its
# public half) and Secure Boot's PK and KEK (tools/secureboot/sb.sh keys).
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
ED=(store system os update boot-kernel boot-rescue)
fail() { echo "KEY-CEREMONY: FEHLER ($*)" >&2; exit 1; }
ohne_netz() {
  bash "$REPO/tools/release/freigabe.sh" offline >/dev/null 2>&1 || [ "${WURZEL_MIT_NETZ:-0}" = 1 ] \
    || fail "network up: the root is used offline (WURZEL_MIT_NETZ=1 only for tests)"
}
werkzeug() {
  MK=${UVERITY_MK:-$REPO/target/release/uverity-mk}
  [ -x "$MK" ] || cargo build -q --release --locked -p ultar-verity --features werkzeug --bin uverity-mk --manifest-path "$REPO/Cargo.toml" || fail "uverity-mk"
}
fertigung() {
  FW=${ULTAR_FERTIGUNG:-$REPO/target/release/ultar-fertigung}
  [ -x "$FW" ] || cargo build -q --release --locked -p ultar-fertigung --manifest-path "$REPO/Cargo.toml" || fail "ultar-fertigung"
}
case "${1:-}" in
keys)
  D=${2:?key directory}
  mkdir -p "$D"; chmod 0700 "$D"
  umask 077
  for n in "${ED[@]}" sb-db; do [ ! -e "$D/$n.pem" ] || fail "$D/$n.pem exists"; done
  for n in "${ED[@]}"; do openssl genpkey -algorithm ed25519 -out "$D/$n.pem" || fail "keygen $n"; done
  openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$D/sb-db.pem" 2>/dev/null || fail "keygen sb-db"
  echo "KEY-CEREMONY: OK (7 keys in $D; next: key-ceremony.sh github $D <owner/repo>)" ;;
github)
  D=${2:?key directory}; GREPO=${3:?owner/repo}
  [[ $GREPO =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || fail "owner/repo"
  command -v gh >/dev/null || fail "gh missing (https://cli.github.com)"
  for n in "${ED[@]}" sb-db; do
    [ -r "$D/$n.pem" ] || fail "$D/$n.pem missing"
    var=ULTAR_KEY_$(printf '%s' "$n" | tr 'a-z-' 'A-Z_')
    gh secret set "$var" --env ultar-release --repo "$GREPO" <"$D/$n.pem" || fail "secret $var (environment ultar-release exists?)"
    echo "KEY-CEREMONY: $var set"
  done
  echo "KEY-CEREMONY: OK (7 secrets in the environment ultar-release of $GREPO)" ;;
files)
  D=${2:?key directory}; shift 2
  ULTAR_SIGNER=$REPO/tools/release/secret-signer.sh ULTAR_KEY_DIR=$(realpath "$D") \
    exec bash "$REPO/tools/release/kms-ceremony.sh" files "$@" ;;
anchors|rotation)
  exec bash "$REPO/tools/release/kms-ceremony.sh" "$@" ;;
all)
  D=${2:?key directory}; ROOT=${3:?root secret}; OLD=${4:?old update key}
  FROM=${5:?from version}; UNTIL=${6:?until version}; SERIAL=${7:?serial}
  bash "$0" files "$D" "$ROOT" "$FROM" "$UNTIL" || fail files
  bash "$0" anchors || fail anchors
  ULTAR_SIGNER=$REPO/tools/release/secret-signer.sh ULTAR_KEY_DIR=$(realpath "$D") \
    bash "$0" rotation "$OLD" "$SERIAL" || fail rotation
  echo "KEY-CEREMONY: OK (all: tools/release/keys, rootfs/etc/ultar)" ;;
fresh)
  D=${2:?key directory}; FROM=${3:?from version}; UNTIL=${4:?until version}
  # before `files` replaces the public keys the check compares with
  ! bash "$REPO/tools/release/freigabe.sh" wurzel >/dev/null 2>&1 \
    || fail "the root of the start chain is an offline key: fresh would replace it with the online update key"
  bash "$0" files "$D" ext:update "$FROM" "$UNTIL" || fail files
  bash "$0" anchors || fail anchors
  NEW=$(cat "$REPO/tools/release/keys/update.ed25519")
  [[ $NEW =~ ^[0-9a-f]{64}$ ]] || fail "new update key"
  printf '%s\n' "$NEW" >"$REPO/rootfs/etc/ultar/update-keys/km-code-craft.ed25519"
  BR=$REPO/system/core/ultar-secure/keys/boot-root.ed25519
  { grep -E '^[[:space:]]*(#|$)' "$BR" || true; printf '%s\n' "$NEW"; } >"$BR.new" && mv "$BR.new" "$BR"
  echo "KEY-CEREMONY: OK (fresh: root of the start chain and update anchor = new update key)" ;;
wurzel)
  D=${2:?offline directory}
  [ ! -e "$D/boot-root.secret" ] || fail "$D/boot-root.secret exists"
  ohne_netz
  mkdir -p "$D"; chmod 0700 "$D"
  werkzeug
  OUT=$("$MK" kern-keygen --out "$D/boot-root.secret") || fail "keygen"
  PUB=$(printf '%s\n' "$OUT" | sed -n 's/^public \([0-9a-f]\{64\}\) .*/\1/p')
  [[ $PUB =~ ^[0-9a-f]{64}$ ]] || fail "public key"
  for k in "$REPO"/rootfs/etc/ultar/update-keys/*.ed25519 "$REPO"/tools/release/keys/*.ed25519; do
    [ -e "$k" ] || continue
    ! grep -qi "$PUB" "$k" || fail "new root equals $k"
  done
  BR=$REPO/system/core/ultar-secure/keys/boot-root.ed25519
  { grep -E '^[[:space:]]*(#|$)' "$BR" || true; printf '%s\n' "$PUB"; } >"$BR.new" && mv "$BR.new" "$BR"
  mkdir -p "$REPO/rootfs/etc/ultar/update-keys/wurzel"
  printf '%s\n' "$PUB" >"$REPO/rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519"
  echo "KEY-CEREMONY: OK (offline root $PUB; next: key-ceremony.sh zertifikate $D <from> <until>)" ;;
zertifikate)
  D=${2:?offline directory}; FROM=${3:?from version}; UNTIL=${4:?until version}
  [ -r "$D/boot-root.secret" ] || fail "$D/boot-root.secret missing (key-ceremony.sh wurzel)"
  ohne_netz
  werkzeug
  K=$REPO/tools/release/keys
  T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
  for role in kernel rescue; do
    [ "$(stat -c %s "$K/boot-$role.cert")" = 128 ] || fail "$K/boot-$role.cert"
    SUB=$(od -An -v -tx1 -j24 -N32 "$K/boot-$role.cert" | tr -d ' \n')
    "$MK" kern-cert --root "$D/boot-root.secret" --sub "$SUB" --roles "$role" --from "$FROM" --until "$UNTIL" \
      --out "$T/boot-$role.cert" || fail "certificate of boot-$role"
  done
  if [ -e "$K/verity.ed25519" ]; then
    SUB=$(grep -xE '[0-9a-f]{64}' "$K/verity.ed25519") || fail "$K/verity.ed25519"
    "$MK" kern-cert --root "$D/boot-root.secret" --sub "$SUB" --roles system --from "$FROM" --until "$UNTIL" \
      --out "$T/verity.cert" || fail "certificate of verity"
  fi
  mkdir "$T/before"; cp "$K"/{boot-kernel,boot-rescue}.cert "$T/before/"
  [ ! -e "$K/verity.cert" ] || cp "$K/verity.cert" "$T/before/"
  cp "$T"/*.cert "$K/"
  # the updater's copy of the root (rotation by the root): the one that signed these certificates
  WU=$REPO/rootfs/etc/ultar/update-keys/wurzel; mkdir -p "$WU"
  [ ! -e "$WU/ultar.ed25519" ] || cp "$WU/ultar.ed25519" "$T/before/"
  python3 -I - "$T/boot-kernel.cert" "$REPO/system/core/ultar-secure/keys/boot-root.ed25519" >"$WU/ultar.ed25519" <<'PY' || true
import hashlib, sys
cert = open(sys.argv[1], "rb").read()
for z in map(str.strip, open(sys.argv[2], encoding="utf-8")):
    if z and z[0] != "#" and hashlib.sha256(bytes.fromhex(z)).digest()[:8] == cert[56:64]:
        print(z.lower())
PY
  bash "$REPO/tools/release/freigabe.sh" wurzel \
    || { cp "$T"/before/*.cert "$K/"
         [ -e "$T/before/verity.cert" ] || rm -f "$K/verity.cert"
         if [ -e "$T/before/ultar.ed25519" ]; then cp "$T/before/ultar.ed25519" "$WU/"; else rm -f "$WU/ultar.ed25519"; fi
         fail "the certificates do not fit boot-root.ed25519 (nothing changed)"; }
  echo "KEY-CEREMONY: OK (start subkeys certified for $FROM..$UNTIL; commit boot-root.ed25519, update-keys/wurzel and the certificates, never $D)" ;;
rotation-wurzel)
  D=${2:?offline directory}; SERIAL=${3:?serial}; shift 3
  [ $# -ge 1 ] || fail "public key file"
  [[ $SERIAL =~ ^[1-9][0-9]*$ ]] || fail "serial"
  [ -r "$D/boot-root.secret" ] || fail "$D/boot-root.secret missing (key-ceremony.sh wurzel)"
  ohne_netz
  US=${UUPDATE_SIGN:-$REPO/target/release/uupdate-sign}
  [ -x "$US" ] || cargo build -q --release --locked -p ultar-update --bin uupdate-sign --manifest-path "$REPO/Cargo.toml" || fail "uupdate-sign"
  PUBS=(); for p in "$@"; do PUBS+=(--public "$p"); done
  # the name sorts behind update-rotation-<serial>.uuk: old devices must meet their own link first
  OUT=$REPO/tools/release/keys/update-rotation-$SERIAL.wurzel.uuk
  "$US" rotate --wurzel --key "$D/boot-root.secret" --serial "$SERIAL" --created "$(date +%s)" "${PUBS[@]}" --out "$OUT" \
    --lang en || fail "rotate"
  echo "KEY-CEREMONY: OK ($OUT)" ;;
geraete-wurzel)
  D=${2:?offline directory}
  [ ! -e "$D/km-root.secret" ] || fail "$D/km-root.secret exists"
  ohne_netz
  mkdir -p "$D"; chmod 0700 "$D"
  fertigung
  PUB=$("$FW" keygen --out "$D/km-root.secret" | sed -n 's/^public \([0-9a-f]\{64\}\)$/\1/p')
  [[ $PUB =~ ^[0-9a-f]{64}$ ]] || fail "keygen"
  mkdir -p "$REPO/rootfs/etc/ultar/km-roots"
  printf '# KM root for device certificates, made %s (key-ceremony.sh geraete-wurzel)\n%s\n' "$(date -u +%F)" "$PUB" \
    >"$REPO/rootfs/etc/ultar/km-roots/ultar.ed25519"
  echo "KEY-CEREMONY: OK (KM root $PUB; commit rootfs/etc/ultar/km-roots/ultar.ed25519, never $D; next: geraete-linie)" ;;
geraete-linie)
  D=${2:?offline directory}; LINIE=${3:?public key of the line}; M=${4:?model}; FROM=${5:?from}; UNTIL=${6:?until}; DAYS=${7:?days}
  [ -r "$D/km-root.secret" ] || fail "$D/km-root.secret missing (key-ceremony.sh geraete-wurzel)"
  ohne_netz
  fertigung
  # neither key of the start chain or of the delivery may certify devices
  ! grep -rqi "$LINIE" "$REPO/tools/release/keys" "$REPO/system/core/ultar-secure/keys" "$REPO/rootfs/etc/ultar" \
    || fail "the line's key is a key of the delivery or a root"
  OUT=$D/line-$M-$FROM.cert
  "$FW" line --root "$D/km-root.secret" --key "$LINIE" --model "$M" --from "$FROM" --until "$UNTIL" --days "$DAYS" --out "$OUT" \
    || fail "certificate of the line"
  echo "KEY-CEREMONY: OK ($OUT; it goes to the production line, the root does not)" ;;
*) sed -n '4,56p' "$0" >&2; exit 2 ;;
esac
