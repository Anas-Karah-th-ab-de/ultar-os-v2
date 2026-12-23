#!/usr/bin/env bash
# The offline-root ceremony of the start chain (key-ceremony.sh wurzel, zertifikate; freigabe.sh wurzel) in a scratch
# tree with throw-away keys: today's state is refused, the first half alone too, after both halves the check passes and
# the subkeys are the same; a root that is any online key, a second root that is
# one, a foreign root and `fresh` over an offline root are refused. No real secret is read.
#   UVERITY_MK (or ULTAR_TOOLS with uverity-mk in it): the built tool, else target/release/uverity-mk is built.
# Verdict line: "WURZEL-TEST: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
MK=${UVERITY_MK:-${ULTAR_TOOLS:+$ULTAR_TOOLS/uverity-mk}}
if [ -z "$MK" ]; then
  cargo build -q --release --locked -p ultar-verity --features werkzeug --bin uverity-mk
  MK=$PWD/target/release/uverity-mk
fi
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
fail=0
ok() { if "${@:2}" >"$W/log" 2>&1; then echo "ok    $1"; else echo "FAIL  $1"; cat "$W/log"; fail=1; fi; }
# refused <name> <reason in the output> <command...>
refused() {
  if "${@:3}" >"$W/log" 2>&1; then echo "FAIL  $1 (angenommen)"; fail=1
  elif grep -q -- "$2" "$W/log"; then echo "ok    $1 (abgelehnt)"
  else echo "FAIL  $1 (anderer Grund)"; cat "$W/log"; fail=1; fi
}
B=$W/baum
mkdir -p "$B/tools" "$B/system/core/ultar-secure" "$B/rootfs/etc"
cp -r tools/release "$B/tools/"; cp -r system/core/ultar-secure/keys "$B/system/core/ultar-secure/"; cp -r rootfs/etc/ultar "$B/rootfs/etc/"
ROOTS=$B/system/core/ultar-secure/keys/boot-root.ed25519; K=$B/tools/release/keys
# online keys of this test instead of the real public ones: the subkeys certified by the update key, as `fresh` leaves it
keygen() { "$MK" kern-keygen --out "$W/$1.secret" | awk '{print $2}'; }
UPDATE=$(keygen update); SYSTEM=$(keygen system); KERNEL=$(keygen boot-kernel); RESCUE=$(keygen boot-rescue)
echo "$UPDATE" >"$ROOTS"; echo "$UPDATE" >"$K/update.ed25519"; echo "$UPDATE" >"$B/rootfs/etc/ultar/update-keys/km-code-craft.ed25519"
echo "$SYSTEM" >"$K/system.ed25519"; echo "$SYSTEM" >"$B/rootfs/etc/ultar/trusted-keys/system/km-code-craft.ed25519"
"$MK" kern-cert --root "$W/update.secret" --sub "$KERNEL" --roles kernel --from 1 --until 9 --out "$K/boot-kernel.cert" >/dev/null
"$MK" kern-cert --root "$W/update.secret" --sub "$RESCUE" --roles rescue --from 1 --until 9 --out "$K/boot-rescue.cert" >/dev/null
export UVERITY_MK=$MK WURZEL_MIT_NETZ=1
wurzel() { bash "$B/tools/release/freigabe.sh" wurzel; }
zeremonie() { bash "$B/tools/release/key-ceremony.sh" "$@"; }

VERITY=$(keygen verity); echo "$VERITY" >"$K/verity.ed25519"

refused "Wurzel = Update-Schlüssel" "Online-Schlüssel" wurzel
ok "erste Hälfte: neue Wurzel" zeremonie wurzel "$W/offline"
refused "nur die erste Hälfte: Zertifikate der alten Wurzel" "stammt nicht von der Wurzel" wurzel
refused "die Wurzel wird nicht überschrieben" "exists" zeremonie wurzel "$W/offline"
ok "zweite Hälfte: Unterschlüssel zertifiziert, Tor offen" zeremonie zertifikate "$W/offline" 5 7
ok "Tor nach der Zeremonie" wurzel
for r in "kernel $KERNEL" "rescue $RESCUE"; do
  set -- $r
  [ "$(od -An -v -tx1 -j24 -N32 "$K/boot-$1.cert" | tr -d ' \n')" = "$2" ] && echo "ok    Unterschlüssel $1 unverändert" || { echo "FAIL  Unterschlüssel $1"; fail=1; }
done
# the system partition under the root (OFFEN-PLAN 7.34 b): a small image signed by the certified subkey
R=$(cat "$ROOTS" | grep -xE '[0-9a-f]{64}')
abbild() { # <file> <version>
  mke2fs -q -t ext4 -O ^has_journal -b 4096 "$1" 4M >/dev/null 2>&1 && "$MK" format --image "$1" --rollback-index "$2" --salt "$(printf '%064d' 7)" >/dev/null 2>&1
}
abbild "$W/s6" 6; abbild "$W/s9" 9
ok "Systemabbild mit dem zertifizierten Unterschlüssel signiert" "$MK" sign --image "$W/s6" --key "$W/verity.secret" --cert "$K/verity.cert"
ok "der Kern nimmt es unter dieser Wurzel" "$MK" check --image "$W/s6" --root "$R"
refused "unter einer anderen Wurzel nicht" "unknown-root" "$MK" check --image "$W/s6" --root "$UPDATE"
refused "älter als die Untergrenze nicht" "aelter" "$MK" check --image "$W/s6" --root "$R" --floor 7
refused "eine Fassung außerhalb des Zertifikats wird nicht signiert" "cert-range" "$MK" sign --image "$W/s9" --key "$W/verity.secret" --cert "$K/verity.cert"
refused "der Kern-Unterschlüssel signiert kein Systemabbild" "cert-role" "$MK" sign --image "$W/s6" --key "$W/boot-kernel.secret" --cert "$K/boot-kernel.cert"
"$MK" sign --image "$W/s6" --key "$W/update.secret" >/dev/null
refused "ein fremder Schlüssel ohne Zertifikat gilt nicht" "unbekannten Signierer" "$MK" check --image "$W/s6" --root "$R"
[ "$(cat "$B/rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519")" = "$R" ] && echo "ok    der Updater kennt die Wurzel" || { echo "FAIL  update-keys/wurzel"; fail=1; }
US=${UUPDATE_SIGN:-${ULTAR_TOOLS:+$ULTAR_TOOLS/uupdate-sign}}
if [ -z "$US" ] || [ ! -x "$US" ]; then cargo build -q --release --locked -p ultar-update --bin uupdate-sign; US=$PWD/target/release/uupdate-sign; fi
export UUPDATE_SIGN=$US
NEU=$(keygen update-neu); echo "$NEU" >"$W/update-neu.ed25519"
ok "die Wurzel ersetzt den Update-Schlüssel" zeremonie rotation-wurzel "$W/offline" 1 "$W/update-neu.ed25519"
grep -aq "key=$NEU" "$K/update-rotation-1.wurzel.uuk" && echo "ok    das Dokument nennt den neuen Schlüssel" || { echo "FAIL  Rotationsdokument"; fail=1; }
[ "$(printf '%s\n' update-rotation-1.wurzel.uuk update-rotation-1.uuk | sort | head -1)" = update-rotation-1.uuk ] && echo "ok    im Bündel steht das Dokument der alten Geräte zuerst" || { echo "FAIL  Reihenfolge"; fail=1; }
echo "$UPDATE" >"$B/rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519"
refused "der Updater nennt eine andere Wurzel" "andere Wurzel" wurzel
echo "$R" >"$B/rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519"
cp "$ROOTS" "$W/gut"
refused "fresh über einer Offline-Wurzel" "offline key" zeremonie fresh "$W/keine" 1 2
cmp -s "$ROOTS" "$W/gut" && echo "ok    die Wurzel blieb stehen" || { echo "FAIL  fresh hat die Wurzel ersetzt"; fail=1; }
for k in "$SYSTEM" "$KERNEL"; do
  echo "$k" >"$ROOTS"; refused "Wurzel = anderer Online-Schlüssel (${k:0:8})" "Online-Schlüssel" wurzel
done
{ cat "$W/gut"; echo "$UPDATE"; } >"$ROOTS"; refused "zweite Wurzel = Update-Schlüssel" "Online-Schlüssel" wurzel
{ cat "$W/gut"; echo "keinschluessel"; } >"$ROOTS"; refused "unlesbare Zeile" "unlesbare Zeile" wurzel
cp "$W/gut" "$ROOTS"
mkdir "$W/fremd"; "$MK" kern-keygen --out "$W/fremd/boot-root.secret" >/dev/null
refused "Zertifikate einer fremden Wurzel" "do not fit" zeremonie zertifikate "$W/fremd" 5 7
ok "danach gelten die Zertifikate der eigenen Wurzel weiter" wurzel
# the same in one go with the secret encrypted (wurzel-tresor.sh); without WURZEL_MIT_NETZ: it cuts the network itself
echo "$UPDATE" >"$ROOTS"
tresor() { local kw=$1; shift; printf '%b' "$kw" | env -u WURZEL_MIT_NETZ WURZEL_TRESOR_TEST=1 bash "$B/tools/release/wurzel-tresor.sh" "$@"; }
G='nur-fuer-den-test-1234'
refused "Tresor: kurzes Kennwort" "zu kurz" tresor 'kurz\nkurz\n' neu 5 7 "$W/t.gpg"
refused "Tresor: Kennwörter verschieden" "verschieden" tresor "$G\\nanders-als-das-erste\\n" neu 5 7 "$W/t.gpg"
[ ! -e "$W/t.gpg" ] && grep -q "$UPDATE" "$ROOTS" && echo "ok    Tresor: danach nichts geändert" || { echo "FAIL  Tresor: Rest nach Abbruch"; fail=1; }
ok "Tresor: neue Wurzel verschlüsselt, Zertifikate" tresor "$G\\n$G\\n" neu 5 7 "$W/t.gpg"
ok "Tresor: Tor danach offen" wurzel
refused "Tresor: überschreibt nichts" "gibt es schon" tresor "$G\\n$G\\n" neu 5 7 "$W/t.gpg"
refused "Tresor: falsches Kennwort" "Kennwort falsch" tresor "falsches-kennwort-0000\\n" zertifikate "$W/t.gpg" 8 9
ok "Tresor: später neu zertifizieren" tresor "$G\\n" zertifikate "$W/t.gpg" 8 9
{ [ ! -s "$W/t.gpg" ] || grep -qaE "boot-root|secret" "$W/t.gpg"; } && { echo "FAIL  Tresor: Klartext in der Datei"; fail=1; } || echo "ok    Tresor: kein Klartext in der Datei"
TR=$(grep -xE '[0-9a-f]{64}' "$ROOTS")
[ "$(cat "$B/rootfs/etc/ultar/update-keys/wurzel/ultar.ed25519")" = "$TR" ] && echo "ok    Tresor: der Updater kennt die neue Wurzel" || { echo "FAIL  Tresor: update-keys/wurzel"; fail=1; }
abbild "$W/s8" 8
ok "Tresor: verity.cert gilt für den Verity-Unterschlüssel" "$MK" sign --image "$W/s8" --key "$W/verity.secret" --cert "$K/verity.cert"
ok "Tresor: der Kern nimmt das Systemabbild unter dieser Wurzel" "$MK" check --image "$W/s8" --root "$TR"
# without a verity subkey in the tree no certificate for one appears
rm "$K/verity.ed25519" "$K/verity.cert"
ok "Tresor: zertifizieren ohne Verity-Unterschlüssel" tresor "$G\\n" zertifikate "$W/t.gpg" 8 9
[ ! -e "$K/verity.cert" ] && echo "ok    Tresor: dann kein verity.cert" || { echo "FAIL  Tresor: verity.cert ohne Unterschlüssel"; fail=1; }
refused "Tresor: Rotation mit falschem Kennwort" "Kennwort falsch" tresor "falsches-kennwort-0000\\n" rotation-wurzel "$W/t.gpg" 2 "$W/update-neu.ed25519"
[ ! -e "$K/update-rotation-2.wurzel.uuk" ] && echo "ok    Tresor: dann kein Rotationsdokument" || { echo "FAIL  Tresor: Rotation trotz falschem Kennwort"; fail=1; }
ok "Tresor: Rotation der Update-Schlüssel durch die Wurzel" tresor "$G\\n" rotation-wurzel "$W/t.gpg" 2 "$W/update-neu.ed25519"
grep -aq "key=$NEU" "$K/update-rotation-2.wurzel.uuk" && echo "ok    Tresor: das Dokument nennt den neuen Schlüssel" || { echo "FAIL  Tresor: Rotationsdokument"; fail=1; }
# the throw-away root's secret itself: nowhere on the disk, neither in the tree nor in what the runs left behind
GEHEIM=$(printf '%s' "$G" | gpg --batch --quiet --decrypt --pinentry-mode loopback --passphrase-fd 0 "$W/t.gpg" 2>/dev/null | grep -xE '[0-9a-f]{64}')
if [ -z "$GEHEIM" ]; then echo "FAIL  Tresor: nicht lesbar für die Gegenprobe"; fail=1
elif grep -rqF "$GEHEIM" "$W" "${TMPDIR:-/tmp}"/tmp.* 2>/dev/null; then echo "FAIL  Tresor: das Geheimnis liegt auf der Platte"; fail=1
else echo "ok    Tresor: das Geheimnis liegt nirgends auf der Platte"; fi
[ "$fail" = 0 ] && echo "WURZEL-TEST: ALLES OK" || { echo "WURZEL-TEST: FEHLER"; exit 1; }
