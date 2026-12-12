#!/usr/bin/env bash
# Stand-in for `aws kms get-public-key|sign` in the tests (test-deliver.sh, sign-chain-staging.sh CHAIN=delivery):
# kms-signer.sh runs unchanged against it. It answers with the throw-away keys of test-signer.sh
# (ULTAR_TEST_SIGNER_DIR) and refuses what KMS refuses (an algorithm or message type the key does not take).
# Every call is logged to AWS_LOG, so a test can see which keys were used. Put it on PATH as `aws`.
set -euo pipefail
echo "$*" >>"$AWS_LOG"
[ "$1" = kms ] || { echo "aws stand-in: only kms" >&2; exit 2; }
op=$2; shift 2
key= msg= mtype= alg=
while [ $# -gt 0 ]; do
  case "$1" in
  --key-id) key=$2; shift 2 ;; --message) msg=${2#fileb://}; shift 2 ;; --message-type) mtype=$2; shift 2 ;;
  --signing-algorithm) alg=$2; shift 2 ;; --output|--query) shift 2 ;; *) echo "aws stand-in: $1" >&2; exit 2 ;;
  esac
done
name=${key#alias/ultar-}
[ "$name" != "$key" ] || { echo "aws stand-in: key $key" >&2; exit 2; }
S=$(dirname "$(readlink -f "$0")")/test-signer.sh
case "$op" in
get-public-key)
  spec=ECC_NIST_EDWARDS25519; case "$name" in sb-*) spec=RSA_2048 ;; esac
  pub=$(sh "$S" public "$name" | python3 -c 'import base64,sys; print(base64.b64encode(bytes.fromhex(sys.stdin.read().strip())).decode())')
  printf '{"KeyId":"%s","KeyUsage":"SIGN_VERIFY","KeySpec":"%s","PublicKey":"%s"}\n' "$key" "$spec" "$pub" ;;
sign)
  case "$name:$mtype:$alg" in
  sb-*:DIGEST:RSASSA_PKCS1_V1_5_SHA_256) sh "$S" sign-digest "$name" <"$msg" | base64 -w0; echo ;;
  sb-*:*) echo "aws stand-in: ValidationException ($alg/$mtype on RSA)" >&2; exit 254 ;;
  *:RAW:ED25519_SHA_512) sh "$S" sign "$name" <"$msg" | base64 -w0; echo ;;
  *) echo "aws stand-in: ValidationException ($alg/$mtype on Ed25519)" >&2; exit 254 ;;
  esac ;;
*) echo "aws stand-in: $op" >&2; exit 2 ;;
esac
