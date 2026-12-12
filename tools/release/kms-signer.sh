#!/usr/bin/env bash
# The signer program of the GitHub delivery (protocol: system/core/ultar-signer/src/lib.rs): keys in AWS KMS, in HSMs,
# never exportable. The job `sign` of .github/workflows/deliver.yml gets the right to use them through OIDC (role
# ultar-release-signer, only from the protected environment ultar-release); every use is in CloudTrail.
# docs/integration/delivery.md, "Keys".
#
#   kms-signer.sh public <name>        hex of the DER SubjectPublicKeyInfo (aws kms get-public-key)
#   kms-signer.sh sign <name>          message (1..4096 bytes) on stdin → raw Ed25519 signature (ED25519_SHA_512, RAW)
#   kms-signer.sh sign-digest <name>   SHA-256 digest on stdin → RSA PKCS#1 v1.5 (RSASSA_PKCS1_V1_5_SHA_256, DIGEST)
#
# Key of <name>: ULTAR_KMS_KEY_<NAME> (upper case, - → _; key id, ARN or alias), else alias/ultar-<name>.
# Region: AWS_REGION. Online keys only: store system os update boot-kernel boot-rescue sb-db. The root keys
# (boot-root, sb-pk, sb-kek) only with ULTAR_KMS_CEREMONY=1 (tools/release/kms-ceremony.sh, run by the owner with the owner's
# own credentials; the CI role is not allowed to use them anyway – this is the second lock).
set -euo pipefail
cmd=${1:-}; name=${2:-}
fail() { echo "kms-signer: $*" >&2; exit 1; }
[[ "$name" =~ ^[a-z0-9][a-z0-9-]{0,39}$ ]] || fail "bad key name '$name'"
case "$name" in
store|system|os|update|boot-kernel|boot-rescue|sb-db) ;;
boot-root|sb-pk|sb-kek) [ "${ULTAR_KMS_CEREMONY:-0}" = 1 ] || fail "$name is a root key: only in the key ceremony" ;;
*) fail "unknown key $name" ;;
esac
command -v aws >/dev/null || fail "aws CLI missing"
var=ULTAR_KMS_KEY_$(printf '%s' "$name" | tr 'a-z-' 'A-Z_')
KEY=${!var:-alias/ultar-$name}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
case "$cmd" in
public)
  aws kms get-public-key --key-id "$KEY" --output json >"$tmp/pub.json" || fail "get-public-key $KEY"
  python3 -I - "$tmp/pub.json" "$name" <<'PY'
import base64, json, sys
d = json.load(open(sys.argv[1])); name = sys.argv[2]
want = "RSA_2048" if name.startswith("sb-") else "ECC_NIST_EDWARDS25519"
if d.get("KeyUsage") != "SIGN_VERIFY":
    sys.exit(f"kms-signer: {name}: KeyUsage {d.get('KeyUsage')}, not SIGN_VERIFY")
spec = d.get("KeySpec") or d.get("CustomerMasterKeySpec")
if spec != want:
    sys.exit(f"kms-signer: {name}: KeySpec {spec}, expected {want}")
print(base64.b64decode(d["PublicKey"]).hex())
PY
  ;;
sign|sign-digest)
  cat >"$tmp/msg"; size=$(stat -c %s "$tmp/msg")
  if [ "$cmd" = sign ]; then
    [ "$size" -ge 1 ] && [ "$size" -le 4096 ] || fail "message of $size bytes"
    set -- --message-type RAW --signing-algorithm ED25519_SHA_512
  else
    [ "$size" -eq 32 ] || fail "digest of $size bytes"
    set -- --message-type DIGEST --signing-algorithm RSASSA_PKCS1_V1_5_SHA_256
  fi
  aws kms sign --key-id "$KEY" --message "fileb://$tmp/msg" "$@" --output text --query Signature >"$tmp/sig.b64" \
    || fail "sign with $KEY"
  base64 -d "$tmp/sig.b64" ;;
*) sed -n '6,9p' "$0" >&2; exit 2 ;;
esac
