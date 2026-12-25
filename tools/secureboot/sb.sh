#!/usr/bin/env bash
# Secure Boot with Ultar's own keys (OFFEN-PLAN P3.1, ROADMAP-SECURITY S8; docs/archiv/integration/secure-boot.md).
#
#   sb.sh keys <dir>        RELEASE keys: PK, KEK, db (RSA 2048, X.509, SB_DAYS days, default 3650) + an owner GUID,
#                           each private key ENCRYPTED (AES-256, PKCS#8) with a passphrase: SB_PASS_FILE, else asked
#                           twice on the terminal. Run on the OFFLINE machine (audit B-11: no key without passphrase).
#   sb.sh lab-keys <dir>    LABORATORY keys for tests (CI, secureboot.sh): unencrypted, CN "... (laboratory)", a file
#                           LABOR beside them; refused by the release server (tools/release/vps/authenticode.sh)
#   sb.sh sign <dir> <in.efi> <out.efi>
#                           Authenticode with the db key of <dir> (sbsign), checked with sbverify. The key: <dir>/db.key
#                           (encrypted: passphrase from SB_PASS_FILE or the terminal; unencrypted only with LABOR in
#                           <dir>) or, when <dir>/db.pkcs11 holds a PKCS#11 URI, the key on that smartcard / token
#                           (openssl engine pkcs11, libengine-pkcs11-openssl; SB_PKCS11_MODULE = the token's module,
#                           e.g. /usr/lib/x86_64-linux-gnu/opensc-pkcs11.so)
#   sb.sh vars <dir> <out-vars.fd> [<in-vars.fd>]
#                           an OVMF variable store with PK/KEK/db enrolled and Secure Boot on (no Microsoft keys;
#                           default input /usr/share/OVMF/OVMF_VARS_4M.fd)
#   sb.sh auth <dir> <out-dir>
#                           enrolment files for a device: PK/KEK/db as EFI signature lists (.esl) and as signed
#                           updates (.auth: db and KEK signed by KEK resp. PK, PK by itself) for the firmware setup,
#                           KeyTool or efi-updatevar (efitools); only certificates and signatures leave the machine
#   sb.sh enrol <dir> <out-dir> [<db.crt>]
#                           enrolment files for the RELEASE db of the GitHub delivery: PK and KEK of <dir> (made with
#                           `keys`; its own db key is not used), db = the certificate the delivery signs with
#                           (default tools/release/keys/sb-db.crt; a laboratory certificate is refused). Writes .cer
#                           (DER) and .esl for each with openssl and python3 only – enough for a firmware in setup mode
#                           (Beelink/AMI: "Append ... from file") – and the signed .auth only when efitools is there.
#                           Checks that the db certificate is the one in the repository (SHA-256 printed).
#
# Release keys: made and kept OFFLINE (ARCHITECTURE-DECISION-SECURITY: master key offline); PK and KEK never leave it.
# The db key signs the start images on the release server (tools/release/vps/authenticode.sh; secure-boot.md,
# "Release chain"): it goes there encrypted, or lives on a token there. Laboratory keys: per build tree under target/
# (never committed: target/ is ignored), e.g. bash tools/secureboot/sb.sh lab-keys target/secureboot-dev
# Order for a start image under Secure Boot: first `sign` (Authenticode for the firmware), then
# `uverity-mk kern-sign` (the 256-byte start-image trailer behind the signed PE image, for the loader).
# Needs: openssl, sbsigntool (sbsign, sbverify), python3-virt-firmware (virt-fw-vars), efitools (auth).
# Windows: `keys` and `enrol` also run in Git Bash (native openssl and python; tools/secureboot/sb-pc.sh).
set -euo pipefail
# Git Bash: keep "/CN=…" of `openssl -subj` as it is (MSYS would turn it into a Windows path); no effect elsewhere
export MSYS2_ARG_CONV_EXCL="${MSYS2_ARG_CONV_EXCL:-/CN=}"
die() { echo "SB: FEHLER ($*)" >&2; exit 1; }
need() { command -v "$1" >/dev/null || die "tool missing: $1"; }

# a private directory for decrypted keys and the passphrase, removed at the end
PRIV=
private() {
  if [ -z "$PRIV" ]; then
    local base=${TMPDIR:-/tmp}
    [ -d /dev/shm ] && [ -w /dev/shm ] && base=/dev/shm
    PRIV=$(mktemp -d "$base/ultar-sb.XXXXXX" 2>/dev/null || mktemp -d "${TMPDIR:-/tmp}/ultar-sb.XXXXXX")
    chmod 0700 "$PRIV"
    # Git Bash: a native openssl reads "file:C:/…", not the MSYS path "/tmp/…"
    if command -v cygpath >/dev/null; then PRIV=$(cygpath -m "$PRIV"); fi
    trap 'rm -rf "$PRIV"' EXIT
  fi
}

# passphrase <new|old>: the file holding the passphrase (SB_PASS_FILE or asked on the terminal)
passphrase() {
  if [ -n "${SB_PASS_FILE:-}" ]; then
    [ -r "$SB_PASS_FILE" ] || die "cannot read SB_PASS_FILE $SB_PASS_FILE"
    [ "$1" = old ] || [ "$(head -1 "$SB_PASS_FILE" | wc -c)" -gt 12 ] || die "passphrase shorter than 12 characters"
    PASS=$SB_PASS_FILE; return
  fi
  private
  PASS=$PRIV/pass
  [ -s "$PASS" ] && return
  local a b
  read -r -s -p "SB passphrase: " a </dev/tty; echo >&2
  if [ "$1" = new ]; then
    read -r -s -p "SB passphrase again: " b </dev/tty; echo >&2
    [ "$a" = "$b" ] || die "the passphrases differ"
    [ "${#a}" -ge 12 ] || die "passphrase shorter than 12 characters"
  fi
  (umask 077; printf '%s\n' "$a" >"$PASS")
}

make_keys() { # make_keys <dir> <lab 0|1>
  local d=$1 lab=$2 cn k
  need openssl
  [ -e "$d/db.key" ] && die "$d already holds keys; not overwritten"
  mkdir -p "$d"
  if [ "$lab" = 1 ]; then cn=${SB_CN:-laboratory}; else cn=${SB_CN:-release}; passphrase new; fi
  case "$cn" in *aborator*|*evelopment*) [ "$lab" = 1 ] || die "SB_CN=$cn: release keys are not named laboratory/development" ;; esac
  ( umask 077
    for k in PK KEK db; do
      if [ "$lab" = 1 ]; then
        openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days "${SB_DAYS:-3650}" -subj "/CN=Ultar OS $k ($cn)/" \
          -keyout "$d/$k.key" -out "$d/$k.crt" 2>/dev/null || die "openssl $k"
      else
        openssl req -new -x509 -newkey rsa:2048 -sha256 -days "${SB_DAYS:-3650}" -subj "/CN=Ultar OS $k ($cn)/" \
          -passout "file:$PASS" -keyout "$d/$k.key" -out "$d/$k.crt" 2>/dev/null || die "openssl $k"
        grep -q -- '-----BEGIN ENCRYPTED PRIVATE KEY-----' "$d/$k.key" || die "$k.key is not encrypted"
      fi
    done )
  chmod 0644 "$d"/*.crt
  python3 -c 'import uuid; print(uuid.uuid4())' | tr -d '\r' >"$d/owner.guid"
  if [ "$lab" = 1 ]; then
    echo "laboratory keys (unencrypted) - never for a release" >"$d/LABOR"
    echo "SB: laboratory keys PK, KEK, db in $d (unencrypted, owner $(cat "$d/owner.guid"))"
  else
    echo "SB: release keys PK, KEK, db in $d (encrypted with the passphrase, owner $(cat "$d/owner.guid"))"
  fi
}

# key <dir> <name>: sets KEY to a usable private key file (decrypted into the private directory) or a PKCS#11 URI
# (ENGINE=pkcs11) for <name> = PK, KEK or db
key() {
  local d=$1 n=$2
  ENGINE=
  if [ -s "$d/$n.pkcs11" ]; then
    KEY=$(head -1 "$d/$n.pkcs11"); ENGINE=pkcs11
    # sbsign only names the engine; uninitialised it crashes in RSA_sign (sbsigntool 0.9.4, libp11 0.4.12): an
    # openssl configuration that loads and initialises it with the token's module
    [ -n "${SB_PKCS11_MODULE:-}" ] && [ -r "$SB_PKCS11_MODULE" ] || die "PKCS#11: set SB_PKCS11_MODULE to the token's module"
    # OpenSSL 4 has no engines (and no `version -e`): say that instead of asking for the engine's package
    openssl version -e >/dev/null 2>&1 || die "PKCS#11: this $(openssl version 2>/dev/null | cut -d' ' -f1-2) has no engines; a token signs through the engine pkcs11 of OpenSSL 3"
    local edir; edir=$(openssl version -e | sed -n 's/^ENGINESDIR: "\(.*\)"$/\1/p')
    [ -r "$edir/pkcs11.so" ] || die "PKCS#11: engine missing (apt install libengine-pkcs11-openssl)"
    private
    printf '%s\n' 'openssl_conf = openssl_init' '[openssl_init]' 'engines = engine_section' '[engine_section]' \
      'pkcs11 = pkcs11_section' '[pkcs11_section]' 'engine_id = pkcs11' "dynamic_path = $edir/pkcs11.so" \
      "MODULE_PATH = $SB_PKCS11_MODULE" 'init = 1' >"$PRIV/openssl.cnf"
    export OPENSSL_CONF=$PRIV/openssl.cnf
    return
  fi
  [ -r "$d/$n.key" ] || die "no $n key in $d (neither $n.key nor $n.pkcs11)"
  if grep -q -e '-----BEGIN ENCRYPTED PRIVATE KEY-----' -e '^Proc-Type: 4,ENCRYPTED' "$d/$n.key"; then
    passphrase old; private
    KEY=$PRIV/$n.key
    (umask 077; openssl pkey -in "$d/$n.key" -passin "file:$PASS" -out "$KEY" 2>/dev/null) || die "cannot open $n.key (passphrase)"
  else
    [ -f "$d/LABOR" ] || die "$d/$n.key is unencrypted and $d holds no laboratory keys (B-11: release keys carry a passphrase)"
    KEY=$d/$n.key
  fi
}

sign() {
  local d=$1 in=$2 out=$3
  need sbsign; need sbverify
  key "$d" db
  sbsign ${ENGINE:+--engine "$ENGINE"} --key "$KEY" --cert "$d/db.crt" --output "$out" "$in" 2>/dev/null || die "sbsign $in"
  sbverify --cert "$d/db.crt" "$out" >/dev/null 2>&1 || die "sbverify $out"
  echo "SB: $out signed with db"
}

vars() {
  local d=$1 out=$2 in=${3:-/usr/share/OVMF/OVMF_VARS_4M.fd}
  need virt-fw-vars
  local g; g=$(cat "$d/owner.guid")
  virt-fw-vars -i "$in" -o "$out" --no-microsoft --set-pk "$g" "$d/PK.crt" --add-kek "$g" "$d/KEK.crt" \
    --add-db "$g" "$d/db.crt" --secure-boot >/dev/null 2>&1 || die "virt-fw-vars"
  echo "SB: $out with PK/KEK/db of $d, Secure Boot on"
}

auth() {
  local d=$1 o=$2 g n signer
  need cert-to-efi-sig-list; need sign-efi-sig-list
  g=$(tr -d '\r' <"$d/owner.guid"); mkdir -p "$o"
  for n in PK KEK db; do cert-to-efi-sig-list -g "$g" "$d/$n.crt" "$o/$n.esl" >/dev/null || die "esl $n"; done
  # db is signed by KEK, KEK by PK, PK by itself (the order of enrolment: db, KEK, PK last – PK ends setup mode)
  for n in db KEK PK; do
    case $n in db) signer=KEK ;; *) signer=PK ;; esac
    key "$d" "$signer"
    sign-efi-sig-list ${ENGINE:+-e "$ENGINE"} -g "$g" -c "$d/$signer.crt" -k "$KEY" "$n" "$o/$n.esl" "$o/$n.auth" \
      >/dev/null || die "auth $n"
  done
  cp "$d/PK.crt" "$d/KEK.crt" "$d/db.crt" "$o/"
  for n in PK KEK db; do openssl x509 -in "$d/$n.crt" -outform DER -out "$o/$n.cer"; done
  echo "SB: enrolment files in $o (db.auth, KEK.auth, PK.auth; .esl, .cer, .crt)"
}

# esl <guid> <cert.der> <out.esl>: one EFI_SIGNATURE_LIST with one X.509 certificate (UEFI 2.10, 32.4.1)
esl() {
  python3 -I - "$1" "$2" "$3" <<'PY' || die "esl $3"
import struct, sys, uuid
owner, cert, out = uuid.UUID(sys.argv[1]), open(sys.argv[2], 'rb').read(), sys.argv[3]
x509 = uuid.UUID('a5c059a1-94e4-4aa7-87b5-ab155c2bf072')  # EFI_CERT_X509_GUID
size = 16 + len(cert)
open(out, 'wb').write(x509.bytes_le + struct.pack('<III', 28 + size, 0, size) + owner.bytes_le + cert)
PY
}

enrol() {
  local d=$1 o=$2 dbc=${3:-$(cd "$(dirname "$0")/../.." && pwd)/tools/release/keys/sb-db.crt} g n
  need openssl; need python3
  for n in PK KEK; do [ -r "$d/$n.crt" ] || die "no $n.crt in $d (make PK and KEK with: sb.sh keys $d)"; done
  [ -f "$d/LABOR" ] && die "$d holds laboratory keys; a device gets release keys (sb.sh keys)"
  [ -r "$dbc" ] || die "no db certificate $dbc"
  openssl x509 -in "$dbc" -noout -subject 2>/dev/null | grep -qi aborator && die "$dbc is a laboratory certificate"
  g=$(tr -d '\r' <"$d/owner.guid"); mkdir -p "$o"
  cp "$d/PK.crt" "$d/KEK.crt" "$o/"; cp "$dbc" "$o/db.crt"
  for n in PK KEK db; do
    openssl x509 -in "$o/$n.crt" -outform DER -out "$o/$n.cer" || die "cer $n"
    esl "$g" "$o/$n.cer" "$o/$n.esl"
  done
  if command -v sign-efi-sig-list >/dev/null; then
    local signer
    for n in db KEK PK; do
      case $n in db) signer=KEK ;; *) signer=PK ;; esac
      key "$d" "$signer"
      sign-efi-sig-list ${ENGINE:+-e "$ENGINE"} -g "$g" -c "$d/$signer.crt" -k "$KEY" "$n" "$o/$n.esl" "$o/$n.auth" \
        >/dev/null || die "auth $n"
    done
  else
    echo "SB: efitools missing - no .auth (the firmware in setup mode takes .cer/.esl)"
  fi
  echo "SB: db = $(openssl x509 -in "$o/db.crt" -noout -subject | sed 's/^subject=//')," \
    "SHA-256 $(openssl x509 -in "$o/db.crt" -noout -fingerprint -sha256 | sed 's/^.*=//')"
  echo "SB: enrolment files in $o (PK, KEK, db as .cer and .esl); order: db, KEK, PK last"
}

case "${1:-}" in
  keys) [ $# = 2 ] || die "usage: sb.sh keys <dir>"; make_keys "$2" 0 ;;
  lab-keys) [ $# = 2 ] || die "usage: sb.sh lab-keys <dir>"; make_keys "$2" 1 ;;
  sign) [ $# = 4 ] || die "usage: sb.sh sign <dir> <in.efi> <out.efi>"; sign "$2" "$3" "$4" ;;
  vars) [ $# -ge 3 ] || die "usage: sb.sh vars <dir> <out-vars.fd> [<in-vars.fd>]"; vars "$2" "$3" "${4:-}" ;;
  auth) [ $# = 3 ] || die "usage: sb.sh auth <dir> <out-dir>"; auth "$2" "$3" ;;
  enrol) [ $# -ge 3 ] || die "usage: sb.sh enrol <dir> <out-dir> [<db.crt>]"; enrol "$2" "$3" "${4:-}" ;;
  *) sed -n '2,36p' "$0"; exit 2 ;;
esac
