#!/usr/bin/env bash
# GitHub delivery (docs/archiv/integration/delivery.md): signs ONE build with the keys of the key service and lays out the
# files of one GitHub release in <out>, described by ultar-delivery.json. Runs in .github/workflows/deliver.yml (job
# sign, environment ultar-release, keys as its secrets or in AWS KMS) and in tools/release/test-deliver.sh (stand-in signer).
# The same publish scripts as on the release server do the signing (tools/release/vps/publish-*.sh, sign-verity.sh,
# authenticode.sh); only their keys (ext:<name>) and their destination (a directory instead of the web tree and
# ultraos-server) differ. Nothing from the upload is executed: the programs come from ULTAR_TOOLS, built in the same
# job from the same commit (`deliver.sh tools <dir>`).
#
#   deliver.sh tools <dir>                                  builds the programs (release profile) into <dir>
#   deliver.sh apps       <upload.zip> <out>                store packages (pack-upload.sh apps)
#   deliver.sh components <upload.zip> <out>                one runtime component (pack-upload.sh components)
#   deliver.sh models <id>.modelpack.toml <out>             a model pack's manifest (tools/release/models), signed with
#                                                           the store key; the parts beside it go along (modell-holen.py),
#                                                           without any they go on sticks (model-stick.sh)
#   deliver.sh update     <upload.zip> <out>                system update (pack-upload.sh update)
#   deliver.sh os <version> <channel> <notes.json> <out> <file>...   installation media (build-release.sh)
#
# Environment:
#   ULTAR_SIGNER          the signer program (system/core/ultar-signer; dienst-signer.sh, secret-signer.sh or kms-signer.sh in the workflow)
#   ULTAR_TOOLS           the programs of `deliver.sh tools`
#   ULTAR_KEYS            public files of the key ceremony (default tools/release/keys; tools/release/kms-ceremony.sh
#                         writes them): boot-kernel.cert, boot-rescue.cert (start-image subkey certificates of the
#                         offline root), sb-db.crt (the db certificate enrolled on the devices), ultar-allowed-signers
#                         (the os key, as the website publishes it), optional update-rotation-*.uuk (key rotations
#                         carried in every bundle, docs/archiv/SYSTEM-UPDATE.md §2.3)
#   ULTAR_TRUST           the device anchors the results must pass (default: this checkout's rootfs/etc/ultar):
#                         trusted-keys/ (store catalogue), update-keys/ (update bundle); the verity and start-image
#                         anchors are built into uverity-sign/uverity-mk
#   ULTAR_STORE_CURRENT   (apps, components) the current store release: its ultar-catalog.toml and ultar-delivery.json
#                         (tools/release/gh-deliver.py current); empty for the very first store release
#   ULTAR_REVOKED_LIST    (apps) the list of revoked keys, signed into the set (server/ultar-signd/SIGNING.md §5)
#   ULTAR_BEILAGEN        the folder the build job handed over (ultar-build.json, ultar-sbom.cdx.json, ultar-quellen.tar):
#                         SBOM and source package go into the delivery, the rest is named in its provenance (required)
#   GITHUB_SHA            the commit named in ultar-delivery.json
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
V=$REPO/tools/release/vps
GH=$REPO/tools/release/gh-deliver.py
fail() { echo "DELIVER: FEHLER ($*)" >&2; exit 1; }
KIND=${1:-}
[ -n "$KIND" ] || { sed -n '9,16p' "$0"; exit 2; }

if [ "$KIND" = tools ]; then
  DIR=${2:?the directory for the programs}
  mkdir -p "$DIR"
  (cd "$REPO" && cargo build -q --locked --release -p ultar-verity -p ultar-secure -p ultar-update -p ultar-sb-sign \
    --features ultar-verity/werkzeug --bin uverity-mk --bin uverity-sign --bin uupdate-sign --bin ultar-sb-sign \
    && cargo build -q --locked --release -p ultar-catalog --example catalog-check \
    && cargo build -q --locked --release -p ultar-modelpack --bin ultar-modelpack)
  (cd "$REPO/server/ultar-signd" && cargo build -q --locked --release)
  TD=$(cd "$REPO" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
  SD=$(cd "$REPO/server/ultar-signd" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
  install -m 0755 "$TD/release/uverity-mk" "$TD/release/uverity-sign" "$TD/release/uupdate-sign" "$TD/release/ultar-sb-sign" \
    "$TD/release/examples/catalog-check" "$TD/release/ultar-modelpack" "$SD/release/ultar-signd" "$DIR/"
  echo "DELIVER: OK (tools in $DIR)"
  exit 0
fi

TOOLS=${ULTAR_TOOLS:?ULTAR_TOOLS: the programs of deliver.sh tools}
KEYS=${ULTAR_KEYS:-$REPO/tools/release/keys}
TRUST=${ULTAR_TRUST:-$REPO/rootfs/etc/ultar}
[ -f "${ULTAR_BEILAGEN:-}/ultar-build.json" ] || fail "ULTAR_BEILAGEN: the folder of the build job (ultar-build.json, SBOM)"
[ -n "${ULTAR_SIGNER:-}" ] && [ -x "$ULTAR_SIGNER" ] || fail "ULTAR_SIGNER is not a program: ${ULTAR_SIGNER:-}"
for p in uverity-mk uverity-sign uupdate-sign ultar-sb-sign ultar-signd catalog-check ultar-modelpack; do
  [ -x "$TOOLS/$p" ] || fail "$TOOLS/$p missing (deliver.sh tools)"
done
export ULTAR_SIGNER ULTAR_SB_SIGN=$TOOLS/ultar-sb-sign ULTAR_SIGN_SOCK=ext: ULTAR_SIGND=$TOOLS/ultar-signd
export UUPDATE_SIGN=$TOOLS/uupdate-sign UVERITY_SIGN=$TOOLS/uverity-sign UVERITY_MK=$TOOLS/uverity-mk
# the start images: the subkeys in the key service, their certificates from the offline root; Authenticode with db
export BOOT_KEY='ext:boot-{role}' BOOT_CERT="$KEYS/boot-{role}.cert" SB_DB_KEY=ext:sb-db SB_DB_CERT=$KEYS/sb-db.crt
# the verity area of an installation medium (sign-verity.sh installer) with the update key
export VERITY_SECRET=ext:update
# once the owner has checked in a subkey of the offline root for system partitions (OFFEN-PLAN 7.34 b): verity.ed25519, its
# public half, and verity.cert, its certificate; sign-verity.sh then signs with it and checks the result as the release
# kernel does. Half of the pair, or a service whose key is another one, stops the delivery
if [ -e "$KEYS/verity.cert" ] || [ -e "$KEYS/verity.ed25519" ]; then
  [ -r "$KEYS/verity.cert" ] && [ -r "$KEYS/verity.ed25519" ] || fail "verity.cert and verity.ed25519 belong together ($KEYS)"
  VPUB=$("$ULTAR_SIGNER" public verity | tr -d ' \n') || fail "the signer has no key verity"
  grep -qxF "${VPUB: -64}" "$KEYS/verity.ed25519" || fail "the signer's key verity is not $KEYS/verity.ed25519"
  export VERITY_KEY=ext:verity VERITY_CERT=$KEYS/verity.cert
  echo "DELIVER: system partitions signed by the subkey verity (offline root)"
fi
COMMIT=${GITHUB_SHA:-$(git -C "$REPO" rev-parse HEAD 2>/dev/null || echo unknown)}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT

# out_dir <dir>: the release directory, new and empty
out_dir() {
  [ ! -e "$1" ] || [ -z "$(ls -A "$1")" ] || fail "$1 is not empty"
  mkdir -p "$1"; realpath "$1"
}
# store_set <script> <upload.zip> <out>: publish-store.sh or publish-component.sh into a scratch web tree
store_set() {
  local script=$1 zip=$2 out cur=${ULTAR_STORE_CURRENT:-} prev=() set
  out=$(out_dir "$3")
  mkdir -p "$T/work" "$T/base" "$T/web" "$T/current"
  python3 -I "$GH" unpack "$zip" "$T/work"
  (cd "$T/work" && sha256sum -c --quiet SHA256SUMS) || fail "the upload's SHA256SUMS"
  if [ -n "$cur" ] && [ -f "$cur/ultar-catalog.toml" ]; then
    [ -f "$cur/ultar-delivery.json" ] || fail "$cur has a catalogue but no ultar-delivery.json"
    cp "$cur/ultar-catalog.toml" "$T/current/"
    prev=(--previous "$cur/ultar-delivery.json")
  fi
  ULTAR_STORE_BASE=$T/base ULTAR_STORE_WEB=$T/web ULTAR_STORE_CARRY=1 \
    ULTAR_STORE_CURRENT=$([ ${#prev[@]} -gt 0 ] && echo "$T/current" || true) \
    bash "$V/$script" "$T/work" || fail "$script"
  set=$(readlink -f "$T/web/v1")
  [ -f "$set/ultar-catalog.toml.sig" ] || fail "no signed catalogue"
  # the devices' anchor: the store key in rootfs/etc/ultar/trusted-keys (the catalogue is checked with the device code)
  "$TOOLS/catalog-check" "$set/ultar-catalog.toml" "$TRUST/trusted-keys" >"$T/catalog-check.log" 2>&1 \
    || { cat "$T/catalog-check.log" >&2; fail "the catalogue does not pass the devices' check (store key in $TRUST/trusted-keys)"; }
  python3 -I "$GH" index store "$set" "$out" --commit "$COMMIT" --catalog-tool "$V/component-catalog.py" "${prev[@]}"
}

# evidence <release directory>: provenance (and SBOM) signed with the release key, entered in ultar-delivery.json; checked at
# once with the recipient's own tool (OFFEN-PLAN 7.34 e, docs/archiv/integration/delivery.md "Evidence of a delivery")
evidence() {
  local out=$1 f signers=$KEYS/ultar-allowed-signers
  [ -f "$signers" ] || fail "$signers missing (the release key's public half)"
  python3 -I "$REPO/tools/release/nachweis.py" herkunft "$out" "$ULTAR_BEILAGEN" || fail "provenance"
  for f in "$out"/nachweise--*.json; do
    "$TOOLS/ultar-signd" sign-release ext: "$f" >/dev/null || fail "signing $(basename "$f")"
  done
  python3 -I "$REPO/tools/release/nachweis.py" eintragen "$out" || fail "evidence"
  python3 -I "$REPO/tools/release/pruefe-lieferung.py" "$out" --signierer "$signers" --commit "$COMMIT" \
    >"$T/evidence.log" || { cat "$T/evidence.log" >&2; fail "the recipient's check refuses the delivery"; }
  tail -1 "$T/evidence.log"
}

case "$KIND" in
apps)
  [ -z "${ULTAR_REVOKED_LIST:-}" ] || [ -f "$ULTAR_REVOKED_LIST" ] || fail "no file $ULTAR_REVOKED_LIST"
  store_set publish-store.sh "${2:?upload.zip}" "${3:?out}" ;;
components)
  [ -n "${ULTAR_STORE_CURRENT:-}" ] || fail "a component needs the current store release (ULTAR_STORE_CURRENT)"
  store_set publish-component.sh "${2:?upload.zip}" "${3:?out}" ;;
update)
  OUT=$(out_dir "${3:?out}")
  mkdir -p "$T/work"
  python3 -I "$GH" unpack "${2:?upload.zip}" "$T/work"
  (cd "$T/work" && sha256sum -c --quiet SHA256SUMS) || fail "the upload's SHA256SUMS"
  CHANNEL=$(sed -n 's/^channel=//p' "$T/work/manifest.txt")
  [[ $CHANNEL =~ ^[a-z][a-z0-9-]{0,19}$ ]] || fail "channel in manifest.txt"
  ULTAR_UPDATE_KEY=ext:update ULTAR_UPDATE_PUBLIC=$TRUST/update-keys/km-code-craft.ed25519 ULTAR_UPDATE_OUT=$OUT \
    ULTAR_UPDATE_ROTATIONS=$KEYS bash "$V/publish-update.sh" publish "$T/work" "$CHANNEL" || fail "publish-update.sh"
  python3 -I "$GH" index update "$OUT" "$OUT" --commit "$COMMIT" ;;
os)
  VER=${2:?version}; CH=${3:?channel}; NOTES=${4:?notes.json}; OUT=$(out_dir "${5:?out}"); shift 5
  [ $# -gt 0 ] || fail "no file"
  mkdir -p "$T/dl"; echo '{"releases":[]}' >"$T/dl/releases.json"
  "$TOOLS/ultar-signd" ssh-signers ext: >"$T/dl/ultar-allowed-signers" || fail "the os key"
  # the devices' (and the website's) anchor of the release signatures: the allowed-signers line the ceremony wrote
  cmp -s "$T/dl/ultar-allowed-signers" "$KEYS/ultar-allowed-signers" \
    || fail "the os key of the key service is not the one in $KEYS/ultar-allowed-signers"
  ULTAR_DOWNLOADS=$T/dl ULTAR_BACKUP_DIR=$T/backup bash "$V/publish-release.sh" "$VER" "$CH" "$NOTES" "$@" \
    || fail "publish-release.sh"
  python3 -I "$GH" index os "$T/dl" "$OUT" --version "$VER" --commit "$COMMIT" ;;
models)
  M=${2:?manifest}; OUT=$(out_dir "${3:?out}")
  case $M in *.modelpack.toml) ;; *) fail "not a model pack manifest: $M" ;; esac
  mkdir -p "$T/m"; cp "$M" "$T/m/"
  # the store key, checked against the public key the devices trust (tools/release/keys/store.ed25519)
  "$TOOLS/ultar-modelpack" sign-ext "$T/m/$(basename "$M")" --signer "$ULTAR_SIGNER" --name store \
    --expect "$KEYS/store.ed25519" || fail "signing the manifest"
  # parts (named by their SHA-256) beside the manifest: all of them go into the release, or it stops
  parts=(); D=$(cd "$(dirname "$M")" && pwd)
  [ -z "$(find "$D" -maxdepth 1 -type f -regextype posix-extended -regex '.*/[0-9a-f]{64}' -print -quit)" ] || parts=(--parts "$D")
  python3 -I "$GH" index models "$T/m" "$OUT" --commit "$COMMIT" "${parts[@]}" ;;
*) sed -n '9,16p' "$0"; exit 2 ;;
esac
evidence "${OUT:-$3}"
echo "DELIVER: OK ($KIND -> $(ls "${OUT:-$3}" | wc -l) files, ultar-delivery.json)"
