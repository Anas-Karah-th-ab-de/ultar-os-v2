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
[ "$fail" = 0 ] && echo "WURZEL-TEST: ALLES OK" || { echo "WURZEL-TEST: FEHLER"; exit 1; }
