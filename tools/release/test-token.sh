#!/usr/bin/env bash
# The Secure Boot db key on a PKCS#11 token (SoftHSM stands in for a smartcard): Authenticode through
# tools/release/vps/authenticode.sh with the key on the token, and refused without the token's module.
#   test-token.sh <uverity-mk> <image.efi> <db.key> <db.crt> <passphrase file>
# The token path signs through the engine pkcs11 of OpenSSL 3. Where that or SoftHSM is missing (OpenSSL 4 has no
# engines) it says "skip" and passes; PFLICHT=1 makes that a failure – the job "Signing chain" of the CI runs it so,
# on a computer that has them. That such an openssl is refused with its reason is checked in test-authenticode.sh.
# Verdict line: "TOKEN-TEST: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
MK=$(realpath "$1"); EFI=$(realpath "$2"); KEY=$(realpath "$3"); CRT=$(realpath "$4"); PASS=$(realpath "$5")
LIB=$PWD/tools/release/vps/authenticode.sh
SOFTHSM=${SOFTHSM:-/usr/lib/softhsm/libsofthsm2.so}
without() {
  if [ "${PFLICHT:-0}" = 1 ]; then echo "FAIL  PKCS#11 token ($1)"; exit 1; fi
  echo "skip  PKCS#11 token ($1)"; exit 0
}
openssl version -e >/dev/null 2>&1 || without "this openssl has no engines: the token path needs OpenSSL 3"
command -v softhsm2-util >/dev/null && command -v pkcs11-tool >/dev/null && [ -r "$SOFTHSM" ] || without "softhsm2, opensc missing"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
umask 077
mkdir -p "$T/hsm"; printf 'directories.tokendir = %s\nobjectstore.backend = file\n' "$T/hsm" >"$T/softhsm.conf"
export SOFTHSM2_CONF=$T/softhsm.conf SB_DB_CERT=$CRT
unset SB_PASS_FILE
softhsm2-util --init-token --free --label ultar-sb --pin 246810 --so-pin 13579135 >/dev/null
openssl pkey -in "$KEY" -passin "file:$PASS" -outform DER -out "$T/db.der"
pkcs11-tool --module "$SOFTHSM" --login --pin 246810 --token-label ultar-sb --write-object "$T/db.der" --type privkey \
  --id 01 --label db >/dev/null 2>&1; rm -f "$T/db.der"
printf '246810' >"$T/pin"; cp "$EFI" "$T/tok.efi"
if SB_PKCS11_MODULE="$SOFTHSM" SB_DB_KEY="pkcs11:token=ultar-sb;object=db;type=private?pin-source=file:$T/pin" \
  bash -c ". '$LIB'; sb_open; sb_file '$MK' '$T/tok.efi'; sb_check '$MK' '$T/tok.efi'; sb_close" >"$T/out" 2>&1
then echo "ok    PKCS#11 token: Authenticode with the db key on the token"
else echo "FAIL  PKCS#11 token: Authenticode with the db key on the token"; tail -8 "$T/out"; exit 1; fi
if SB_DB_KEY="pkcs11:token=ultar-sb;object=db" bash -c ". '$LIB'; sb_open" >"$T/out" 2>&1
then echo "FAIL  PKCS#11 token: without SB_PKCS11_MODULE it must be refused"; exit 1
else echo "ok    PKCS#11 token: without SB_PKCS11_MODULE refused"; fi
echo "TOKEN-TEST: ALLES OK"
