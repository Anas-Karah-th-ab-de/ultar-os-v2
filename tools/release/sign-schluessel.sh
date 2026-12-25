#!/usr/bin/env bash
# The encrypted volume of the signing service's keys (/opt/ultar/schluessel; ULTAR_SIGN_BASE changes /opt/ultar) (docs/archiv/integration/delivery.md, "Signing service"), run by the
# owner as root on the machine of sign-dienst-einrichten.sh. The passphrase is typed by the owner and stored nowhere;
# after every restart of the machine the volume is closed until the owner opens it again.
#
#   sign-schluessel.sh anlegen            makes the LUKS container /opt/ultar/schluessel.luks (asks for the passphrase)
#   sign-schluessel.sh oeffnen            opens and mounts it on /opt/ultar/schluessel (after a restart)
#   sign-schluessel.sh einlegen <dir>     copies the seven online keys (<name>.pem) from <dir> into it, checks each
#                                         against the public key the repository trusts, prints what it found
#   sign-schluessel.sh schliessen         unmounts and closes it: the service signs nothing until it is opened
#   sign-schluessel.sh status
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "SCHLUESSEL: als root ausführen" >&2; exit 1; }
BASE=${ULTAR_SIGN_BASE:-/opt/ultar}
IMG=$BASE/schluessel.luks MAP=ultar-keys MNT=$BASE/schluessel
KEYS="store system os update boot-kernel boot-rescue sb-db"
ROOT=$(cd "$(dirname "$0")/../.." && pwd -P)
fail() { echo "SCHLUESSEL: $*" >&2; exit 1; }
id ultar-signer >/dev/null 2>&1 || fail "erst sign-dienst-einrichten.sh"

oeffnen() {
  [ -e "/dev/mapper/$MAP" ] || cryptsetup open "$IMG" "$MAP"
  mountpoint -q "$MNT" || mount -o nodev,nosuid,noexec "/dev/mapper/$MAP" "$MNT"
  install -d -m 700 -o ultar-signer -g ultar-signer "$MNT/keys"
  echo "SCHLUESSEL: offen ($MNT/keys)"
}

case "${1:-}" in
  anlegen)
    # a file from an attempt that stopped before luksFormat holds nothing: it is replaced
    if [ -e "$IMG" ] && ! cryptsetup isLuks "$IMG"; then rm -f "$IMG"; fi
    [ ! -e "$IMG" ] || fail "$IMG gibt es schon (verschlüsselt) - oeffnen, nicht anlegen"
    install -d -m 755 "$BASE" "$MNT"
    fallocate -l 64M "$IMG"; chmod 600 "$IMG"
    echo "SCHLUESSEL: gleich fragt cryptsetup: Bestätigung mit YES in GROSSBUCHSTABEN, dann zweimal die Passphrase"
    cryptsetup luksFormat --type luks2 --pbkdf argon2id "$IMG" || { rm -f "$IMG"; fail "abgebrochen, nichts angelegt"; }
    cryptsetup open "$IMG" "$MAP"
    mkfs.ext4 -q -L ultar-keys "/dev/mapper/$MAP"
    oeffnen ;;
  oeffnen) oeffnen ;;
  einlegen)
    src=${2:?"einlegen <Ordner mit den sieben .pem>"}
    mountpoint -q "$MNT" || fail "erst oeffnen"
    # der Unterschlüssel für Systempartitionen (OFFEN-PLAN 7.34 b), wenn es ihn gibt
    [ ! -e "$src/verity.pem" ] || KEYS="$KEYS verity"
    for n in $KEYS; do
      [ -r "$src/$n.pem" ] || fail "$src/$n.pem fehlt"
      openssl pkey -in "$src/$n.pem" -noout 2>/dev/null || fail "$n.pem ist kein privater Schlüssel"
    done
    for n in $KEYS; do
      install -m 600 -o ultar-signer -g ultar-signer "$src/$n.pem" "$MNT/keys/$n.pem"
      hex=$(openssl pkey -in "$MNT/keys/$n.pem" -pubout -outform DER | od -An -v -tx1 | tr -d ' \n')
      want="$ROOT/tools/release/keys/$n.ed25519"
      if [ -f "$want" ] && [ "$n" != sb-db ]; then
        grep -v '^#' "$want" | tr -d ' \n' | grep -qi "${hex: -64}" && echo "ok    $n (passt zu tools/release/keys/$n.ed25519)" \
          || echo "WARN  $n passt NICHT zu tools/release/keys/$n.ed25519"
      else
        echo "ok    $n eingelegt (öffentlich: ${hex: -64})"
      fi
    done
    sync
    echo "SCHLUESSEL: eingelegt - die Quelle $src jetzt sicher löschen oder offline verwahren" ;;
  schliessen)
    ! mountpoint -q "$MNT" || umount "$MNT"
    [ ! -e "/dev/mapper/$MAP" ] || cryptsetup close "$MAP"
    echo "SCHLUESSEL: geschlossen" ;;
  status)
    if mountpoint -q "$MNT"; then echo "offen: $(ls "$MNT/keys" 2>/dev/null | tr '\n' ' ')"; else echo "geschlossen"; fi ;;
  *) sed -n '2,12p' "$0"; exit 2 ;;
esac
