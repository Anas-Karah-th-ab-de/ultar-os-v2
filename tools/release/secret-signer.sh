#!/bin/sh
# The signer program of the GitHub delivery with the keys as GitHub secrets (protocol: system/core/ultar-signer/src/lib.rs;
# docs/archiv/integration/delivery.md, "Keys"). The job `sign` of .github/workflows/deliver.yml writes the secrets of the
# protected environment ultar-release – only on main, only after the owner's approval – into a directory of its own
# (ULTAR_KEY_DIR, 0700, removed at the end of the step); this program signs with them. The owner makes the keys on
# his own computer (tools/release/key-ceremony.sh) and keeps the only other copy offline.
#
#   secret-signer.sh public <name>        hex of the DER SubjectPublicKeyInfo
#   secret-signer.sh sign <name>          message (1..4096 bytes) on stdin → raw Ed25519 signature
#   secret-signer.sh sign-digest <name>   SHA-256 digest on stdin → raw RSA PKCS#1 v1.5 signature
#
# Key of <name>: $ULTAR_KEY_DIR/<name>.pem (PKCS#8 PEM). Online keys only: store system os update boot-kernel
# boot-rescue sb-db. The roots never come here: the start-chain root and Secure Boot's PK and KEK stay offline.
set -eu
DIR=${ULTAR_KEY_DIR:?ULTAR_KEY_DIR not set}
cmd=${1:-}; name=${2:-}
fail() { echo "secret-signer: $*" >&2; exit 1; }
case "$name" in
store|system|os|update|verity|boot-kernel|boot-rescue|sb-db) ;;
*) fail "unknown key '$name' (online keys only; the roots stay offline)" ;;
esac
key=$DIR/$name.pem
[ -r "$key" ] || fail "no key $name in ULTAR_KEY_DIR"
want=ed25519; [ "$name" = sb-db ] && want=rsa
if openssl pkey -in "$key" -noout -text 2>/dev/null | head -1 | grep -qi ed25519; then have=ed25519; else have=rsa; fi
[ "$have" = "$want" ] || fail "$name must be an $want key"
case "$cmd" in
public)
  openssl pkey -in "$key" -pubout -outform DER | od -An -v -tx1 | tr -d ' \n'; echo ;;
sign|sign-digest)
  tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
  cat >"$tmp"; size=$(wc -c <"$tmp")
  if [ "$cmd" = sign ]; then
    [ "$want" = ed25519 ] || fail "$name signs digests only"
    [ "$size" -ge 1 ] && [ "$size" -le 4096 ] || fail "message of $size bytes"
    openssl pkeyutl -sign -inkey "$key" -rawin -in "$tmp"
  else
    [ "$want" = rsa ] || fail "$name signs messages only"
    [ "$size" -eq 32 ] || fail "digest of $size bytes"
    openssl pkeyutl -sign -inkey "$key" -in "$tmp" -pkeyopt digest:sha256
  fi ;;
*) sed -n '8,10p' "$0" >&2; exit 2 ;;
esac
