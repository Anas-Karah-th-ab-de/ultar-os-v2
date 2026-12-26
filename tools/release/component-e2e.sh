#!/usr/bin/env bash
# End to end of the "components" path without a real area (docs/archiv/integration/portal-publish.md):
# a tiny fake area (etc/ultar-runtime and one file – not mmdebstrap) goes through the same
# tools/foreign/write-component.sh the build scripts use, tools/release/pack-upload.sh components,
# and tools/release/vps/portal-publish.sh with the real publish-store.sh/publish-component.sh against the
# stand-in signer (tools/release/vps/test-signd.py, throw-away keys) in a scratch tree; then the real Rust
# code reads the result: ultar-catalog's parser and signature check (example catalog-check) and
# ultar-pkg's package check (upkg verify) with the stand-in's store key as the trusted key, and the
# small file's signed manifest must pin the archive the catalogue pins (as the Store checks it).
#
#   bash tools/release/component-e2e.sh        (builder or container: needs cargo, python3 ≥ 3.11 with
#                                               cryptography; nothing on a server is touched)
set -euo pipefail
cd "$(dirname "$0")/../.."
REPO=$PWD
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
fail() { echo "COMPONENT-E2E: FAILED ($*)"; exit 1; }
CARGO=(cargo run -q --offline)
cargo metadata --offline --locked --format-version 1 -q >/dev/null 2>&1 || CARGO=(cargo run -q)

# 1 the fake area (as make-linux-runtime.sh writes etc/ultar-runtime) and a test area
VER=26.04.$(date -u +%Y%m%d)
mkdir -p "$T/area/etc" "$T/area/usr/bin"
printf 'version=%s\nsuite=resolute\narch=amd64\nbuilt=%s\ncomponents=\n' "$VER" "$(date -u +%FT%TZ)" >"$T/area/etc/ultar-runtime"
echo '#!/bin/sh' >"$T/area/usr/bin/hello"; chmod 0755 "$T/area/usr/bin/hello"
cp -a "$T/area" "$T/test-area"; echo "TEST_EXTRA=xvfb TEST_PACKAGE=" >"$T/test-area/etc/ultar-test-build"
if sh tools/foreign/write-component.sh "$T/test-area" "$T/nope" "x" 2>/dev/null; then fail "a test area became a component"; fi
STEM=$(sh tools/foreign/write-component.sh "$T/area" "$T/component" "Linux area (e2e)")
[ "$STEM" = "foreign.linux-runtime-$VER-amd64" ] || fail "stem $STEM"
# what it takes unpacked: its two small files and four folders, a block each (the Store and the service ask for that room)
grep -qx "unpacked = $((6 * 4096))" "$T/component/manifest.toml" && grep -qx "size_installed = $((6 * 4096))" "$T/component/catalog.toml" \
  || fail "room: $(grep -h '^unpacked\|^size_installed' "$T/component/manifest.toml" "$T/component/catalog.toml" | tr '\n' ' ')"

# 2 packed for the portal
OUTZIP=$(bash tools/release/pack-upload.sh components "$T/component" | tee "$T/pack.log" | sed -n 's/^PACK-UPLOAD: OK \([^ ]*\) .*/\1/p')
[ -f "$OUTZIP" ] || { cat "$T/pack.log"; fail "pack-upload"; }
[ "$(basename "$OUTZIP")" = "ultar-component-foreign.linux-programs-$VER-x86_64.zip" ] || fail "ZIP name $OUTZIP"
python3 - "$OUTZIP" "$STEM" <<'PY' || fail "ZIP contents"
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1]); stem = sys.argv[2]
names = sorted(z.namelist())
want = sorted(["component.manifest.toml", "component.payload.tar.gz", stem + ".tar.gz",
               "component.catalog.toml", "BUILD-INFO.txt", "SHA256SUMS"])
assert names == want, names
assert z.getinfo(stem + ".tar.gz").compress_type == zipfile.ZIP_STORED
assert "kind=components" in z.read("BUILD-INFO.txt").decode()
PY
# a directory with a stray file is refused
cp -a "$T/component" "$T/stray"; echo x >"$T/stray/notes.txt"
if bash tools/release/pack-upload.sh components "$T/stray" >/dev/null 2>&1; then fail "pack-upload took a stray file"; fi

# 3 the release server's agent with the stand-in signer: apps first, then the component
V=tools/release/vps
mkdir -p "$T"/{queue,builds,results,work,lib,store,web,signkeys,staging}
export ULTAR_PORTAL_QUEUE=$T/queue ULTAR_PORTAL_BUILDS=$T/builds ULTAR_PORTAL_RESULTS=$T/results ULTAR_PORTAL_WORK=$T/work
export ULTAR_PORTAL_LIB=$T/lib ULTAR_PORTAL_GROUP=$(id -gn) ULTAR_PORTAL_LOCK=$T/lock
export ULTAR_STORE_BASE=$T/store ULTAR_STORE_WEB=$T/web ULTAR_STORE_LIVE=$T/web/v1
export ULTAR_SIGN_SOCK=$T/sign.sock ULTAR_SIGND=$T/signd ULTAR_TEST_SIGN_KEYS=$T/signkeys
printf '#!/bin/sh\nexec python3 -I "%s/%s/test-signd.py" "$@"\n' "$REPO" "$V" >"$T/signd"; chmod 0755 "$T/signd"
python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$T/sign.sock"
cp "$V/publish-store.sh" "$V/publish-component.sh" "$V/component-catalog.py" "$V/publish-update.sh" "$T/lib/"
S=$T/staging
printf 'files\t1.0.0\tsystem\tfiles-1.0.0\n' >"$S/apps.tsv"
echo 'id = "files"' >"$S/files-1.0.0.manifest.toml"; echo x | gzip >"$S/files-1.0.0.payload.tar.gz"
cat >"$S/ultar-catalog.in.toml" <<'CAT'
format_version = 1
[[app]]
id = "files"
category = "system"
source = "ultar"
icon = "files"
publisher = "KM Code Craft"
package = "files-1.0.0.uap"
sha256 = "@SHA256:files-1.0.0.uap@"
size_download = @SIZE:files-1.0.0.uap@
[app.name]
ar = "الملفات"
en = "Files"
[app.summary]
ar = "م"
en = "s"
[app.description]
ar = "و"
en = "d"
CAT
(cd "$S" && sha256sum -- * >SHA256SUMS)
bash "$T/lib/publish-store.sh" "$S" >"$T/store.log" 2>&1 || { cat "$T/store.log"; fail "apps"; }
ID=00000000-0000-7000-8000-0000000000e2
mkdir -p "$T/builds/$ID"; cp "$OUTZIP" "$T/builds/$ID/upload.zip"
printf '{"id":"%s","kind":"components","sha256":"%s","approved_by":"e2e"}' "$ID" "$(sha256sum <"$OUTZIP" | cut -d' ' -f1)" >"$T/queue/$ID.json"
bash "$V/portal-publish.sh"
python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(r["log"]); sys.exit(0 if r["ok"] else 1)' \
  "$T/results/$ID/result.json" >"$T/publish.log" || { cat "$T/publish.log"; fail "publishing the component"; }
L=$T/web/v1
[ -f "$L/$STEM.uap" ] && [ -f "$L/$STEM.tar.gz" ] || fail "files missing in the live set"
cmp -s "$L/$STEM.tar.gz" "$T/component/$STEM.tar.gz" || fail "the published archive is not the built one"

# 4 the real Rust readers, the stand-in's store key as the device's trusted key
mkdir -m 0700 "$T/trusted"; install -m 0644 "$L/keys/km-code-craft.ed25519" "$T/trusted/km-code-craft.ed25519"
"${CARGO[@]}" -p ultar-catalog --example catalog-check -- "$L/ultar-catalog.toml" "$T/trusted" >"$T/rust.log" 2>&1 \
  || { cat "$T/rust.log"; fail "ultar-catalog does not take the catalogue"; }
cat "$T/rust.log"
read -r _ cid arch ver pkg size sum archive size_arc sum_arc _ < <(grep '^component ' "$T/rust.log")
[ "$cid $arch $ver $pkg" = "foreign.linux-programs x86_64 $VER $STEM.uap" ] || fail "entry: $cid $arch $ver $pkg"
[ "$size" = "$(stat -c %s "$L/$STEM.uap")" ] && [ "$sum" = "$(sha256sum <"$L/$STEM.uap" | cut -d' ' -f1)" ] || fail "package pin"
[ "$archive" = "$STEM.tar.gz" ] && [ "$size_arc" = "$(stat -c %s "$L/$archive")" ] \
  && [ "$sum_arc" = "$(sha256sum <"$L/$archive" | cut -d' ' -f1)" ] || fail "archive pin"
grep -q '^apps 1$' "$T/rust.log" || fail "the app went"
ULTAR_TRUSTED=$T/trusted "${CARGO[@]}" -p ultar-pkg --bin upkg -- verify "$L/$STEM.uap" >"$T/upkg.log" 2>&1 \
  || { cat "$T/upkg.log"; fail "ultar-pkg does not take the small file"; }
cat "$T/upkg.log"
tar -xOf "$L/$STEM.uap" ultar-manifest.toml >"$T/signed-manifest.toml"
python3 - "$T/signed-manifest.toml" "$archive" "$size_arc" "$sum_arc" <<'PY' || fail "the signed manifest pins another archive"
import sys, tomllib
c = tomllib.load(open(sys.argv[1], "rb"))["component"]
assert (c["archive"], str(c["size"]), c["sha256"]) == tuple(sys.argv[2:5]), c
PY
rm -f "$OUTZIP"
echo "COMPONENT-E2E: OK ($STEM: written, packed, published with the stand-in signer, read by ultar-catalog and ultar-pkg)"
