#!/usr/bin/env bash
# Packs a finished build as the ZIP that is uploaded in the portal
# (https://code-craft.tech/portal → Ultar OS → New build). Runs on the builder, never on the release server.
#
#   bash tools/release/pack-upload.sh apps   [out/store-staging]          after build-apps.sh
#   bash tools/release/pack-upload.sh update [out/release/update-desktop] after build-release.sh
#
# apps:   every package is installed and started through the real launcher code first (check-staging.sh);
#         a staging directory that fails is not packed.
# update: manifest.txt, kernel.efi and system.ext4.xz – without uupdate-sign and without the unpacked image:
#         the release server signs with its own installed program and never runs anything that was uploaded.
# Both get BUILD-INFO.txt (commit, time, builder, check) and a fresh SHA256SUMS over exactly the packed files.
# Result: out/upload/ultar-apps-<UTC time>.zip or out/upload/ultar-update-<version>-<edition>.zip
set -euo pipefail
cd "$(dirname "$0")/../.."
KIND=${1:-}
fail() { echo "PACK-UPLOAD: ERROR ($*)" >&2; exit 1; }
case "$KIND" in
  apps) DIR=$(realpath "${2:-out/store-staging}") ;;
  update) DIR=$(realpath "${2:-out/release/update-desktop}") ;;
  *) sed -n '2,7p' "$0"; exit 2 ;;
esac
[ -d "$DIR" ] || fail "no directory $DIR"
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
OUT=out/upload; mkdir -p "$OUT"
CHECKED="no"
if [ "$KIND" = apps ]; then
  [ -f "$DIR/apps.tsv" ] && [ -f "$DIR/ultar-catalog.in.toml" ] || fail "not a store staging directory (run build-apps.sh)"
  (cd "$DIR" && sha256sum -c --quiet SHA256SUMS) || fail "staging changed since build-apps.sh"
  bash tools/release/check-staging.sh "$DIR" >"$W/check.log" 2>&1 || { tail -20 "$W/check.log"; fail "check-staging"; }
  CHECKED="check-staging ok ($(wc -l <"$DIR/apps.tsv") apps installed and started)"
  cp "$DIR/apps.tsv" "$DIR/ultar-catalog.in.toml" "$W/"
  while IFS=$'\t' read -r id ver role stem; do
    cp "$DIR/$stem.manifest.toml" "$DIR/$stem.payload.tar.gz" "$W/"
  done <"$DIR/apps.tsv"
  NAME=ultar-apps-$(date -u +%Y%m%d-%H%M).zip
else
  for f in manifest.txt kernel.efi system.ext4.xz SHA256SUMS; do [ -f "$DIR/$f" ] || fail "$f missing (run build-release.sh)"; done
  (cd "$DIR" && sha256sum -c --quiet --ignore-missing SHA256SUMS) || fail "update files changed since build-release.sh"
  CHECKED="checksums of build-release.sh ok"
  cp "$DIR/manifest.txt" "$DIR/kernel.efi" "$DIR/system.ext4.xz" "$W/"
  VER=$(sed -n 's/^version=//p' "$DIR/manifest.txt"); EDITION=$(sed -n 's/^edition=//p' "$DIR/manifest.txt")
  [ -n "$VER" ] && [ -n "$EDITION" ] || fail "manifest.txt: version/edition"
  NAME=ultar-update-$VER-$EDITION.zip
fi
rm -f "$W/check.log"
DIRTY=no; [ -z "$(git status --porcelain 2>/dev/null)" ] || DIRTY=yes
cat >"$W/BUILD-INFO.txt" <<INFO
kind=$KIND
commit=$(git rev-parse HEAD 2>/dev/null || echo unknown)
branch=$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo unknown)
uncommitted_changes=$DIRTY
built_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)
builder=$(hostname)
checked=$CHECKED
INFO
(cd "$W" && sha256sum -- * >SHA256SUMS)
rm -f "$OUT/$NAME"
python3 - "$W" "$OUT/$NAME" <<'PY'
import os, sys, zipfile
src, out = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(out, "w", allowZip64=True) as z:
    for name in sorted(os.listdir(src)):
        packed = name.endswith((".gz", ".xz"))   # already compressed
        z.write(os.path.join(src, name), name, zipfile.ZIP_STORED if packed else zipfile.ZIP_DEFLATED)
PY
[ "$DIRTY" = no ] || echo "PACK-UPLOAD: note: the working tree has uncommitted changes (stated in BUILD-INFO.txt)"
echo "PACK-UPLOAD: OK $OUT/$NAME $(stat -c %s "$OUT/$NAME") bytes sha256=$(sha256sum "$OUT/$NAME" | cut -d' ' -f1)"
echo "PACK-UPLOAD: upload it at https://code-craft.tech/portal/ultar-os (New build → $([ "$KIND" = apps ] && echo 'Store apps' || echo 'System update'))"
