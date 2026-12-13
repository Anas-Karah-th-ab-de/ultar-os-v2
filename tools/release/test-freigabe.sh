#!/usr/bin/env bash
# Staging test of the production path's approvals (tools/release/freigabe.sh, freigabe-signer.sh) with throw-away keys:
# two people approve, the signer signs; one approval, a changed file, an added file, a foreign key or a second approval
# of the same person are refused. Verdict line: "FREIGABE-TEST: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
fail=0
check() { if [ "$2" = 0 ]; then echo "ok    $1"; else echo "FAIL  $1"; fail=1; fi; }
refused() { if [ "$2" != 0 ]; then echo "ok    $1 (abgelehnt)"; else echo "FAIL  $1 (angenommen)"; fail=1; fi; }
for p in anna bert fremd; do ssh-keygen -q -t ed25519 -N "" -C "$p" -f "$W/$p"; done
{ echo "anna namespaces=\"ultar-freigabe\" $(cut -d' ' -f1,2 "$W/anna.pub")"; echo "bert namespaces=\"ultar-freigabe\" $(cut -d' ' -f1,2 "$W/bert.pub")"; } > "$W/signers"
export FREIGABE_SIGNERS="$W/signers"
mkdir -p "$W/rel/update"; echo kern > "$W/rel/update/kernel.efi"; echo system > "$W/rel/update/system.ext4"
bash tools/release/freigabe.sh liste "$W/rel" "$W/f.txt" >/dev/null
# a stand-in for the real signer: prints what it was asked
printf '#!/bin/sh\necho "SIGNIERT $*"\n' > "$W/inner"; chmod +x "$W/inner"
sign() { echo msg | FREIGABE_INNER="$W/inner" FREIGABE_OFFLINE=0 FREIGABE_LISTE="$W/f.txt" FREIGABE_DIR="$W/rel" sh tools/release/freigabe-signer.sh sign update 2>/dev/null; }
bash tools/release/freigabe.sh zeichnen "$W/f.txt" "$W/anna" anna >/dev/null
r=0; sign >/dev/null || r=$?; refused "eine Freigabe reicht nicht" "$r"
cp "$W/f.txt.anna.sig" "$W/f.txt.anna2.sig"
r=0; sign >/dev/null || r=$?; refused "dieselbe Person unter zweitem Namen zählt nicht" "$r"
rm "$W/f.txt.anna2.sig"
ssh-keygen -q -Y sign -n ultar-freigabe -f "$W/fremd" "$W/f.txt" && mv "$W/f.txt.sig" "$W/f.txt.bert.sig"
r=0; sign >/dev/null || r=$?; refused "fremder Schlüssel unter dem Namen einer berechtigten Person" "$r"
bash tools/release/freigabe.sh zeichnen "$W/f.txt" "$W/bert" bert >/dev/null
out=$(sign) && r=0 || r=$?
check "zwei Personen: der Signierer signiert" "$r"
[ "$out" = "SIGNIERT sign update" ]; check "der echte Signierer bekommt den Aufruf unverändert" $?
echo verändert > "$W/rel/update/kernel.efi"
r=0; sign >/dev/null || r=$?; refused "geänderte Datei nach der Freigabe" "$r"
echo kern > "$W/rel/update/kernel.efi"; echo neu > "$W/rel/update/extra"
r=0; sign >/dev/null || r=$?; refused "zusätzliche Datei nach der Freigabe" "$r"
rm "$W/rel/update/extra"
r=0; sign >/dev/null || r=$?; check "wiederhergestellt: wieder signierbar" "$r"
r=0; echo msg | FREIGABE_INNER="$W/inner" FREIGABE_LISTE="$W/f.txt" FREIGABE_DIR="$W/rel" sh tools/release/freigabe-signer.sh sign update >/dev/null 2>&1 || r=$?
if ip -o link show up 2>/dev/null | grep -qv ': lo:'; then refused "mit Netz wird nicht signiert" "$r"; else echo "info  Netzprüfung: dieser Rechner hat kein Netz"; fi
[ "$fail" = 0 ] && echo "FREIGABE-TEST: ALLES OK" || { echo "FREIGABE-TEST: FEHLER"; exit 1; }
