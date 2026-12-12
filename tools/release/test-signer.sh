#!/bin/sh
# Stand-in for the key service in tests: the signer program of system/core/ultar-signer (protocol in its src/lib.rs) with
# THROW-AWAY keys made by openssl. Never for a release: gh-deliver.py publishes to GitHub only what
# tools/release/kms-signer.sh signed, and every result must pass the devices' anchors (deliver.sh, ULTAR_TRUST).
#
#   ULTAR_TEST_SIGNER_DIR=<dir> test-signer.sh keygen <name> ed25519|rsa     make a key (refuses to overwrite)
#   test-signer.sh public <name>        hex of the DER SubjectPublicKeyInfo
#   test-signer.sh sign <name>          message on stdin → raw Ed25519 signature (64 bytes)
#   test-signer.sh sign-digest <name>   SHA-256 digest on stdin → raw RSA PKCS#1 v1.5 signature
#   test-signer.sh seed <name>          hex seed of an Ed25519 key (for the old key-file tools in parity tests)
# ULTAR_TEST_SIGNER_LOG=<file> gets one line per signature ("sign <name> <bytes>"), so a test can see which keys
# were used (the delivery must never use a root key).
set -eu
DIR=${ULTAR_TEST_SIGNER_DIR:?ULTAR_TEST_SIGNER_DIR not set}
cmd=${1:-}; name=${2:-}
case "$name" in ''|-*|*[!a-z0-9-]*) echo "test-signer: bad key name '$name'" >&2; exit 2 ;; esac
key=$DIR/$name.pem
log() { [ -z "${ULTAR_TEST_SIGNER_LOG:-}" ] || echo "$1 $name $2" >>"$ULTAR_TEST_SIGNER_LOG"; }
kind() { if openssl pkey -in "$key" -noout -text 2>/dev/null | head -1 | grep -qi ed25519; then echo ed25519; else echo rsa; fi; }
case "$cmd" in
keygen)
  [ -e "$key" ] && { echo "test-signer: $key exists" >&2; exit 1; }
  mkdir -p "$DIR"; [ -e "$DIR/TEST-KEYS-ONLY" ] || echo "throw-away keys of tools/release/test-signer.sh" >"$DIR/TEST-KEYS-ONLY"
  umask 077
  case "${3:-}" in
  ed25519) openssl genpkey -algorithm ed25519 -out "$key" ;;
  rsa) openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$key" 2>/dev/null ;;
  *) echo "test-signer: keygen <name> ed25519|rsa" >&2; exit 2 ;;
  esac ;;
public)
  [ -r "$key" ] || { echo "test-signer: no key $name" >&2; exit 1; }
  openssl pkey -in "$key" -pubout -outform DER | od -An -v -tx1 | tr -d ' \n'; echo ;;
sign|sign-digest)
  [ -r "$key" ] || { echo "test-signer: no key $name" >&2; exit 1; }
  tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
  cat >"$tmp"; size=$(wc -c <"$tmp")
  if [ "$cmd" = sign ]; then
    [ "$(kind)" = ed25519 ] || { echo "test-signer: $name is no Ed25519 key" >&2; exit 1; }
    [ "$size" -ge 1 ] && [ "$size" -le 4096 ] || { echo "test-signer: message of $size bytes" >&2; exit 1; }
    openssl pkeyutl -sign -inkey "$key" -rawin -in "$tmp"
  else
    [ "$(kind)" = rsa ] || { echo "test-signer: $name is no RSA key" >&2; exit 1; }
    [ "$size" -eq 32 ] || { echo "test-signer: digest of $size bytes" >&2; exit 1; }
    openssl pkeyutl -sign -inkey "$key" -in "$tmp" -pkeyopt digest:sha256
  fi
  log "$cmd" "$size" ;;
seed)
  [ "$(kind)" = ed25519 ] || { echo "test-signer: $name is no Ed25519 key" >&2; exit 1; }
  openssl pkey -in "$key" -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'; echo ;;
*) sed -n '6,10p' "$0" >&2; exit 2 ;;
esac
