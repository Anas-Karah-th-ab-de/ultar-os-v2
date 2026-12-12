#!/usr/bin/env bash
# Key ceremony of the GitHub delivery (docs/integration/delivery.md, "Key ceremony"). Run by the OWNER on the owner's
# own computer, from the repository root; `keys` and `github` need the AWS CLI with administrator credentials of the
# delivery's AWS account. Nothing here runs in GitHub Actions.
#
#   kms-ceremony.sh keys
#       makes (once) the online keys in AWS KMS, region AWS_REGION (default eu-central-1), never exportable (HSM):
#       Ed25519 (ECC_NIST_EDWARDS25519) store, system, os, update, boot-kernel, boot-rescue; RSA 2048 sb-db.
#       Alias alias/ultar-<name>. A key that exists is left alone.
#   kms-ceremony.sh github <owner/repo>
#       IAM OIDC provider token.actions.githubusercontent.com (if missing) and the role ultar-release-signer: only a
#       job of <owner/repo> in the environment ultar-release may take it, and it may only kms:Sign (with the
#       algorithm of each key) and kms:GetPublicKey on these seven keys. Prints the role's ARN (GitHub variable
#       ULTAR_AWS_ROLE).
#   kms-ceremony.sh files <offline-root.secret> <from> <until>
#       the public files of tools/release/keys, with the signer program in ULTAR_SIGNER (default
#       tools/release/kms-signer.sh): boot-kernel.cert, boot-rescue.cert – the start-image subkeys in KMS certified by
#       the OFFLINE root of the start chain (uverity-mk kern-cert; versions <from>..<until> = rollback_index range,
#       e.g. 9005..9999 for 0.9.5..0.9.999), sb-db.crt – the db certificate, self-signed by the db key in KMS (enrol
#       it with tools/secureboot/sb.sh auth: copy it as db.crt into the offline key directory), ultar-allowed-signers
#       (os key), store.ed25519, system.ed25519, update.ed25519 (hex public keys)
#   kms-ceremony.sh anchors
#       puts those public keys into the device anchors (a reviewed commit afterwards; order: server/ultar-signd/
#       SIGNING.md §4 – ship the system update first): rootfs/etc/ultar/trusted-keys/km-code-craft.ed25519 (store),
#       trusted-keys/system/km-code-craft.ed25519 (system), update-keys/km-code-craft.ed25519 (the KMS update key
#       ADDED as a second line: images built from now on trust both)
#   kms-ceremony.sh rotation <old-update.secret> <serial>
#       tools/release/keys/update-rotation-<serial>.uuk: the old update key signs the key set {old, KMS key}
#       (uupdate-sign rotate); deliver.sh puts it into every bundle, so devices in the field take the new key
#
# The roots stay offline as before: the start-chain root (system/core/ultar-secure/keys/boot-root.ed25519 holds its
# public half) and Secure Boot's PK and KEK (tools/secureboot/sb.sh keys). Only the keys the delivery uses for every
# release live in KMS.
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
K=$REPO/tools/release/keys
REGION=${AWS_REGION:-eu-central-1}
ED=(store system os update boot-kernel boot-rescue)
ALL=("${ED[@]}" sb-db)
fail() { echo "KMS-CEREMONY: FEHLER ($*)" >&2; exit 1; }
need_aws() { command -v aws >/dev/null || fail "aws CLI missing"; }
signer_public() { "$ULTAR_SIGNER" public "$1" | sed 's/^302a300506032b6570032100//'; }

case "${1:-}" in
keys)
  need_aws
  for n in "${ALL[@]}"; do
    if aws kms describe-key --region "$REGION" --key-id "alias/ultar-$n" >/dev/null 2>&1; then
      echo "KMS-CEREMONY: alias/ultar-$n exists"; continue
    fi
    spec=ECC_NIST_EDWARDS25519; [ "$n" = sb-db ] && spec=RSA_2048
    id=$(aws kms create-key --region "$REGION" --key-spec "$spec" --key-usage SIGN_VERIFY \
      --description "Ultar OS delivery key $n" --tags TagKey=ultar-delivery,TagValue="$n" \
      --output text --query KeyMetadata.KeyId) || fail "create-key $n"
    aws kms create-alias --region "$REGION" --alias-name "alias/ultar-$n" --target-key-id "$id" || fail "create-alias $n"
    echo "KMS-CEREMONY: alias/ultar-$n = $id ($spec)"
  done ;;
github)
  need_aws
  GREPO=${2:?owner/repo}
  [[ $GREPO =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || fail "owner/repo"
  ACC=$(aws sts get-caller-identity --output text --query Account) || fail "aws sts"
  PROV=arn:aws:iam::$ACC:oidc-provider/token.actions.githubusercontent.com
  aws iam get-open-id-connect-provider --open-id-connect-provider-arn "$PROV" >/dev/null 2>&1 \
    || aws iam create-open-id-connect-provider --url https://token.actions.githubusercontent.com \
      --client-id-list sts.amazonaws.com >/dev/null || fail "OIDC provider"
  T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
  ARNS=()
  for n in "${ALL[@]}"; do
    ARNS+=("$(aws kms describe-key --region "$REGION" --key-id "alias/ultar-$n" --output text --query KeyMetadata.Arn)") \
      || fail "no key alias/ultar-$n (kms-ceremony.sh keys first)"
  done
  python3 -I - "$PROV" "$GREPO" "$T" "${ARNS[@]}" <<'PY'
import json, sys
prov, repo, out, arns = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
trust = {"Version": "2012-10-17", "Statement": [{
    "Effect": "Allow", "Principal": {"Federated": prov}, "Action": "sts:AssumeRoleWithWebIdentity",
    "Condition": {"StringEquals": {
        "token.actions.githubusercontent.com:aud": "sts.amazonaws.com",
        "token.actions.githubusercontent.com:sub": "repo:%s:environment:ultar-release" % repo}}}]}
ed, rsa = arns[:-1], arns[-1:]
policy = {"Version": "2012-10-17", "Statement": [
    {"Sid": "PublicKeys", "Effect": "Allow", "Action": "kms:GetPublicKey", "Resource": arns},
    {"Sid": "SignEd25519", "Effect": "Allow", "Action": "kms:Sign", "Resource": ed,
     "Condition": {"StringEquals": {"kms:SigningAlgorithm": "ED25519_SHA_512", "kms:MessageType": "RAW"}}},
    {"Sid": "SignSecureBootDb", "Effect": "Allow", "Action": "kms:Sign", "Resource": rsa,
     "Condition": {"StringEquals": {"kms:SigningAlgorithm": "RSASSA_PKCS1_V1_5_SHA_256", "kms:MessageType": "DIGEST"}}}]}
json.dump(trust, open(out + "/trust.json", "w"), indent=1)
json.dump(policy, open(out + "/policy.json", "w"), indent=1)
PY
  if aws iam get-role --role-name ultar-release-signer >/dev/null 2>&1; then
    aws iam update-assume-role-policy --role-name ultar-release-signer --policy-document "file://$T/trust.json"
  else
    aws iam create-role --role-name ultar-release-signer --max-session-duration 3600 \
      --description "Ultar OS delivery: signing in the GitHub environment ultar-release" \
      --assume-role-policy-document "file://$T/trust.json" >/dev/null || fail "create-role"
  fi
  aws iam put-role-policy --role-name ultar-release-signer --policy-name ultar-release-sign \
    --policy-document "file://$T/policy.json" || fail "put-role-policy"
  aws iam get-role --role-name ultar-release-signer --output text --query Role.Arn ;;
files)
  ROOT=${2:?the offline root secret of the start chain}; FROM=${3:?from version}; UNTIL=${4:?until version}
  export ULTAR_SIGNER=${ULTAR_SIGNER:-$REPO/tools/release/kms-signer.sh}
  MK=${UVERITY_MK:-}; SB=${ULTAR_SB_SIGN:-}; SD=${ULTAR_SIGND:-}
  if [ -z "$MK$SB$SD" ]; then
    (cd "$REPO" && cargo build -q --locked --release -p ultar-verity -p ultar-sb-sign --features ultar-verity/werkzeug \
      --bin uverity-mk --bin ultar-sb-sign) && (cd "$REPO/server/ultar-signd" && cargo build -q --locked --release)
    MK=$REPO/target/release/uverity-mk; SB=$REPO/target/release/ultar-sb-sign
    SD=$REPO/server/ultar-signd/target/release/ultar-signd
  fi
  mkdir -p "$K"
  for role in kernel rescue; do
    "$MK" kern-cert --root "$ROOT" --sub "ext:boot-$role" --roles "$role" --from "$FROM" --until "$UNTIL" \
      --out "$K/boot-$role.cert" || fail "certificate of boot-$role"
  done
  "$SB" cert --cn "Ultar OS Secure Boot db" --org "KM Code Craft" --key ext:sb-db --usage signing --days 3650 \
    --out "$K/sb-db.crt" || fail "db certificate"
  "$SD" ssh-signers ext: >"$K/ultar-allowed-signers" || fail "os key"
  for n in store system update; do signer_public "$n" >"$K/$n.ed25519"; done
  for n in store system update; do [[ $(cat "$K/$n.ed25519") =~ ^[0-9a-f]{64}$ ]] || fail "public key $n"; done
  echo "KMS-CEREMONY: OK (files in $K; check them, then: kms-ceremony.sh anchors, commit)" ;;
anchors)
  for n in store system update; do [[ $(cat "$K/$n.ed25519" 2>/dev/null) =~ ^[0-9a-f]{64}$ ]] || fail "$K/$n.ed25519 (files first)"; done
  E=$REPO/rootfs/etc/ultar
  cp "$K/store.ed25519" "$E/trusted-keys/km-code-craft.ed25519"
  cp "$K/system.ed25519" "$E/trusted-keys/system/km-code-craft.ed25519"
  grep -qx "$(cat "$K/update.ed25519")" "$E/update-keys/km-code-craft.ed25519" || cat "$K/update.ed25519" >>"$E/update-keys/km-code-craft.ed25519"
  echo "KMS-CEREMONY: OK (anchors written; git diff rootfs/etc/ultar, then a pull request)" ;;
rotation)
  OLD=${2:?the old update key file}; SERIAL=${3:?serial}
  [[ $SERIAL =~ ^[1-9][0-9]*$ ]] || fail "serial"
  US=${UUPDATE_SIGN:-$REPO/target/release/uupdate-sign}
  [ -x "$US" ] || (cd "$REPO" && cargo build -q --locked --release -p ultar-update --bin uupdate-sign)
  T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
  head -1 "$REPO/rootfs/etc/ultar/update-keys/km-code-craft.ed25519" >"$T/old.ed25519"
  cp "$K/update.ed25519" "$T/new.ed25519"
  "$US" rotate --key "$OLD" --serial "$SERIAL" --created "$(date +%s)" --public "$T/old.ed25519" \
    --public "$T/new.ed25519" --out "$K/update-rotation-$SERIAL.uuk" --lang en || fail "rotate"
  echo "KMS-CEREMONY: OK ($K/update-rotation-$SERIAL.uuk)" ;;
*) sed -n '2,32p' "$0"; exit 2 ;;
esac
