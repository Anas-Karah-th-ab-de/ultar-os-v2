#!/usr/bin/env bash
# Key ceremony of the GitHub delivery with the keys as GitHub secrets (docs/integration/delivery.md, "Key ceremony").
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
#       take it – they are installed again with a medium of the delivery.
#   key-ceremony.sh wurzel <offline-dir>
#       the OFFLINE root of the start chain (OFFEN-PLAN 7.26 a, B32): a new Ed25519 secret in <offline-dir>/boot-root.secret
#       (0600, refuses to overwrite; on a computer without a network, the directory on an encrypted stick that never
#       goes online), its public half into boot-root.ed25519. Then `files <dir> <offline-dir>/boot-root.secret <from>
#       <until>` certifies the start subkeys with it and `tools/release/freigabe.sh wurzel` passes: the Release
#       workflow publishes normal releases again (with root = update key only pre-releases "not for production").
#
# The roots stay offline as before: the start-chain root (system/core/ultar-secure/keys/boot-root.ed25519 holds its
# public half) and Secure Boot's PK and KEK (tools/secureboot/sb.sh keys).
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
ED=(store system os update boot-kernel boot-rescue)
fail() { echo "KEY-CEREMONY: FEHLER ($*)" >&2; exit 1; }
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
  if ! bash "$REPO/tools/release/freigabe.sh" offline >/dev/null 2>&1; then
    [ "${WURZEL_MIT_NETZ:-0}" = 1 ] || fail "network up: the root is made offline (WURZEL_MIT_NETZ=1 only for tests)"
  fi
  mkdir -p "$D"; chmod 0700 "$D"
  MK=${UVERITY_MK:-$REPO/target/release/uverity-mk}
  [ -x "$MK" ] || cargo build -q --release --locked -p ultar-verity --features werkzeug --bin uverity-mk --manifest-path "$REPO/Cargo.toml" || fail "uverity-mk"
  OUT=$("$MK" kern-keygen --out "$D/boot-root.secret") || fail "keygen"
  PUB=$(printf '%s\n' "$OUT" | sed -n 's/^public \([0-9a-f]\{64\}\) .*/\1/p')
  [[ $PUB =~ ^[0-9a-f]{64}$ ]] || fail "public key"
  for k in "$REPO"/rootfs/etc/ultar/update-keys/*.ed25519 "$REPO"/tools/release/keys/*.ed25519; do
    [ -e "$k" ] || continue
    ! grep -qi "$PUB" "$k" || fail "new root equals $k"
  done
  BR=$REPO/system/core/ultar-secure/keys/boot-root.ed25519
  { grep -E '^[[:space:]]*(#|$)' "$BR" || true; printf '%s\n' "$PUB"; } >"$BR.new" && mv "$BR.new" "$BR"
  echo "KEY-CEREMONY: OK (offline root $PUB; next: key-ceremony.sh files <dir> $D/boot-root.secret <from> <until>)" ;;
*) sed -n '4,34p' "$0" >&2; exit 2 ;;
esac
