#!/usr/bin/env bash
# The offline root of the start chain for an owner without a second computer (OFFEN-PLAN 7.26 a, B32): both halves of
# key-ceremony.sh (wurzel, zertifikate) in one go, the secret only in memory and in a process group without a network,
# then encrypted with a passphrase the owner types here. Only the encrypted file leaves this script; it may be kept in
# two places (cloud storage and a stick). Weaker than a computer that never had a network: whoever controls THIS
# computer during the run can read the secret. Far better than today's root, which is an online key.
#
#   wurzel-tresor.sh neu <from> <until> <out.gpg>     new root, certificates for the release numbers, encrypted secret
#   wurzel-tresor.sh zertifikate <in.gpg> <from> <until>   later: certify again with the kept root; with
#                                                          tools/release/keys/verity.ed25519 also verity.cert (7.34 b)
#   wurzel-tresor.sh rotation-wurzel <in.gpg> <serial> <public key file>...   the root replaces the devices' update keys
#                                                          (key-ceremony.sh rotation-wurzel): the key is lost or stolen
# `neu` and `zertifikate` also keep rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519, the updater's copy of the root.
# UVERITY_MK, UUPDATE_SIGN: the built tools (else they are built before the network is cut). The passphrase comes from the terminal; from
# stdin only with WURZEL_TRESOR_TEST=1 (tools/release/test-wurzel.sh).
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
fail() { echo "WURZEL-TRESOR: FEHLER ($*)" >&2; exit 1; }
hilfe() { sed -n '2,17p' "$0"; exit 2; }
[ $# = 4 ] || { [ "${1:-}" = rotation-wurzel ] && [ $# -ge 4 ]; } || hilfe
command -v gpg >/dev/null || fail "gpg fehlt"

if [ "${WURZEL_TRESOR_INNEN:-0}" != 1 ]; then
  MK=${UVERITY_MK:-$REPO/target/release/uverity-mk}
  [ -x "$MK" ] || cargo build -q --release --locked -p ultar-verity --features werkzeug --bin uverity-mk \
    --manifest-path "$REPO/Cargo.toml" || fail "uverity-mk"
  US=${UUPDATE_SIGN:-$REPO/target/release/uupdate-sign}
  if [ "$1" = rotation-wurzel ] && [ ! -x "$US" ]; then
    cargo build -q --release --locked -p ultar-update --bin uupdate-sign --manifest-path "$REPO/Cargo.toml" || fail "uupdate-sign"
  fi
  # a user namespace of its own: a network namespace with nothing in it, a tmpfs nobody else sees
  if unshare --user --map-root-user --net --mount true 2>/dev/null; then
    WURZEL_TRESOR_INNEN=1 UVERITY_MK=$MK UUPDATE_SIGN=$US exec unshare --user --map-root-user --net --mount --fork "$0" "$@"
  fi
  # Ubuntu 24.04 without the AppArmor exception refuses user namespaces: the same namespaces through sudo, files stay the caller's
  SU=(sudo); [ "${WURZEL_TRESOR_TEST:-0}" != 1 ] || SU=(sudo -n)
  exec "${SU[@]}" env WURZEL_TRESOR_INNEN=1 WURZEL_TRESOR_TEST="${WURZEL_TRESOR_TEST:-0}" UVERITY_MK="$MK" UUPDATE_SIGN="$US" \
    unshare --net --mount --fork "$0" "$@"
fi

mount -t sysfs none /sys || fail "sysfs"  # shows the empty network of this namespace, freigabe.sh offline reads it
umask 077
O=$(mktemp -d)  # the public half of the work: a copy of the files the ceremony changes
R=$(mktemp -d); mount -t tmpfs -o size=4m,mode=0700,nosuid,nodev,noexec none "$R" || fail "tmpfs"
eigner() { # what this run wrote belongs to who called sudo
  [ -n "${SUDO_UID:-}" ] || return 0
  chown -R "$SUDO_UID:$SUDO_GID" "$REPO"/{system/core/ultar-secure/keys,tools/release/keys,rootfs/etc/ultar/update-keys} 2>/dev/null
  [ "$WAS" != neu ] || [ ! -e "$AUS" ] || chown "$SUDO_UID:$SUDO_GID" "$AUS"
}
WAS=$1; AUS=${4:-}
trap 'eigner; find "$R" -type f -exec shred -u {} + 2>/dev/null; umount "$R" 2>/dev/null; rmdir "$R" 2>/dev/null; rm -rf "$O"' EXIT
mkdir "$R/gpg"; export GNUPGHOME=$R/gpg
frage() { # <text>
  if [ "${WURZEL_TRESOR_TEST:-0}" = 1 ]; then IFS= read -r KW; else
    [ -t 0 ] || fail "kein Terminal für das Kennwort"
    IFS= read -rs -p "$1: " KW </dev/tty; echo >/dev/tty
  fi
}
zu() { gpg --batch --quiet --symmetric --cipher-algo AES256 --s2k-mode 3 --s2k-digest-algo SHA512 --s2k-count 65011712 \
  --pinentry-mode loopback --passphrase-fd 3 --output "$2" "$1" 3<<<"$KW"; }
auf() { gpg --batch --quiet --decrypt --pinentry-mode loopback --passphrase-fd 3 --output "$2" "$1" 3<<<"$KW" 2>/dev/null; }

case "$1" in
neu)
  OUT=$4; [ ! -e "$OUT" ] || fail "$OUT gibt es schon"
  frage "Neues Kennwort für den Wurzelschlüssel (mindestens 16 Zeichen)"; K1=$KW
  [ ${#K1} -ge 16 ] || fail "Kennwort zu kurz (mindestens 16 Zeichen)"
  frage "Noch einmal"; [ "$K1" = "$KW" ] || fail "Kennwörter verschieden"
  # the encrypted file is written and read back before anything in the repository changes
  B=$O/baum; mkdir -p "$B/tools/release" "$B/system/core/ultar-secure" "$B/rootfs/etc"
  cp -r "$REPO"/tools/release/{key-ceremony.sh,freigabe.sh,keys} "$B/tools/release/"; cp -r "$REPO/system/core/ultar-secure/keys" "$B/system/core/ultar-secure/"
  cp -r "$REPO/rootfs/etc/ultar" "$B/rootfs/etc/"
  bash "$B/tools/release/key-ceremony.sh" wurzel "$R/w" || fail "Wurzel"
  bash "$B/tools/release/key-ceremony.sh" zertifikate "$R/w" "$2" "$3" || fail "Zertifikate"
  zu "$R/w/boot-root.secret" "$R/z.gpg" || fail "Verschlüsseln"
  auf "$R/z.gpg" "$R/probe" && cmp -s "$R/w/boot-root.secret" "$R/probe" || fail "Gegenprobe des Tresors"
  cp "$R/z.gpg" "$OUT" && cmp -s "$R/z.gpg" "$OUT" || fail "$OUT"
  cp "$B/system/core/ultar-secure/keys/boot-root.ed25519" "$REPO/system/core/ultar-secure/keys/"
  cp "$B"/tools/release/keys/boot-{kernel,rescue}.cert "$REPO/tools/release/keys/"
  [ ! -e "$B/tools/release/keys/verity.cert" ] || cp "$B/tools/release/keys/verity.cert" "$REPO/tools/release/keys/"
  mkdir -p "$REPO/rootfs/etc/ultar/update-keys/wurzel"
  cp "$B/rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519" "$REPO/rootfs/etc/ultar/update-keys/wurzel/"
  echo "WURZEL-TRESOR: OK (verschlüsselt: $OUT; ohne das Kennwort ist die Wurzel verloren)" ;;
zertifikate)
  [ -r "$2" ] || fail "$2"
  frage "Kennwort des Wurzelschlüssels"
  mkdir "$R/w"; auf "$2" "$R/w/boot-root.secret" || fail "Kennwort falsch oder Datei beschädigt"
  bash "$REPO/tools/release/key-ceremony.sh" zertifikate "$R/w" "$3" "$4" || fail "Zertifikate"
  echo "WURZEL-TRESOR: OK (Zertifikate für $3..$4)" ;;
rotation-wurzel)
  [ -r "$2" ] || fail "$2"
  SERIAL=$3; TRESOR=$2; shift 3
  for p in "$@"; do [ -r "$p" ] || fail "$p"; done
  frage "Kennwort des Wurzelschlüssels"
  mkdir "$R/w"; auf "$TRESOR" "$R/w/boot-root.secret" || fail "Kennwort falsch oder Datei beschädigt"
  bash "$REPO/tools/release/key-ceremony.sh" rotation-wurzel "$R/w" "$SERIAL" "$@" || fail "Rotation"
  echo "WURZEL-TRESOR: OK (Rotation $SERIAL durch die Wurzel)" ;;
*) hilfe ;;
esac
