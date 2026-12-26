#!/bin/sh
# Writes the UNSIGNED runtime component of a Linux area (docs/archiv/integration/ultar-foreign.md, „Der
# Linux-Bereich als Komponente“; docs/archiv/integration/portal-publish.md, kind "components"):
#
#   tools/foreign/write-component.sh TREE DEST NAME [EXTRA-PAYLOAD-FILE ...]
#
#   TREE   the area (its etc/ultar-runtime says version, arch, components and – with the Android
#          runtime – android=<runtime version>)
#   DEST   emptied and filled with:
#            manifest.toml          the upkg manifest (id foreign.linux-runtime, kind data, [component])
#            payload/               runtime.txt (= the area's etc/ultar-runtime) and the extra files
#            <stem>.tar.gz          the area as the streamed archive
#            catalog.toml           the [[component]] table for the Store's catalogue, from
#                                   tools/release/catalog/foreign.<linux|windows|android>-runtime.toml;
#                                   everything filled in except the small signed file's
#                                   @SIZE:package@ and @SHA256:package@ (the release server signs it)
#   NAME   the manifest's `name`
#
# Which entry it is follows from the area: android= in etc/ultar-runtime → „Android apps“
# (foreign.android-apps, requires Wine in the area: its catalogue text describes it), components
# with windows → „Windows programs“, otherwise „Linux programs“. Prints the stem.
#
# Never from a test area: an area built with TEST_EXTRA or TEST_PACKAGE carries etc/ultar-test-build
# (make-linux-runtime.sh) and is refused here – its extra packages must never reach a device.
# Signing is not done here: make-*-runtime.sh sign locally with ULTAR_PKG_KEY, or
# tools/release/pack-upload.sh components DEST packs it for the portal and the release server signs.
set -eu
fail() { echo "write-component: $*" >&2; exit 1; }
TREE=${1:?the area}
DEST=${2:?the destination directory}
NAME=${3:?the manifest name}
shift 3
REPO=$(cd "$(dirname "$0")/../.." && pwd)
RT="$TREE/etc/ultar-runtime"
[ -f "$RT" ] || fail "$TREE is no Linux area (no etc/ultar-runtime)"
if [ -e "$TREE/etc/ultar-test-build" ]; then
  fail "the area was built with test extras ($(cat "$TREE/etc/ultar-test-build")): build it again without TEST_EXTRA/TEST_PACKAGE for a component"
fi
field() { sed -n "s/^$1=//p" "$RT" | head -1; }
VERSION=$(field version); DEBARCH=$(field arch); PARTS=$(field components); ANDROID=$(field android)
case "$VERSION" in ''|*[!A-Za-z0-9.+_-]*) fail "etc/ultar-runtime: version '$VERSION'" ;; esac
case "$DEBARCH" in amd64) ARCH=x86_64 ;; arm64) ARCH=aarch64 ;; *) fail "etc/ultar-runtime: arch '$DEBARCH'" ;; esac
case "$PARTS" in *[!a-z\ ]*) fail "etc/ultar-runtime: components '$PARTS'" ;; esac
case "$ANDROID" in *[!A-Za-z0-9.+_-]*) fail "etc/ultar-runtime: android '$ANDROID'" ;; esac
case "$NAME" in *[\"\\]*) fail "NAME: no quotes or backslashes" ;; esac
HAS_WINDOWS=no
for p in $PARTS; do
  case "$p" in windows) HAS_WINDOWS=yes ;; *) fail "etc/ultar-runtime: unknown part $p" ;; esac
done
if [ -n "$ANDROID" ]; then
  [ "$HAS_WINDOWS" = yes ] || fail "Android apps: the catalogue entry describes the area with Wine – build the Android runtime on the area made with COMPONENTS=windows"
  KIND=android; STEM="foreign.linux-runtime-$VERSION-android-$DEBARCH"
elif [ "$HAS_WINDOWS" = yes ]; then
  KIND=windows; STEM="foreign.linux-runtime-$VERSION-windows-$DEBARCH"
else
  KIND=linux; STEM="foreign.linux-runtime-$VERSION-$DEBARCH"
fi
TEMPLATE="$REPO/tools/release/catalog/foreign.$KIND-runtime.toml"
[ -f "$TEMPLATE" ] || fail "no $TEMPLATE"

rm -rf "$DEST"
mkdir -p "$DEST/payload"
cp "$RT" "$DEST/payload/runtime.txt"
for extra in "$@"; do
  [ -f "$extra" ] || fail "no payload file $extra"
  cp "$extra" "$DEST/payload/"
done
ARCHIVE="$DEST/$STEM.tar.gz"
(cd "$TREE" && tar --numeric-owner --sort=name --exclude='./proc/*' --exclude='./sys/*' \
   --exclude='./dev/*' --exclude='./run/*' --exclude='./tmp/*' -cf - .) | gzip -6n >"$ARCHIVE"
SIZE=$(stat -c %s "$ARCHIVE")
SUM=$(sha256sum "$ARCHIVE" | cut -d' ' -f1)
# what the archive takes on the device's disk, in whole blocks (its many small files take far more than their bytes)
UNPACKED=$(python3 -I "$REPO/tools/release/ausgepackt.py" "$ARCHIVE") || fail "how much the archive takes unpacked"
{
  echo "id = \"foreign.linux-runtime\""
  echo "name = \"$NAME\""
  echo "version = \"$VERSION\""
  echo "arch = \"$ARCH\""
  echo "kind = \"data\""
  echo "publisher = \"KM Code Craft\""
  echo "size = $SIZE"
  echo
  echo "[component]"
  echo "archive = \"$STEM.tar.gz\""
  echo "size = $SIZE"
  echo "sha256 = \"$SUM\""
  echo "unpacked = $UNPACKED"
  echo "components = \"$(echo $PARTS)\""
  [ -z "$ANDROID" ] || echo "android = \"$ANDROID\""
} >"$DEST/manifest.toml"
# The catalogue table: the template without its comments, the area's values filled in. Only the
# release server knows the signed small file, so its size and digest stay placeholders.
{
  echo "# $STEM – written by tools/foreign/write-component.sh from $(basename "$TEMPLATE")"
  grep -v '^[[:space:]]*#' "$TEMPLATE" | sed \
    -e "s|@VERSION@|$VERSION|g" -e "s|@ARCH@|$ARCH|g" -e "s|@DEBARCH@|$DEBARCH|g" \
    -e "s|@SIZE:archive@|$SIZE|g" -e "s|@SHA256:archive@|$SUM|g" -e "s|@UNPACKED@|$UNPACKED|g"
} >"$DEST/catalog.toml"
left=$(grep -o '@[A-Z0-9:a-z]*@' "$DEST/catalog.toml" | sort -u | tr '\n' ' ')
[ "$left" = "@SHA256:package@ @SIZE:package@ " ] || fail "catalogue table: placeholders left: $left"
echo "$STEM"
