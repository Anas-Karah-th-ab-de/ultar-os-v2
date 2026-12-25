#!/usr/bin/env bash
# Packs a finished build as the ZIP that is uploaded in the portal
# (https://code-craft.tech/portal → Ultar OS → New build). Runs on the builder, never on the release server.
#
#   bash tools/release/pack-upload.sh apps   [out/store-staging]          after build-apps.sh
#   bash tools/release/pack-upload.sh update [out/release/update-desktop] after build-release.sh
#   bash tools/release/pack-upload.sh components <OUT>/component          after make-linux-runtime.sh or
#                                                                          make-android-runtime.sh
#
# apps:   every package is installed and started through the real launcher code first (check-staging.sh);
#         a staging directory that fails is not packed.
# update: manifest.txt, kernel.efi and system.ext4.xz – without uupdate-sign and without the unpacked image:
#         the release server signs with its own installed program and never runs anything that was uploaded.
# components: one runtime component („Linux programs“, „Windows programs“ or „Android apps“), unsigned:
#         component.manifest.toml, component.payload.tar.gz (runtime.txt, SOURCES), the area archive
#         (<stem>.tar.gz) and component.catalog.toml (its one [[component]] table, the small signed file's
#         size and SHA-256 as @SIZE:package@/@SHA256:package@) – the release server signs the .uap and the
#         catalogue (docs/archiv/integration/portal-publish.md). Checked here: manifest id/kind, archive size and
#         SHA-256 equal to the manifest, the catalogue table as the Store's parser takes it, no other file,
#         no test area (etc/ultar-test-build in the archive), at most 2 GiB.
# All get BUILD-INFO.txt (commit, time, builder, check) and a fresh SHA256SUMS over exactly the packed files.
# Result: out/upload/ultar-apps-<UTC time>.zip, out/upload/ultar-update-<version>-<edition>.zip or
#         out/upload/ultar-component-<catalogue id>-<area version>-<arch>.zip
set -euo pipefail
cd "$(dirname "$0")/../.."
KIND=${1:-}
fail() { echo "PACK-UPLOAD: ERROR ($*)" >&2; exit 1; }
case "$KIND" in
  apps) DIR=$(realpath "${2:-out/store-staging}") ;;
  update) DIR=$(realpath "${2:-out/release/update-desktop}") ;;
  components) [ -n "${2:-}" ] || fail "components needs the directory (OUT/component of make-*-runtime.sh)"
    DIR=$(realpath "$2") ;;
  *) sed -n '2,9p' "$0"; exit 2 ;;
esac
[ -d "$DIR" ] || fail "no directory $DIR"
OUT=out/upload; mkdir -p "$OUT"
# next to the result (a large archive is hard-linked, not copied, when it lies on the same file system)
W=$(mktemp -d "$PWD/$OUT/.pack-XXXXXX"); trap 'rm -rf "$W"' EXIT
CHECKED="no"
if [ "$KIND" = apps ]; then
  [ -f "$DIR/apps.tsv" ] && [ -f "$DIR/ultar-catalog.in.toml" ] || fail "not a store staging directory (run build-apps.sh)"
  (cd "$DIR" && sha256sum -c --quiet SHA256SUMS) || fail "staging changed since build-apps.sh"
  bash tools/release/check-staging.sh "$DIR" >"$W/check.log" 2>&1 || { tail -20 "$W/check.log"; fail "check-staging"; }
  CHECKED="check-staging ok ($(wc -l <"$DIR/apps.tsv") apps installed and started)"
  cp "$DIR/apps.tsv" "$DIR/ultar-catalog.in.toml" "$W/"
  [ ! -f "$DIR/remove.list" ] || cp "$DIR/remove.list" "$W/"
  while IFS=$'\t' read -r id ver role stem; do
    cp "$DIR/$stem.manifest.toml" "$DIR/$stem.payload.tar.gz" "$W/"
  done <"$DIR/apps.tsv"
  NAME=ultar-apps-$(date -u +%Y%m%d-%H%M).zip
elif [ "$KIND" = components ]; then
  [ -f "$DIR/manifest.toml" ] && [ -f "$DIR/catalog.toml" ] && [ -d "$DIR/payload" ] \
    || fail "not a component directory (OUT/component of make-linux-runtime.sh / make-android-runtime.sh)"
  archives=$(cd "$DIR" && ls -A | grep -v -x -e manifest.toml -e catalog.toml -e payload || true)
  [ "$(printf '%s\n' "$archives" | grep -c .)" = 1 ] && [ -f "$DIR/$archives" ] && [ ! -L "$DIR/$archives" ] \
    || fail "the directory must hold manifest.toml, catalog.toml, payload/ and the one archive – found: $(echo $archives)"
  extra=$(cd "$DIR/payload" && ls -A | grep -v -x -e runtime.txt -e SOURCES || true)
  [ -z "$extra" ] && [ -f "$DIR/payload/runtime.txt" ] || fail "payload/ holds runtime.txt and optionally SOURCES, nothing else ($(echo $extra))"
  [ -z "$(find "$DIR/payload" -mindepth 1 ! -type f)" ] || fail "payload/: plain files only"
  echo "PACK-UPLOAD: checking $archives ($(stat -c %s "$DIR/$archives") bytes) …"
  SUM=$(sha256sum "$DIR/$archives" | cut -d' ' -f1)
  INFO=$(python3 -I tools/release/vps/component-catalog.py check "$DIR/manifest.toml" "$DIR/catalog.toml" "$DIR/$archives" "$SUM") \
    || fail "component"
  read -r CID CARCH CVER STEM <<EOF
$INFO
EOF
  # the archive's own etc/ultar-runtime is the payload's runtime.txt, and it is no test area
  tar -xzOf "$DIR/$archives" ./etc/ultar-runtime >"$W/runtime.txt" 2>/dev/null || fail "the archive has no ./etc/ultar-runtime"
  cmp -s "$W/runtime.txt" "$DIR/payload/runtime.txt" || fail "payload/runtime.txt is not the archive's etc/ultar-runtime"
  if tar -tzf "$DIR/$archives" | grep -q -x './etc/ultar-test-build'; then fail "the archive is a test area (TEST_EXTRA/TEST_PACKAGE)"; fi
  rm -f "$W/runtime.txt"
  CHECKED="component ok ($CID $CVER $CARCH: manifest, archive size and SHA-256, catalogue table, no test area)"
  cp "$DIR/manifest.toml" "$W/component.manifest.toml"
  cp "$DIR/catalog.toml" "$W/component.catalog.toml"
  tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$DIR/payload" -cf - . | gzip -9n >"$W/component.payload.tar.gz"
  ln "$DIR/$archives" "$W/$archives" 2>/dev/null || cp "$DIR/$archives" "$W/$archives"
  NAME=ultar-component-$CID-$CVER-$CARCH.zip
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
if [ "$KIND" = components ] && [ "$(stat -c %s "$OUT/$NAME")" -gt $((2 * 1024 * 1024 * 1024)) ]; then
  rm -f "$OUT/$NAME"; fail "the ZIP is larger than 2 GiB (the portal's limit)"
fi
[ "$DIRTY" = no ] || echo "PACK-UPLOAD: note: the working tree has uncommitted changes (stated in BUILD-INFO.txt)"
echo "PACK-UPLOAD: OK $OUT/$NAME $(stat -c %s "$OUT/$NAME") bytes sha256=$(sha256sum "$OUT/$NAME" | cut -d' ' -f1)"
case "$KIND" in apps) WHAT='Store apps' ;; update) WHAT='System update' ;; *) WHAT='Runtime component' ;; esac
echo "PACK-UPLOAD: upload it at https://code-craft.tech/portal/ultar-os (New build → $WHAT) or: tools/release/portal-upload.sh upload $WHAT $OUT/$NAME \"<title>\" \"<notes>\""
