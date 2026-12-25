#!/usr/bin/env bash
# Host test of the release chain's Authenticode step (tools/release/vps/authenticode.sh, sign-verity.sh;
# PRE-PRODUCTION-REMEDIATION-PLAN 2.1/2.5, audit B-07/B-11; docs/archiv/integration/secure-boot.md, "Release chain"):
#   an installation medium laid out as tools/vm/make-vmware.sh INSTALLER_IMG=1 lays it out gets Authenticode on its
#   four start images, then the start-image trailers (development key here; the release server uses its subkey), and
#   both signatures hold afterwards (kern-check --lab, sbverify of the PE image without the trailer) · the other order
#   is refused, and done by hand it breaks the trailer · signing twice is refused · the db key must be encrypted
#   (B-11), match its certificate, not be a laboratory key, and open with the passphrase · sign-verity.sh kernel
#   refuses without db key and leaves the file alone; with one it signs Authenticode before the trailer · a key on a
#   PKCS#11 token (SoftHSM, when installed) signs as well · sb.sh keys makes encrypted keys, sb.sh sign refuses an
#   unencrypted key that is not marked laboratory.
#   test-authenticode.sh <uverity-mk> <kernel.efi> <release loader.efi> <out dir>
# <out dir> receives medium-signed.img (signed as above), medium-signed-ext.img (the same with the db key in a key
# service: ultar-sb-sign + the stand-in signer), medium-unsigned.img (as built), keys/ (the test's release-type db with
# passphrase file keys/pass, for sb.sh vars) – secureboot.py starts them under Secure Boot.
# Verdict line: "AUTHENTICODE-TEST: ALLES OK (<n> checks)". Needs sbsigntool, openssl, mtools, dosfstools, python3.
set -euo pipefail
cd "$(dirname "$0")/../.."
MK=$(realpath "$1"); KERN=$(realpath "$2"); LOADER=$(realpath "$3"); O=$(realpath -m "$4")
mkdir -p "$O"; rm -rf "$O"/*
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
LIB=$PWD/tools/release/vps/authenticode.sh
SB=tools/secureboot/sb.sh
DEV=$PWD/system/core/ultar-secure/keys/verity-dev.secret
N=0; FAILS=0
ok() { N=$((N + 1)); echo "ok    $*"; }
bad() { N=$((N + 1)); FAILS=$((FAILS + 1)); echo "FAIL  $*"; }
# expect <0|1> <what> <command…>: the command must end with the given status; its output in $T/out
expect() {
  local want=$1 what=$2; shift 2
  if "$@" >"$T/out" 2>&1; then got=0; else got=1; fi
  if [ "$got" = "$want" ]; then ok "$what"; else bad "$what (status $got, wanted $want)"; sed 's/^/      /' "$T/out" | tail -8; fi
}
has() { grep -q -- "$1" "$T/out"; }

# keys: release type (encrypted, test passphrase), laboratory, a second release db (foreign)
printf 'ultar test passphrase\n' >"$T/pass"; printf 'not the passphrase\n' >"$T/wrong"
SB_PASS_FILE=$T/pass SB_CN=release-test bash "$SB" keys "$O/keys" >/dev/null
cp "$T/pass" "$O/keys/pass"
bash "$SB" lab-keys "$T/lab" >/dev/null
SB_PASS_FILE=$T/pass SB_CN=foreign-test bash "$SB" keys "$T/foreign" >/dev/null
expect 0 "sb.sh keys: PK, KEK, db encrypted with the passphrase (B-11)" \
  bash -c "for k in PK KEK db; do grep -q -- '-----BEGIN ENCRYPTED PRIVATE KEY-----' '$O/keys/'\$k.key || exit 1; done; ! openssl pkey -in '$O/keys/db.key' -passin pass: -noout 2>/dev/null"
cp -r "$T/lab" "$T/nolabor"; rm "$T/nolabor/LABOR"
expect 1 "sb.sh sign: an unencrypted key not marked laboratory is refused" bash "$SB" sign "$T/nolabor" "$KERN" "$T/x.efi"
has "release keys carry a passphrase" || bad "... with its reason"

# the medium (tools/vm/make-vmware.sh, INSTALLER_IMG=1): ULTAR-INSTALL with the kernel as BOOTX64.EFI, ULTAR-EFI with
# the release loader and RESCUE.EFI (+ 256 zero bytes), ultar-kernel (kernel + 256 zero bytes + room)
truncate -s 16M "$T/install.fat"; mkfs.vfat -n ULTAR-INST "$T/install.fat" >/dev/null
mmd -i "$T/install.fat" ::/EFI ::/EFI/BOOT; mcopy -i "$T/install.fat" "$KERN" ::/EFI/BOOT/BOOTX64.EFI
printf 'Ultar OS installation medium\nsession=init\n' >"$T/marker"; mcopy -i "$T/install.fat" "$T/marker" ::/ultar-installer
cp "$KERN" "$T/rescue.efi"; head -c 256 /dev/zero >>"$T/rescue.efi"
cp "$KERN" "$T/kernel-slot.efi"; head -c $((256 + 65536)) /dev/zero >>"$T/kernel-slot.efi"
truncate -s 64M "$T/esp.fat"; mkfs.vfat -F 32 -n ULTAR-EFI "$T/esp.fat" >/dev/null
mmd -i "$T/esp.fat" ::/EFI ::/EFI/BOOT ::/EFI/ULTAR; mcopy -i "$T/esp.fat" "$LOADER" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$T/esp.fat" "$T/rescue.efi" ::/EFI/ULTAR/RESCUE.EFI
python3 tools/kern-test/gptimg.py "$O/medium-unsigned.img" "ULTAR-INSTALL:esp:$T/install.fat" "ULTAR-EFI:linux:$T/esp.fat" \
  "ultar-kernel:raw:$T/kernel-slot.efi" >/dev/null
python3 tools/release/esp-park.py "$O/medium-unsigned.img" hide >/dev/null
M=$O/medium-signed.img; cp "$O/medium-unsigned.img" "$M"
export SB_DB_KEY=$O/keys/db.key SB_DB_CERT=$O/keys/db.crt SB_PASS_FILE=$T/pass

# 1) the release order on the medium: Authenticode, trailers (as sign-verity.sh sign_medium_start), checks
release_medium() (
  . "$LIB"; trap sb_close EXIT
  sb_open
  sb_medium "$MK" "$1"
  "$MK" kern-sign --image "$1" --part ultar-kernel --role kernel --version 7 --key "$DEV"
  off=$("$MK" part --image "$1" --part ULTAR-EFI | cut -d' ' -f1)
  park=$(sb_esp_open "$1" "$off")
  mcopy -n -i "$1@@$off" ::/EFI/ULTAR/RESCUE.EFI "$T/r.efi"
  "$MK" kern-sign --image "$T/r.efi" --role rescue --version 7 --key "$DEV"
  mcopy -o -i "$1@@$off" "$T/r.efi" ::/EFI/ULTAR/RESCUE.EFI
  sb_esp_close "$1" "$off" "$park"
  "$MK" kern-check --image "$1" --part ultar-kernel --role kernel --lab
  "$MK" kern-check --image "$T/r.efi" --role rescue --lab
  sb_medium_check "$MK" "$1"
)
expect 0 "medium: Authenticode on 4 start images, then the trailers; both signatures hold" release_medium "$M"
[ "$(grep -c '^AUTHENTICODE: OK' "$T/out")" = 4 ] && [ "$(grep -c '^AUTHENTICODE-CHECK: OK' "$T/out")" = 4 ] \
  && [ "$(grep -c ' ok: image' "$T/out")" = 2 ] && ok "... 4 signed, 4 checked after the trailers, 2 trailers valid" \
  || { bad "... counts"; cat "$T/out"; }
grep -q 'ultar-kernel: image [0-9]* bytes, after=data' "$T/out" && ok "... ultar-kernel: Authenticode image, trailer behind it" \
  || bad "... ultar-kernel state"
python3 tools/release/esp-park.py "$M" state | grep -q parked && ok "... ULTAR-EFI stays parked after signing (one boot entry)" \
  || bad "... ULTAR-EFI not parked after signing"
expect 0 "release loader on the medium: Authenticode of the test db" bash -c ". '$LIB'; sb_open; sb_fat_check '$MK' '$M' ULTAR-EFI /EFI/BOOT/BOOTX64.EFI; sb_close"
expect 1 "... and not of a foreign db" env SB_DB_CERT="$T/foreign/db.crt" SB_DB_KEY="$T/foreign/db.key" \
  bash -c ". '$LIB'; sb_open; sb_fat_check '$MK' '$M' ULTAR-EFI /EFI/BOOT/BOOTX64.EFI"
has "does not verify" || bad "... with its reason"

# 2) signing twice / the other order is refused; done by hand, the other order breaks the trailer
cp "$M" "$T/again.img"
expect 1 "a signed medium is not signed again (Authenticode or trailer present)" bash -c ". '$LIB'; sb_open; sb_medium '$MK' '$T/again.img'"
has "carries Authenticode already" || bad "... with its reason"
cp "$KERN" "$T/order.efi"; "$MK" kern-sign --image "$T/order.efi" --role kernel --version 7 --key "$DEV" >/dev/null
expect 1 "trailer first, Authenticode after: refused (data behind the image)" bash -c ". '$LIB'; sb_open; sb_file '$MK' '$T/order.efi'"
has "Authenticode comes before it" || bad "... with its reason"
expect 0 "Gegenprobe: the trailer before sbsign is valid (kern-check)" "$MK" kern-check --image "$T/order.efi" --role kernel --lab
SB_PASS_FILE=$T/pass bash "$SB" sign "$O/keys" "$T/order.efi" "$T/order-sb.efi" >/dev/null 2>&1
expect 1 "Gegenprobe: sbsign after the trailer breaks the start-image signature (kern-check: truncated)" \
  "$MK" kern-check --image "$T/order-sb.efi" --role kernel --lab
has "truncated" || bad "... with its reason"

# 3) the db key: encrypted, its certificate's, no laboratory key, the right passphrase, present
expect 1 "db key without passphrase refused (B-11)" env SB_DB_KEY="$T/lab/db.key" SB_DB_CERT="$O/keys/db.crt" bash -c ". '$LIB'; sb_open"
has "not encrypted with a passphrase" || bad "... with its reason"
expect 1 "laboratory db certificate refused" env SB_DB_KEY="$T/lab/db.key" SB_DB_CERT="$T/lab/db.crt" bash -c ". '$LIB'; sb_open"
has "laboratory key" || bad "... with its reason"
expect 1 "wrong passphrase refused" env SB_PASS_FILE="$T/wrong" bash -c ". '$LIB'; sb_open"
expect 1 "db key of another certificate refused" env SB_DB_CERT="$T/foreign/db.crt" bash -c ". '$LIB'; sb_open"
has "does not belong to" || bad "... with its reason"
expect 1 "no db key: refused" env SB_DB_KEY="$T/none.key" bash -c ". '$LIB'; sb_open"
expect 0 "the decrypted key is gone after sb_close" bash -c ". '$LIB'; sb_open; d=\$SB_DIR; [ -f \"\$d/db.key\" ]; sb_close; [ ! -e \"\$d\" ]"

# 4) sign-verity.sh kernel (publish-update.sh): fail-closed without db key; with one Authenticode, then the trailer
printf '%s\n' "$(head -1 "$DEV")" >"$T/update.secret"
cp "$KERN" "$T/upd.efi"; before=$(sha256sum <"$T/upd.efi")
expect 1 "sign-verity.sh kernel without db key: refused" env SB_DB_KEY="$T/none.key" VERITY_SECRET="$T/update.secret" \
  BOOT_KEY="$DEV" sh tools/release/vps/sign-verity.sh kernel "$MK" "$T/upd.efi" kernel 7
[ "$(sha256sum <"$T/upd.efi")" = "$before" ] && ok "... and the kernel file is unchanged" || bad "... kernel file changed"
# with the test db key it signs both and stops only at the release roots' check (the development key is no release root)
expect 1 "sign-verity.sh kernel with db key: signs, then only the release roots' check refuses the development key" \
  env VERITY_SECRET="$T/update.secret" BOOT_KEY="$DEV" sh tools/release/vps/sign-verity.sh kernel "$MK" "$T/upd.efi" kernel 7
has "AUTHENTICODE: OK" && has "does not pass the release loader's check" || bad "... where it stopped"
expect 0 "... the result: Authenticode image + valid trailer behind it" bash -c "'$MK' kern-check --image '$T/upd.efi' --role kernel --lab \
  && . '$LIB' && sb_open && sb_check '$MK' '$T/upd.efi' && sb_close"
has "after=data" || bad "... trailer behind the image"

# 5) the db key on a PKCS#11 token (SoftHSM stands in for a smartcard)
SOFTHSM=/usr/lib/softhsm/libsofthsm2.so
# an openssl without engines (OpenSSL 4, Ubuntu 26.10; device check HW-5f70e717 C1) cannot use the token: the
# script says so and refuses. Checked on every computer with an openssl in front that answers as that one does.
mkdir -p "$T/ohne-engine"
printf '%s\n' '#!/bin/sh' 'if [ "$1 $2" = "version -e" ]; then echo "version: Unknown option: -e" >&2; exit 1; fi' \
  "exec $(command -v openssl) \"\$@\"" >"$T/ohne-engine/openssl"
chmod 0755 "$T/ohne-engine/openssl"
expect 1 "PKCS#11 token: refused with its reason where openssl has no engines" env -u SB_PASS_FILE PATH="$T/ohne-engine:$PATH" \
  SB_PKCS11_MODULE="$SOFTHSM" SB_DB_KEY="pkcs11:token=ultar-sb;object=db" bash -c ". '$LIB'; sb_open"
has "has no engines" || bad "... the reason is named"
if ! openssl version -e >/dev/null 2>&1; then
  echo "skip  PKCS#11 token (this openssl has no engines: the token path needs OpenSSL 3)"
elif command -v softhsm2-util >/dev/null && command -v pkcs11-tool >/dev/null && [ -r "$SOFTHSM" ]; then
  mkdir -p "$T/hsm"; printf 'directories.tokendir = %s\nobjectstore.backend = file\n' "$T/hsm" >"$T/softhsm.conf"
  export SOFTHSM2_CONF=$T/softhsm.conf
  softhsm2-util --init-token --free --label ultar-sb --pin 246810 --so-pin 13579135 >/dev/null
  openssl pkey -in "$O/keys/db.key" -passin "file:$T/pass" -outform DER -out "$T/db.der"
  pkcs11-tool --module "$SOFTHSM" --login --pin 246810 --token-label ultar-sb --write-object "$T/db.der" --type privkey \
    --id 01 --label db >/dev/null 2>&1; rm -f "$T/db.der"
  printf '246810' >"$T/pin"
  cp "$KERN" "$T/tok.efi"
  expect 0 "PKCS#11 token: Authenticode with the db key on the token" env -u SB_PASS_FILE SB_PKCS11_MODULE="$SOFTHSM" \
    SB_DB_KEY="pkcs11:token=ultar-sb;object=db;type=private?pin-source=file:$T/pin" \
    bash -c ". '$LIB'; sb_open; sb_file '$MK' '$T/tok.efi'; sb_check '$MK' '$T/tok.efi'; sb_close"
  expect 1 "PKCS#11 token: without SB_PKCS11_MODULE refused" env -u SB_PASS_FILE SB_DB_KEY="pkcs11:token=ultar-sb;object=db" \
    bash -c ". '$LIB'; sb_open"
else
  echo "skip  PKCS#11 token (softhsm2, opensc missing)"
fi

# 6) the db key in a key service (ext:<name>; AWS KMS in the GitHub delivery, docs/archiv/integration/delivery.md): ultar-sb-sign
#    builds Authenticode itself and lets the signer program (here the stand-in test-signer.sh, holding the SAME test db
#    key) sign only the digest. medium-signed-ext.img: the medium signed that way – secureboot.py starts it under Secure
#    Boot with the test db enrolled (the firmware's own check of this code path).
SBT=${ULTAR_SB_SIGN:-}
if [ -z "$SBT" ]; then
  cargo build -q --locked -p ultar-sb-sign
  SBT=$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')/debug/ultar-sb-sign
fi
mkdir -p "$T/kms"; (umask 077; openssl pkey -in "$O/keys/db.key" -passin "file:$T/pass" -out "$T/kms/sb-db.pem")
(umask 077; openssl pkey -in "$T/foreign/db.key" -passin "file:$T/pass" -out "$T/kms/sb-other.pem")
export ULTAR_TEST_SIGNER_DIR=$T/kms ULTAR_SIGNER=$PWD/tools/release/test-signer.sh ULTAR_SB_SIGN=$SBT ULTAR_TEST_SIGNER_LOG=$T/kms.log
ME=$O/medium-signed-ext.img; cp "$O/medium-unsigned.img" "$ME"
expect 0 "key service (ext:sb-db): Authenticode on the medium's 4 start images, sbverify with the db certificate" \
  env -u SB_PASS_FILE SB_DB_KEY=ext:sb-db bash -c ". '$LIB'; sb_open; sb_medium '$MK' '$ME'; sb_medium_check '$MK' '$ME'; sb_close"
[ "$(grep -c '^AUTHENTICODE-CHECK: OK' "$T/out")" = 4 ] && [ "$(grep -c '^sign-digest sb-db 32$' "$T/kms.log")" = 4 ] \
  && ok "... 4 images, 4 digests signed by the key service, no key file opened" || bad "... counts ($(wc -l <"$T/kms.log") signatures)"
cp "$KERN" "$T/ext.efi"
expect 1 "key service: a key that is not the certificate's is refused before anything is written" \
  env -u SB_PASS_FILE SB_DB_KEY=ext:sb-other bash -c ". '$LIB'; sb_open; sb_file '$MK' '$T/ext.efi'"
has "does not belong to the db certificate" || bad "... with its reason"
cmp -s "$KERN" "$T/ext.efi" && ok "... the image is unchanged" || bad "... image changed"
expect 1 "key service: without ULTAR_SIGNER refused" env -u SB_PASS_FILE -u ULTAR_SIGNER SB_DB_KEY=ext:sb-db bash -c ". '$LIB'; sb_open"
expect 1 "key service: laboratory certificate refused as with a key file" \
  env -u SB_PASS_FILE SB_DB_KEY=ext:sb-db SB_DB_CERT="$T/lab/db.crt" bash -c ". '$LIB'; sb_open"
has "laboratory key" || bad "... with its reason"
# the same digest as sbsign (the code paths differ, the image digest must not)
cp "$KERN" "$T/k-sbsign.efi"; cp "$KERN" "$T/k-ext.efi"
bash -c ". '$LIB'; sb_open; sb_file '$MK' '$T/k-sbsign.efi'; sb_close" >"$T/k.log" 2>&1 || { cat "$T/k.log"; bad "sbsign of the comparison image"; }
env -u SB_PASS_FILE SB_DB_KEY=ext:sb-db bash -c ". '$LIB'; sb_open; sb_file '$MK' '$T/k-ext.efi'; sb_close" >"$T/k.log" 2>&1 || { cat "$T/k.log"; bad "ultar-sb-sign of the comparison image"; }
if command -v osslsigncode >/dev/null; then
  # (verify itself fails here: the test certificates have no chain osslsigncode trusts; only the digests are read)
  d1=$( (osslsigncode verify -in "$T/k-sbsign.efi" 2>&1 || true) | sed -n 's/^Current message digest *: *\([0-9A-F]*\).*/\1/p')
  d2=$( (osslsigncode verify -in "$T/k-ext.efi" 2>&1 || true) | sed -n 's/^Calculated message digest *: *\([0-9A-F]*\).*/\1/p')
  [ -n "$d1" ] && [ "$d1" = "$d2" ] && ok "osslsigncode: image digest of ultar-sb-sign = that of sbsign ($d1)" || bad "digest sbsign '$d1' vs ultar-sb-sign '$d2'"
else
  echo "skip  osslsigncode (comparison of the digests)"
fi
unset ULTAR_TEST_SIGNER_DIR ULTAR_SIGNER ULTAR_TEST_SIGNER_LOG

echo "AUTHENTICODE-TEST: $([ "$FAILS" = 0 ] && echo "ALLES OK ($N checks)" || echo "FEHLER ($FAILS of $N checks)")"
[ "$FAILS" = 0 ]
