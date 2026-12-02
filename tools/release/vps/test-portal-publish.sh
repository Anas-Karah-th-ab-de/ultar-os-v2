#!/bin/bash
# Self-test of portal-publish.sh in a scratch tree with stand-ins for the publish scripts (no keys, no
# server needed): what is signed is exactly the approved ZIP, anything else ends as a failed result, and
# every request leaves the queue. Usage: bash tools/release/vps/test-portal-publish.sh
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
mkdir -p "$T"/{queue,builds,results,work,lib,live-sets}
export ULTAR_PORTAL_QUEUE=$T/queue ULTAR_PORTAL_BUILDS=$T/builds ULTAR_PORTAL_RESULTS=$T/results ULTAR_PORTAL_WORK=$T/work
export ULTAR_PORTAL_LIB=$T/lib ULTAR_PORTAL_GROUP=$(id -gn) ULTAR_STORE_LIVE=$T/live ULTAR_PORTAL_LOCK=$T/lock
export ULTAR_UPDATE_PUBLIC=$T/update.pub UUPDATE_SIGN=$T/no-such-program
echo aa >"$T/update.pub"
# stand-in for publish-store.sh: "signs" every staged app into a new set and switches the live link
cat >"$T/lib/publish-store.sh" <<'STUB'
#!/bin/bash
set -euo pipefail
IN=$1; NEW=$(dirname "$ULTAR_STORE_LIVE")/live-sets/$(date +%s%N); mkdir -p "$NEW/keys"
while IFS=$'\t' read -r id ver role stem; do
  S=$(mktemp -d); echo "key\nsig-of-$stem" >"$S/ultar-sig.ed25519"; cp "$IN/$stem.manifest.toml" "$S/ultar-manifest.toml"
  tar -C "$S" -cf "$NEW/$stem.uap" ultar-manifest.toml ultar-sig.ed25519; rm -rf "$S"
done <"$IN/apps.tsv"
cp "$IN/ultar-catalog.in.toml" "$NEW/ultar-catalog.toml"; echo sig >"$NEW/ultar-catalog.toml.sig"
echo store >"$NEW/keys/km-code-craft.ed25519"; echo system >"$NEW/keys/system-km-code-craft.ed25519"
ln -sfn "$NEW" "$ULTAR_STORE_LIVE"; echo "PUBLISH-STORE: OK (stand-in)"
STUB
cp "$D/publish-update.sh" "$T/lib/"
fail() { echo "TEST-PORTAL-PUBLISH: FAILED ($*)"; exit 1; }
# a build: $1 id, rest name=content pairs; writes upload.zip and echoes its SHA-256
build() {
  local id=$1; shift; local src; src=$(mktemp -d)
  for pair in "$@"; do printf '%s\n' "${pair#*=}" >"$src/${pair%%=*}"; done
  (cd "$src" && sha256sum -- * >SHA256SUMS)
  mkdir -p "$T/builds/$id"
  python3 - "$src" "$T/builds/$id/upload.zip" <<'PY'
import os, sys, zipfile
with zipfile.ZipFile(sys.argv[2], "w") as z:
    for n in sorted(os.listdir(sys.argv[1])):
        z.write(os.path.join(sys.argv[1], n), n)
PY
  rm -rf "$src"; sha256sum <"$T/builds/$id/upload.zip" | cut -d' ' -f1
}
request() { printf '{"id":"%s","kind":"%s","sha256":"%s","approved_by":"a@b"}' "$1" "$2" "$3" >"$T/queue/$1.json"; }
ok_of() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["ok"])' "$T/results/$1/result.json"; }
log_of() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["log"])' "$T/results/$1/result.json"; }
A=00000000-0000-7000-8000-00000000000a; B=00000000-0000-7000-8000-00000000000b; C=00000000-0000-7000-8000-00000000000c
U=00000000-0000-7000-8000-00000000000d; X=00000000-0000-7000-8000-00000000000e
APPS=("apps.tsv=$(printf 'files\t1.0.0\tsystem\tfiles-1.0.0\n')" "files-1.0.0.manifest.toml=id = \"files\"" "files-1.0.0.payload.tar.gz=x" "ultar-catalog.in.toml=format_version = 1")
# 1 approved package set: published, signatures there, request gone
request $A apps "$(build $A "${APPS[@]}")"
# … with the uploader's words in three languages (quotes, a line break and a control character inside)
python3 - "$T/queue/$A.json" <<'PY'
import json, sys
r = json.load(open(sys.argv[1]))
r["news"] = {"ar": "جديد", "en": 'New: "quoted"\nsecond line\x07', "de": "Neu"}
json.dump(r, open(sys.argv[1], "w"))
PY
# 2 the ZIP was exchanged after the approval
build $B "${APPS[@]}" >/dev/null; request $B apps "$(printf 'f%.0s' {1..64})"
# 3 a file that does not match SHA256SUMS (ZIP made by hand)
shaC=$(build $C "${APPS[@]}")
python3 - "$T/builds/$C/upload.zip" <<'PY'
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1]); files = {n: z.read(n) for n in z.namelist()}; z.close()
files["files-1.0.0.payload.tar.gz"] = b"changed"
with zipfile.ZipFile(sys.argv[1], "w") as z:
    for n, d in files.items(): z.writestr(n, d)
PY
request $C apps "$(sha256sum <"$T/builds/$C/upload.zip" | cut -d' ' -f1)"
# 4 a system update without an installed signing program; 5 a request with a name that is no id; 6 a path in the ZIP
request $U update "$(build $U "manifest.txt=$(printf 'version=1\nchannel=stable\n')" "kernel.efi=MZ" "system.ext4.xz=x")"
echo "{}" >"$T/queue/not-an-id.json"
mkdir -p "$T/builds/$X"; python3 -c 'import sys,zipfile; z=zipfile.ZipFile(sys.argv[1],"w"); z.writestr("../../evil","x"); z.writestr("ok","y"); z.close()' "$T/builds/$X/upload.zip"
request $X apps "$(sha256sum <"$T/builds/$X/upload.zip" | cut -d' ' -f1)"

bash "$D/portal-publish.sh"

[ "$(ok_of $A)" = True ] || fail "approved set not published: $(log_of $A)"
for f in ultar-catalog.toml.sig store-key.ed25519 system-key.ed25519 packages.sha256 files-1.0.0.uap.sig; do
  [ -s "$T/results/$A/signatures/$f" ] || fail "signature $f missing"
done
python3 - "$T/results/$A/signatures/ultar-catalog.toml" <<'PY' || fail "what is new did not reach the catalogue"
import sys, tomllib
news = tomllib.load(open(sys.argv[1], "rb"))["news"]
assert news == {"ar": "جديد", "en": 'New: "quoted"\nsecond line', "de": "Neu"}, news
PY
[ "$(ok_of $B)" = False ] && log_of $B | grep -q "not the approved file" || fail "exchanged ZIP: $(log_of $B)"
[ "$(ok_of $C)" = False ] && log_of $C | grep -q "checksums" || fail "checksum: $(log_of $C)"
[ "$(ok_of $U)" = False ] && log_of $U | grep -q "no installed signing program" || fail "update without program: $(log_of $U)"
[ "$(ok_of $X)" = False ] && log_of $X | grep -q "breaks the rules" || fail "path in ZIP: $(log_of $X)"
[ ! -e "$T/evil" ] && [ ! -e "$T/work/evil" ] || fail "a path left the work directory"
[ -z "$(ls -A "$T/queue")" ] || fail "requests left in the queue: $(ls -A "$T/queue")"
[ -z "$(ls -A "$T/work")" ] || fail "work directory not cleaned"
[ "$(ls "$T/live-sets" | wc -l)" = 1 ] || fail "only the approved set may reach the store"
# a second run does nothing (no request, results stay)
bash "$D/portal-publish.sh"; [ "$(ok_of $A)" = True ] || fail "second run"
echo "TEST-PORTAL-PUBLISH: ALLES OK"
