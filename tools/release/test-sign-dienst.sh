#!/usr/bin/env bash
# Staging test of the signing service of the GitHub delivery (tools/release/sign-dienst.py, dienst-signer.sh) with
# throw-away keys: the owner's approval signs, the signature is the key's; without an approval, with a foreign key,
# after a changed or an added file, after the approval's window, with too few people and for a key outside the seven
# the service refuses. Verdict line: "SIGN-DIENST-TEST: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d); PIDS=()
trap 'for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null || true; done; rm -rf "$W"' EXIT
fail=0
check() { if [ "$2" = 0 ]; then echo "ok    $1"; else echo "FAIL  $1"; fail=1; fi; }
refused() { if [ "$2" != 0 ]; then echo "ok    $1 (abgelehnt)"; else echo "FAIL  $1 (angenommen)"; fail=1; fi; }

# the seven online keys (throw-away) and the owner's and a stranger's SSH keys
mkdir -m 700 "$W/keys"
for n in store system os update boot-kernel boot-rescue; do openssl genpkey -algorithm ed25519 -out "$W/keys/$n.pem" 2>/dev/null; done
openssl genpkey -algorithm rsa -pkeyopt rsa_keygen_bits:2048 -out "$W/keys/sb-db.pem" 2>/dev/null
for p in anas fremd; do ssh-keygen -q -t ed25519 -N "" -C "$p" -f "$W/$p"; done
echo "anas namespaces=\"ultar-freigabe\" $(cut -d' ' -f1,2 "$W/anas.pub")" > "$W/signers"

# a release and its approval
mkdir -p "$W/rel"; echo kern > "$W/rel/kernel.efi"; echo system > "$W/rel/system.ext4"
FREIGABE_COMMIT=0000000000000000000000000000000000000000 bash tools/release/freigabe.sh liste "$W/rel" "$W/f.txt" >/dev/null

# the service as systemd starts it (here with --listen), its own copies of freigabe.sh and secret-signer.sh
mkdir -p "$W/lib"; cp tools/release/sign-dienst.py tools/release/freigabe.sh tools/release/secret-signer.sh "$W/lib/"
start() {  # <name> <min> <window>
  SIGN_LIB="$W/lib" SIGN_KEY_DIR="$W/keys" SIGN_SIGNERS="$W/signers" SIGN_MIN=$2 SIGN_WINDOW=$3 \
    SIGN_STATE="$W/state-$1" SIGN_LOG="$W/audit-$1.log" python3 -I "$W/lib/sign-dienst.py" --listen "$W/$1.sock" &
  PIDS+=($!)
  for _ in $(seq 50); do [ -S "$W/$1.sock" ] && return; sleep 0.1; done
  echo "FAIL  Dienst $1 startet nicht"; exit 1
}
start a 1 600
start b 1 1
start c 2 600
start d 0 600
sign() {  # <socket> <key> [message file]; CMD=sign-digest for the RSA key
  ULTAR_SIGN_SOCKET="$W/$1.sock" FREIGABE_LISTE="$W/f.txt" FREIGABE_DIR="$W/rel" \
    sh tools/release/dienst-signer.sh "${CMD:-sign}" "$2" < "${3:-$W/msg}" 2>"$W/err"
}
printf 'update manifest 0.9.5' > "$W/msg"

r=0; sign a update > /dev/null || r=$?; refused "ohne Freigabe-Unterschrift" "$r"
ssh-keygen -q -Y sign -n ultar-freigabe -f "$W/fremd" "$W/f.txt" && mv "$W/f.txt.sig" "$W/f.txt.anas.sig"
r=0; sign a update > /dev/null || r=$?; refused "fremder Schlüssel unter dem Namen des Inhabers" "$r"
rm "$W/f.txt.anas.sig"; bash tools/release/freigabe.sh zeichnen "$W/f.txt" "$W/anas" anas >/dev/null

pub=$(ULTAR_SIGN_SOCKET="$W/a.sock" sh tools/release/dienst-signer.sh public update) && r=0 || r=$?
[ "$pub" = "$(openssl pkey -in "$W/keys/update.pem" -pubout -outform DER | od -An -v -tx1 | tr -d ' \n')" ]
check "public: der öffentliche Schlüssel des Dienstes" $?
r=0; sign a update > "$W/sig" || r=$?; check "Freigabe des Inhabers: der Dienst signiert" "$r"
openssl pkey -in "$W/keys/update.pem" -pubout -out "$W/update.pub" 2>/dev/null
openssl pkeyutl -verify -pubin -inkey "$W/update.pub" -rawin -in "$W/msg" -sigfile "$W/sig" >/dev/null 2>&1
check "die Unterschrift gehört zum Schlüssel update" $?
openssl dgst -sha256 -binary "$W/msg" > "$W/digest"
r=0; CMD=sign-digest sign a sb-db "$W/digest" > "$W/sig-rsa" || r=$?; check "sign-digest mit sb-db (RSA)" "$r"
openssl pkey -in "$W/keys/sb-db.pem" -pubout -out "$W/sb.pub" 2>/dev/null
openssl pkeyutl -verify -pubin -inkey "$W/sb.pub" -in "$W/digest" -sigfile "$W/sig-rsa" -pkeyopt digest:sha256 >/dev/null 2>&1
check "die RSA-Unterschrift gehört zum Schlüssel sb-db" $?
grep -q "SIGNIERT sign update" "$W/audit-a.log"; check "Prüfprotokoll nennt die Signatur" $?

r=0; ULTAR_SIGN_SOCKET="$W/a.sock" FREIGABE_LISTE="$W/f.txt" FREIGABE_DIR="$W/rel" \
  sh tools/release/dienst-signer.sh sign boot-root < "$W/msg" > /dev/null 2>&1 || r=$?
refused "Schlüssel außerhalb der sieben (Wurzel)" "$r"
head -c 5000 /dev/zero > "$W/big"
r=0; sign a update "$W/big" > /dev/null || r=$?; refused "Nachricht über 4096 Bytes" "$r"
echo verändert > "$W/rel/kernel.efi"
r=0; sign a update > /dev/null || r=$?; refused "geänderte Datei nach der Freigabe" "$r"
echo kern > "$W/rel/kernel.efi"; echo neu > "$W/rel/extra"
r=0; sign a update > /dev/null || r=$?; refused "zusätzliche Datei nach der Freigabe" "$r"
rm "$W/rel/extra"
r=0; sign c update > /dev/null || r=$?; refused "verlangt zwei Personen, eine hat freigegeben" "$r"

r=0; ULTAR_SIGN_SOCKET="$W/d.sock" sh tools/release/dienst-signer.sh sign update < "$W/msg" > "$W/sig-d" || r=$?
check "Testphase (SIGN_MIN=0): signiert ohne Freigabe" "$r"
r=0; ULTAR_SIGN_SOCKET="$W/a.sock" sh tools/release/dienst-signer.sh sign update < "$W/msg" > /dev/null 2>&1 || r=$?
refused "mit Freigabepflicht: ohne Liste" "$r"
r=0; sign b update > /dev/null || r=$?; check "Fenster: erste Nutzung signiert" "$r"
sleep 2
r=0; sign b update > /dev/null || r=$?; refused "Fenster abgelaufen: dieselbe Freigabe noch einmal" "$r"
grep -q "verbraucht" "$W/err"; check "die Ablehnung nennt die verbrauchte Freigabe" $?

[ "$fail" = 0 ] && echo "SIGN-DIENST-TEST: ALLES OK" || { echo "SIGN-DIENST-TEST: FEHLER"; exit 1; }
