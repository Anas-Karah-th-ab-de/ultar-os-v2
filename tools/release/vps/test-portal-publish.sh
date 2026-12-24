#!/bin/bash
# Self-test of portal-publish.sh in a scratch tree (no keys, no server needed): the real publish-store.sh and
# publish-component.sh run against a stand-in for ultar-signd (test-signd.py: real Ed25519 with throw-away
# keys, the service's formats). What is signed is exactly the approved ZIP, anything else ends as a failed
# result, every request leaves the queue; a component is published, kept by a later apps publish and by
# another component, and a forged component ZIP is refused; an upload with one app keeps the others,
# a newer version of one app replaces only that app; the ZIP of a published build is removed, a failed one
# keeps its ZIP, and nothing is removed through a linked build directory.
# Usage: bash tools/release/vps/test-portal-publish.sh      (needs python3 ≥ 3.11 with python3-cryptography)
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
python3 -c 'import tomllib, cryptography' 2>/dev/null || { echo "TEST-PORTAL-PUBLISH: needs python3 >= 3.11 and python3-cryptography"; exit 1; }
mkdir -p "$T"/{queue,builds,results,work,lib,store,web,signkeys}
export ULTAR_PORTAL_QUEUE=$T/queue ULTAR_PORTAL_BUILDS=$T/builds ULTAR_PORTAL_RESULTS=$T/results ULTAR_PORTAL_WORK=$T/work
export ULTAR_PORTAL_LIB=$T/lib ULTAR_PORTAL_GROUP=$(id -gn) ULTAR_PORTAL_LOCK=$T/lock
export ULTAR_STORE_BASE=$T/store ULTAR_STORE_WEB=$T/web ULTAR_STORE_LIVE=$T/web/v1
export ULTAR_SIGN_SOCK=$T/sign.sock ULTAR_SIGND=$T/signd ULTAR_TEST_SIGN_KEYS=$T/signkeys
export ULTAR_UPDATE_PUBLIC=$T/update.pub UUPDATE_SIGN=$T/no-such-program
echo aa >"$T/update.pub"
# the stand-in signer and its "socket" (publish scripts only check that it is one)
printf '#!/bin/sh\nexec python3 -I "%s/test-signd.py" "$@"\n' "$D" >"$T/signd"; chmod 0755 "$T/signd"
python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$T/sign.sock"
cp "$D/publish-store.sh" "$D/publish-component.sh" "$D/component-catalog.py" "$D/publish-update.sh" "$T/lib/"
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
# grep in the whole log (no pipe: `grep -q` ending early made the printing python fail under pipefail)
log_has() { grep -q -- "$2" <<<"$(log_of "$1")"; }
A=00000000-0000-7000-8000-00000000000a; B=00000000-0000-7000-8000-00000000000b; C=00000000-0000-7000-8000-00000000000c
U=00000000-0000-7000-8000-00000000000d; X=00000000-0000-7000-8000-00000000000e
APPS=("apps.tsv=$(printf 'files\t1.0.0\tsystem\tfiles-1.0.0\n')" "files-1.0.0.manifest.toml=id = \"files\"" "files-1.0.0.payload.tar.gz=x" "ultar-catalog.in.toml=$(printf 'format_version = 1\n[[app]]\nid = "files"\ncategory = "system"\nsource = "ultar"\nicon = "files"\npublisher = "KM Code Craft"\npackage = "files-1.0.0.uap"\n[app.name]\nar = "ملفات"\nen = "Files"\n[app.summary]\nar = "م"\nen = "s"\n[app.description]\nar = "و"\nen = "d"\n')")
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
# the published build's ZIP is gone, the failed ones keep theirs (OFFEN-PLAN 2.1b)
[ ! -e "$T/builds/$A/upload.zip" ] || fail "the ZIP of a published build is still there"
for id in $B $C $U $X; do [ -f "$T/builds/$id/upload.zip" ] || fail "the ZIP of failed build $id was removed"; done
[ "$(ok_of $B)" = False ] && log_has $B "not the approved file" || fail "exchanged ZIP: $(log_of $B)"
[ "$(ok_of $C)" = False ] && log_has $C "checksums" || fail "checksum: $(log_of $C)"
[ "$(ok_of $U)" = False ] && log_has $U "no installed signing program" || fail "update without program: $(log_of $U)"
[ "$(ok_of $X)" = False ] && log_has $X "breaks the rules" || fail "path in ZIP: $(log_of $X)"
[ ! -e "$T/evil" ] && [ ! -e "$T/work/evil" ] || fail "a path left the work directory"
[ -z "$(ls -A "$T/queue")" ] || fail "requests left in the queue: $(ls -A "$T/queue")"
[ -z "$(ls -A "$T/work")" ] || fail "work directory not cleaned"
[ "$(ls "$T/store/releases" | wc -l)" = 1 ] || fail "only the approved set may reach the store"
STORE_PUB=$(cat "$T/results/$A/signatures/store-key.ed25519")
python3 -I "$D/test-signd.py" verify-catalog "$T/web/v1/ultar-catalog.toml" "$STORE_PUB" || fail "catalogue signature"
# a build directory that is a link: the published ZIP behind it stays (nothing is removed through a link)
L=00000000-0000-7000-8000-00000000001f; mkdir -p "$T/elsewhere"
shaL=$(build $L "${APPS[@]}"); mv "$T/builds/$L" "$T/elsewhere/$L"; ln -s "$T/elsewhere/$L" "$T/builds/$L"
request $L apps "$shaL"; bash "$D/portal-publish.sh"
[ -f "$T/elsewhere/$L/upload.zip" ] || fail "a ZIP was removed through a linked build directory"
# a second run does nothing (no request, results stay)
bash "$D/portal-publish.sh"; [ "$(ok_of $A)" = True ] || fail "second run"

# --- runtime components (kind "components") ---------------------------------------------------------
# component <request id> <linux|windows> <version> [forge]: a ZIP as pack-upload.sh components makes it;
# forge: the manifest pins another archive digest than the archive has (SHA256SUMS made to fit)
component() {
  local id=$1 kind=$2 ver=$3 forge=${4:-} src cid source word parts stem size sum
  src=$(mktemp -d)
  case "$kind" in
    linux) cid=foreign.linux-programs; source=linux; word=; parts= ;;
    windows) cid=foreign.windows-programs; source=windows; word=windows-; parts=windows ;;
  esac
  stem=foreign.linux-runtime-$ver-${word}amd64
  mkdir -p "$src/area/etc" "$src/payload"
  printf 'version=%s\nsuite=resolute\narch=amd64\ncomponents=%s\n' "$ver" "$parts" >"$src/area/etc/ultar-runtime"
  cp "$src/area/etc/ultar-runtime" "$src/payload/runtime.txt"
  mkdir -p "$src/zip"
  tar -C "$src/area" -cf - . | gzip -n >"$src/zip/$stem.tar.gz"
  tar -C "$src/payload" -cf - . | gzip -n >"$src/zip/component.payload.tar.gz"
  size=$(stat -c %s "$src/zip/$stem.tar.gz"); sum=$(sha256sum "$src/zip/$stem.tar.gz" | cut -d' ' -f1)
  [ -z "$forge" ] || sum=$(printf 'e%.0s' {1..64})
  cat >"$src/zip/component.manifest.toml" <<M
id = "foreign.linux-runtime"
name = "Linux area (test)"
version = "$ver"
arch = "x86_64"
kind = "data"
publisher = "KM Code Craft"
size = $size

[component]
archive = "$stem.tar.gz"
size = $size
sha256 = "$sum"
unpacked = 4096
components = "$parts"
M
  cat >"$src/zip/component.catalog.toml" <<C
# test table
[[component]]
id = "$cid"
category = "$source"
source = "$source"
icon = "package"
publisher = "KM Code Craft"
version = "$ver"
arch = "x86_64"
package = "$stem.uap"
size_download = @SIZE:package@
sha256 = "@SHA256:package@"
archive = "$stem.tar.gz"
size_archive = $size
sha256_archive = "$sum"
size_installed = 4096
provides = []
file_types = []
requires = []
[component.name]
ar = "برامج"
en = "$kind programs"
[component.summary]
ar = "ملخص"
en = "summary"
[component.description]
ar = "وصف"
en = "description"
C
  printf 'kind=components\nchecked=test\n' >"$src/zip/BUILD-INFO.txt"
  (cd "$src/zip" && sha256sum -- * >SHA256SUMS)
  mkdir -p "$T/builds/$id"
  python3 - "$src/zip" "$T/builds/$id/upload.zip" <<'PY2'
import os, sys, zipfile
with zipfile.ZipFile(sys.argv[2], "w") as z:
    for n in sorted(os.listdir(sys.argv[1])):
        z.write(os.path.join(sys.argv[1], n), n, zipfile.ZIP_STORED if n.endswith(".gz") else zipfile.ZIP_DEFLATED)
PY2
  rm -rf "$src"
  request "$id" components "$(sha256sum <"$T/builds/$id/upload.zip" | cut -d' ' -f1)"
}
# components of the live catalogue as "id version package archive" lines
live_components() {
  python3 - "$T/web/v1/ultar-catalog.toml" <<'PY2'
import sys, tomllib
for c in tomllib.load(open(sys.argv[1], "rb")).get("component", []):
    print(c["id"], c["version"], c["package"], c["archive"], c["size_download"], c["sha256"])
PY2
}
apps_of() { python3 -c 'import sys, tomllib; print(len(tomllib.load(open(sys.argv[1], "rb")).get("app", [])))' "$T/web/v1/ultar-catalog.toml"; }
check_live() { # every listed file is in the live set with the pinned size/digest, the catalogue verifies
  local cid ver pkg arc size sum
  python3 -I "$D/test-signd.py" verify-catalog "$T/web/v1/ultar-catalog.toml" "$STORE_PUB" || fail "catalogue signature ($1)"
  python3 -I "$D/component-catalog.py" validate "$T/web/v1/ultar-catalog.toml" || fail "catalogue does not validate ($1)"
  while read -r cid ver pkg arc size sum; do
    [ -f "$T/web/v1/$pkg" ] && [ -f "$T/web/v1/$arc" ] || fail "$1: files of $cid missing"
    [ "$(stat -c %s "$T/web/v1/$pkg")" = "$size" ] && [ "$(sha256sum <"$T/web/v1/$pkg" | cut -d' ' -f1)" = "$sum" ] \
      || fail "$1: $pkg not as pinned"
    python3 -I "$D/test-signd.py" verify-uap "$T/web/v1/$pkg" "$STORE_PUB" || fail "$1: $pkg not signed with the store key"
  done < <(live_components)
}
K1=00000000-0000-7000-8000-0000000000c1; A2=00000000-0000-7000-8000-0000000000a2
K2=00000000-0000-7000-8000-0000000000c2; KF=00000000-0000-7000-8000-0000000000cf
# 7 a component („Linux programs“) joins the published apps
component $K1 linux 26.04.20261201
bash "$D/portal-publish.sh"
[ "$(ok_of $K1)" = True ] || fail "component not published: $(log_of $K1)"
[ ! -e "$T/builds/$K1/upload.zip" ] || fail "the ZIP of a published component is still there"
[ "$(live_components | cut -d' ' -f1-2)" = "foreign.linux-programs 26.04.20261201" ] || fail "component entry: $(live_components)"
[ "$(apps_of)" = 1 ] || fail "the apps went with the component"
check_live "component"
for f in ultar-catalog.toml ultar-catalog.toml.sig store-key.ed25519 component.sha256 foreign.linux-runtime-26.04.20261201-amd64.uap.sig; do
  [ -s "$T/results/$K1/signatures/$f" ] || fail "component signature $f missing"
done
ARC=foreign.linux-runtime-26.04.20261201-amd64.tar.gz
INODE=$(stat -c %i "$T/web/v1/$ARC")
# 8 a later apps publish keeps the component (its files hard-linked, not copied)
request $A2 apps "$(build $A2 "${APPS[@]}")"
bash "$D/portal-publish.sh"
[ "$(ok_of $A2)" = True ] || fail "second apps publish: $(log_of $A2)"
[ "$(live_components | cut -d' ' -f1)" = "foreign.linux-programs" ] || fail "apps publish dropped the component"
[ "$(stat -c %i "$T/web/v1/$ARC")" = "$INODE" ] || fail "the archive was copied, not linked"
check_live "apps after component"
# 9 another component („Windows programs“) keeps the first; 10 a forged ZIP is refused and changes nothing
component $K2 windows 26.04.20261202
component $KF linux 26.04.20261203 forge
bash "$D/portal-publish.sh"
[ "$(ok_of $K2)" = True ] || fail "second component: $(log_of $K2)"
[ "$(live_components | cut -d' ' -f1-2 | sort | tr '\n' ' ')" = "foreign.linux-programs 26.04.20261201 foreign.windows-programs 26.04.20261202 " ] \
  || fail "two components: $(live_components)"
[ "$(apps_of)" = 1 ] || fail "the apps went with the second component"
check_live "two components"
[ "$(ok_of $KF)" = False ] && log_has $KF "archive SHA-256 differs" || fail "forged component: $(log_of $KF)"
[ -f "$T/builds/$KF/upload.zip" ] || fail "the ZIP of the refused component was removed"
# 11 a newer „Linux programs“ replaces the older one (its files leave the new set)
K3=00000000-0000-7000-8000-0000000000c3
component $K3 linux 26.04.20261210
bash "$D/portal-publish.sh"
[ "$(ok_of $K3)" = True ] || fail "newer component: $(log_of $K3)"
[ "$(live_components | cut -d' ' -f1-2 | sort | tr '\n' ' ')" = "foreign.linux-programs 26.04.20261210 foreign.windows-programs 26.04.20261202 " ] \
  || fail "replacing a component: $(live_components)"
[ ! -e "$T/web/v1/$ARC" ] || fail "the replaced archive is still in the set"
check_live "replaced component"
# 12 an upload with one other app adds it and keeps the published one (its .uap hard-linked)
one_app() { # $1 id, $2 version: ONE = the build pairs of a set with this single app
  ONE=("apps.tsv=$(printf '%s\t%s\tsystem\t%s-%s' "$1" "$2" "$1" "$2")" \
    "$1-$2.manifest.toml=id = \"$1\"" "$1-$2.payload.tar.gz=x" \
    "ultar-catalog.in.toml=$(printf 'format_version = 1\n[[app]]\nid = "%s"\ncategory = "system"\nsource = "ultar"\nicon = "files"\npublisher = "KM Code Craft"\npackage = "%s-%s.uap"\n[app.name]\nar = "ا"\nen = "%s"\n[app.summary]\nar = "م"\nen = "s"\n[app.description]\nar = "و"\nen = "d"\n[[app.permissions]]\nid = "files"\n[app.permissions.reason]\nar = "ل"\nen = "r"\n' "$1" "$1" "$2" "$1")")
}
live_apps() { python3 -c 'import sys, tomllib; print(" ".join(sorted(a["id"] + "=" + a["package"] for a in tomllib.load(open(sys.argv[1], "rb")).get("app", []))))' "$T/web/v1/ultar-catalog.toml"; }
FILES_INODE=$(stat -c %i "$T/web/v1/files-1.0.0.uap")
A3=00000000-0000-7000-8000-0000000000a3; A4=00000000-0000-7000-8000-0000000000a4
one_app editor 2.0.0
request $A3 apps "$(build $A3 "${ONE[@]}")"
bash "$D/portal-publish.sh"
[ "$(ok_of $A3)" = True ] || fail "one-app upload: $(log_of $A3)"
[ "$(live_apps)" = "editor=editor-2.0.0.uap files=files-1.0.0.uap" ] || fail "one-app upload: $(live_apps)"
[ "$(stat -c %i "$T/web/v1/files-1.0.0.uap")" = "$FILES_INODE" ] || fail "the kept app was copied or signed again"
log_has $A3 "kept app files-1.0.0.uap" || fail "one-app upload: no kept line"
[ "$(live_components | cut -d' ' -f1 | sort | tr '\n' ' ')" = "foreign.linux-programs foreign.windows-programs " ] || fail "one-app upload dropped a component"
check_live "one-app upload"
# 13 a newer version of one app replaces only that app (its old package leaves the set)
one_app files 1.0.1
request $A4 apps "$(build $A4 "${ONE[@]}")"
bash "$D/portal-publish.sh"
[ "$(ok_of $A4)" = True ] || fail "app update: $(log_of $A4)"
[ "$(live_apps)" = "editor=editor-2.0.0.uap files=files-1.0.1.uap" ] || fail "app update: $(live_apps)"
[ ! -e "$T/web/v1/files-1.0.0.uap" ] || fail "the old package is still in the set"
check_live "app update"
# 14 an app taken out of the store (OFFEN-PLAN 2.16): remove.list of the build, covered by its checksums
A5=00000000-0000-7000-8000-0000000000a5; A6=00000000-0000-7000-8000-0000000000a6
A7=00000000-0000-7000-8000-0000000000a7
one_app editor 2.0.1
# … a list that names an app the set does not hold is refused and changes nothing
request $A6 apps "$(build $A6 "${ONE[@]}" "remove.list=nothing")"
# … a list the checksums do not cover is refused (a ZIP changed by hand after the build)
shaA7=$(build $A7 "${ONE[@]}")
python3 - "$T/builds/$A7/upload.zip" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "a") as z:
    z.writestr("remove.list", "files\n")
PY
request $A7 apps "$(sha256sum <"$T/builds/$A7/upload.zip" | cut -d' ' -f1)"
bash "$D/portal-publish.sh"
[ "$(ok_of $A6)" = False ] && log_has $A6 "nothing is not an app of the current set" || fail "unknown app removed: $(log_of $A6)"
[ "$(ok_of $A7)" = False ] && log_has $A7 "remove.list is not covered" || fail "uncovered list: $(log_of $A7)"
[ "$(live_apps)" = "editor=editor-2.0.0.uap files=files-1.0.1.uap" ] || fail "a refused removal changed the set: $(live_apps)"
# … a list the build covers removes the app, keeps the others and the components
request $A5 apps "$(build $A5 "${ONE[@]}" "remove.list=files")"
bash "$D/portal-publish.sh"
[ "$(ok_of $A5)" = True ] || fail "removal: $(log_of $A5)"
log_has $A5 "removed app files" || fail "removal: no line"
[ "$(live_apps)" = "editor=editor-2.0.1.uap" ] || fail "removal: $(live_apps)"
[ ! -e "$T/web/v1/files-1.0.1.uap" ] || fail "the removed app's package is still in the set"
[ "$(live_components | cut -d' ' -f1 | sort | tr '\n' ' ')" = "foreign.linux-programs foreign.windows-programs " ] || fail "removal dropped a component"
check_live "app removed"
# … a component goes the same way; the Linux area not while a part of it stays; an unknown one is refused
A8=00000000-0000-7000-8000-0000000000a8; A9=00000000-0000-7000-8000-0000000000a9
A10=00000000-0000-7000-8000-0000000000b0
one_app editor 2.0.2
request $A8 apps "$(build $A8 "${ONE[@]}" "remove.list=foreign.linux-programs")"
request $A9 apps "$(build $A9 "${ONE[@]}" "remove.list=foreign.android-apps")"
bash "$D/portal-publish.sh"
[ "$(ok_of $A8)" = False ] && log_has $A8 "is needed by foreign.windows-programs" || fail "the area went: $(log_of $A8)"
[ "$(ok_of $A9)" = False ] && log_has $A9 "foreign.android-apps is not a component" || fail "unknown component: $(log_of $A9)"
[ "$(live_apps)" = "editor=editor-2.0.1.uap" ] || fail "a refused component removal changed the set: $(live_apps)"
gone=$(python3 -I "$D/component-catalog.py" files "$T/web/v1/ultar-catalog.toml" | grep windows | head -1)
[ -n "$gone" ] && [ -f "$T/web/v1/$gone" ] || fail "no file of the component to remove"
request $A10 apps "$(build $A10 "${ONE[@]}" "remove.list=foreign.windows-programs")"
bash "$D/portal-publish.sh"
[ "$(ok_of $A10)" = True ] || fail "component removal: $(log_of $A10)"
log_has $A10 "removed component foreign.windows-programs" || fail "component removal: no line"
[ "$(live_components | cut -d' ' -f1 | sort | tr '\n' ' ')" = "foreign.linux-programs " ] || fail "component removal: $(live_components)"
[ ! -e "$T/web/v1/$gone" ] || fail "the removed component's file is still in the set"
check_live "component removed"
# at most 5 sets are kept, v1's among them
[ "$(ls "$T/store/releases" | wc -l)" = 5 ] || fail "sets kept: $(ls "$T/store/releases" | wc -l)"
[ -z "$(ls -A "$T/queue")" ] && [ -z "$(ls -A "$T/work")" ] || fail "queue or work directory not empty"
echo "TEST-PORTAL-PUBLISH: ALLES OK"
