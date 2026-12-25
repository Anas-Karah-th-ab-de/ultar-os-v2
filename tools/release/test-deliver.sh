#!/usr/bin/env bash
# Test of the GitHub delivery (docs/archiv/integration/delivery.md) without AWS and without GitHub: the real
# kms-signer.sh against a stand-in `aws` (it answers with the throw-away keys of test-signer.sh and checks every
# argument KMS would check), the real ultar-signd (ext:), the real publish scripts through deliver.sh, gh-deliver.py
# against a stand-in GitHub (fake-github.py), and at the end the device code's catalogue check on what a device gets
# through the release references. The system update and the installation media of the delivery are tested by
# sign-chain-staging.sh CHAIN=delivery.
#
#   bash tools/release/test-deliver.sh      (needs cargo, python3 >= 3.11, openssl; ULTAR_TOOLS=<dir> takes the
#                                           programs of `deliver.sh tools` that are built already)
# Checked: three store releases (apps; one app newer and a component; the apps again) – each new set holds only what
# changed, ultar-delivery.json points to the release of every other file, the list of revoked keys travels along;
# the catalogue passes the devices' check with this run's store key and is refused with another; a public
# repository, an existing tag, a non-KMS signer towards github.com, a changed file after the index and a catalogue
# naming a file no release holds are refused; KMS got only online keys with their own algorithm.
set -euo pipefail
cd "$(dirname "$0")/../.."
REPO=$PWD
R=$REPO/tools/release
T=$(mktemp -d)
GH_PIDS=()
cleanup() { for p in "${GH_PIDS[@]}"; do kill "$p" 2>/dev/null || true; done; rm -rf "$T"; }
trap cleanup EXIT
fail() { echo "TEST-DELIVER: FEHLER ($*)"; exit 1; }
ok() { echo "  ok   $*"; }
refused() {
  local what=$1 why=$2; shift 2
  if "$@" >"$T/refused.log" 2>&1; then cat "$T/refused.log"; fail "accepted: $what"; fi
  grep -q -- "$why" "$T/refused.log" || { cat "$T/refused.log"; fail "$what failed for another reason (wanted: $why)"; }
  ok "refused: $what"
}
python3 -c 'import tomllib' 2>/dev/null || fail "python3 >= 3.11 needed"
command -v openssl >/dev/null || fail "openssl missing"

echo "== programs (deliver.sh tools)"
if [ -z "${ULTAR_TOOLS:-}" ]; then bash "$R/deliver.sh" tools "$T/tools"; ULTAR_TOOLS=$T/tools; fi
export ULTAR_TOOLS

echo "== keys of this run, behind kms-signer.sh and a stand-in aws"
export ULTAR_TEST_SIGNER_DIR=$T/signer ULTAR_TEST_SIGNER_LOG=$T/signer.log AWS_LOG=$T/aws.log
for n in store system os update boot-kernel boot-rescue boot-root; do sh "$R/test-signer.sh" keygen "$n" ed25519; done
sh "$R/test-signer.sh" keygen sb-db rsa
mkdir -p "$T/bin"
ln -s "$R/fake-aws.sh" "$T/bin/aws"
export PATH=$T/bin:$PATH ULTAR_SIGNER=$R/kms-signer.sh
refused "a root key through kms-signer.sh" "online keys only" sh -c "echo x | '$R/kms-signer.sh' sign boot-root"
refused "a 33-byte digest" "digest of 33 bytes" sh -c "head -c 33 /dev/zero | '$R/kms-signer.sh' sign-digest sb-db"
pub() { "$ULTAR_SIGNER" public "$1" | sed 's/^302a300506032b6570032100//'; }
# secret-signer.sh (the workflow's default: the keys as the environment's secrets) on the same key files
SS=$R/secret-signer.sh
refused "a root key through secret-signer.sh" "online keys only" sh -c "echo x | ULTAR_KEY_DIR='$ULTAR_TEST_SIGNER_DIR' '$SS' sign boot-root"
refused "secret-signer.sh: a message to the RSA key" "digests only" sh -c "echo x | ULTAR_KEY_DIR='$ULTAR_TEST_SIGNER_DIR' '$SS' sign sb-db"
refused "secret-signer.sh: a 33-byte digest" "digest of 33 bytes" sh -c "head -c 33 /dev/zero | ULTAR_KEY_DIR='$ULTAR_TEST_SIGNER_DIR' '$SS' sign-digest sb-db"
refused "secret-signer.sh without its key" "no key store" sh -c "echo x | ULTAR_KEY_DIR='$T/none' '$SS' sign store"
[ "$(ULTAR_KEY_DIR=$ULTAR_TEST_SIGNER_DIR "$SS" public store)" = "$("$ULTAR_SIGNER" public store)" ] || fail "secret-signer.sh public key"
printf 'ultar' >"$T/msg"
ULTAR_KEY_DIR=$ULTAR_TEST_SIGNER_DIR "$SS" sign store <"$T/msg" >"$T/msg.sig"
openssl pkey -in "$ULTAR_TEST_SIGNER_DIR/store.pem" -pubout -out "$T/store.pub"
openssl pkeyutl -verify -pubin -inkey "$T/store.pub" -rawin -in "$T/msg" -sigfile "$T/msg.sig" >/dev/null \
  || fail "secret-signer.sh signature does not verify"
ok "secret-signer.sh: same public key as through KMS, signature verifies, roots and wrong uses refused"
# the device anchors of this run (in place of rootfs/etc/ultar)
TRUST=$T/trust; mkdir -p "$TRUST/trusted-keys/system" "$TRUST/update-keys"
pub store >"$TRUST/trusted-keys/km-code-craft.ed25519"; pub system >"$TRUST/trusted-keys/system/km-code-craft.ed25519"
pub update >"$TRUST/update-keys/km-code-craft.ed25519"
export ULTAR_TRUST=$TRUST ULTAR_KEYS=$T/keys
mkdir -p "$ULTAR_KEYS"
"$ULTAR_TOOLS/ultar-signd" ssh-signers ext: >"$ULTAR_KEYS/ultar-allowed-signers" || fail "the os key"
# what the build job hands over besides the upload: what was asked for, the SBOM, the source package
export ULTAR_BEILAGEN=$T/beilagen; mkdir -p "$ULTAR_BEILAGEN"
printf '{"kind": "apps", "channel": "beta", "commit": "%s", "run": "1"}\n' "${GITHUB_SHA:-$(git rev-parse HEAD)}" >"$ULTAR_BEILAGEN/ultar-build.json"
printf '{"bomFormat": "CycloneDX"}\n' >"$ULTAR_BEILAGEN/ultar-sbom.cdx.json"; printf 'q' >"$ULTAR_BEILAGEN/ultar-quellen.tar"
ok "store $(pub store | cut -c1-16)…, system, os, update, start subkeys, sb-db (RSA) – through kms-signer.sh"

echo "== stand-in GitHub"
gh_start() { # <dir> <variable for the port> [--public]
  local dir=$1 var=$2; shift 2
  rm -f "$dir.port"
  ULTAR_RELEASE_REPO=owner/ultar-lieferung python3 -I "$R/fake-github.py" "$dir" "$dir.port" "$@" >"$dir.log" 2>&1 </dev/null &
  GH_PIDS+=($!)
  for _ in $(seq 50); do [ -s "$dir.port" ] && break; sleep 0.1; done
  [ -s "$dir.port" ] || fail "fake-github.py did not start"
  printf -v "$var" '%s' "$(cat "$dir.port")"
}
gh_start "$T/gh" PORT
export GITHUB_API_URL=http://127.0.0.1:$PORT ULTAR_RELEASE_REPO=owner/ultar-lieferung ULTAR_RELEASE_TOKEN=test-token
GHD=(python3 -I "$R/gh-deliver.py")

# --- builds (as pack-upload.sh makes them) ---------------------------------------------------------
zipdir() { (cd "$1" && sha256sum -- * >SHA256SUMS) && python3 - "$1" "$2" <<'PY'
import os, sys, zipfile
with zipfile.ZipFile(sys.argv[2], "w") as z:
    for n in sorted(os.listdir(sys.argv[1])):
        z.write(os.path.join(sys.argv[1], n), n)
PY
}
app_table() { # <id> <version>
  printf '\n[[app]]\nid = "%s"\ncategory = "system"\nsource = "ultar"\nicon = "%s"\npublisher = "KM Code Craft"\npackage = "%s-%s.uap"\n[app.name]\nar = "ت"\nen = "%s"\n[app.summary]\nar = "م"\nen = "s"\n[app.description]\nar = "و"\nen = "d"\n' \
    "$1" "$1" "$1" "$2" "$1"
}
# paket_sbom <id> <version> <stem> <file>: the SBOM of one store package as tools/ci/paket_sbom.py writes it, in what the build
# job hands over; the ones of the build before are gone
paket_sbom() {
  printf '{"bomFormat": "CycloneDX", "metadata": {"component": {"name": "%s", "version": "%s", "hashes": [{"alg": "SHA-256", "content": "%s"}], "properties": [{"name": "ultar:paket", "value": "%s.uap"}, {"name": "ultar:geprueft", "value": "%s"}]}}, "components": []}\n' \
    "$1" "$2" "$(sha256sum "$4" | cut -d' ' -f1)" "$3" "$(basename "$4")" >"$ULTAR_BEILAGEN/paket--$3.cdx.json"
}
apps_zip() { # <out.zip> <id>:<version>…
  local out=$1 d; shift; d=$(mktemp -d "$T/apps-XXXX"); rm -f "$ULTAR_BEILAGEN"/paket--*
  printf 'format_version = 1\n' >"$d/ultar-catalog.in.toml"
  : >"$d/apps.tsv"
  for a in "$@"; do
    local id=${a%%:*} ver=${a#*:}
    printf '%s\t%s\tsystem\t%s-%s\n' "$id" "$ver" "$id" "$ver" >>"$d/apps.tsv"
    printf 'id = "%s"\nversion = "%s"\n' "$id" "$ver" >"$d/$id-$ver.manifest.toml"
    head -c 2000 /dev/urandom | gzip -n >"$d/$id-$ver.payload.tar.gz"
    app_table "$id" "$ver" >>"$d/ultar-catalog.in.toml"
    paket_sbom "$id" "$ver" "$id-$ver" "$d/$id-$ver.payload.tar.gz"
  done
  printf 'kind=apps\nchecked=test\n' >"$d/BUILD-INFO.txt"
  zipdir "$d" "$out"
}
component_zip() { # <out.zip> <version>
  local out=$1 ver=$2 d size sum stem; d=$(mktemp -d "$T/comp-XXXX"); stem=foreign.linux-runtime-$ver-amd64
  rm -f "$ULTAR_BEILAGEN"/paket--*
  mkdir -p "$d/area/etc" "$d/payload" "$d/zip"
  printf 'version=%s\nsuite=resolute\narch=amd64\ncomponents=\n' "$ver" >"$d/area/etc/ultar-runtime"
  cp "$d/area/etc/ultar-runtime" "$d/payload/runtime.txt"
  tar -C "$d/area" -cf - . | gzip -n >"$d/zip/$stem.tar.gz"
  paket_sbom foreign.linux-runtime "$ver" "$stem" "$d/zip/$stem.tar.gz"
  tar -C "$d/payload" -cf - . | gzip -n >"$d/zip/component.payload.tar.gz"
  size=$(stat -c %s "$d/zip/$stem.tar.gz"); sum=$(sha256sum "$d/zip/$stem.tar.gz" | cut -d' ' -f1)
  printf 'id = "foreign.linux-runtime"\nname = "Linux area (test)"\nversion = "%s"\narch = "x86_64"\nkind = "data"\npublisher = "KM Code Craft"\nsize = %s\n\n[component]\narchive = "%s.tar.gz"\nsize = %s\nsha256 = "%s"\nunpacked = 4096\ncomponents = ""\n' \
    "$ver" "$size" "$stem" "$size" "$sum" >"$d/zip/component.manifest.toml"
  cat >"$d/zip/component.catalog.toml" <<C
[[component]]
id = "foreign.linux-programs"
category = "linux"
source = "linux"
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
en = "Linux programs"
[component.summary]
ar = "ملخص"
en = "summary"
[component.description]
ar = "وصف"
en = "description"
C
  printf 'kind=components\nchecked=test\n' >"$d/zip/BUILD-INFO.txt"
  zipdir "$d/zip" "$out"
}
idx() { python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(eval(sys.argv[2], {"d": d}))' "$@"; }
# deliver_store <kind> <zip> <name>: current release -> deliver.sh -> publish; prints nothing, leaves $T/<name>
deliver_store() {
  local kind=$1 zip=$2 name=$3
  rm -rf "$T/current"; mkdir -p "$T/current"
  "${GHD[@]}" current "$T/current" >"$T/current.tag"
  ULTAR_STORE_CURRENT=$T/current bash "$R/deliver.sh" "$kind" "$zip" "$T/$name" >"$T/$name.log" 2>&1 \
    || { cat "$T/$name.log"; fail "deliver.sh $kind ($name)"; }
  "${GHD[@]}" publish "$T/$name" >>"$T/$name.log" 2>&1 || { cat "$T/$name.log"; fail "publish ($name)"; }
}

echo "== store release 1: two apps, a list of revoked keys"
apps_zip "$T/a1.zip" files:1.0.0 editor:1.0.0
printf 'ultar-revoked 1\nserial=1\n' >"$T/revoked.list"
ULTAR_REVOKED_LIST=$T/revoked.list deliver_store apps "$T/a1.zip" s1
[ -z "$(cat "$T/current.tag")" ] || fail "a current store release before the first"
TAG1=$(idx "$T/s1/ultar-delivery.json" 'd["tag"]')
for f in files-1.0.0.uap editor-1.0.0.uap ultar-catalog.toml ultar-catalog.toml.sig ultar-revoked.list ultar-revoked.list.sig \
  keys/km-code-craft.ed25519; do
  [ "$(idx "$T/s1/ultar-delivery.json" "'release' in d['files']['$f']")" = False ] || fail "release 1: $f"
done
ok "$TAG1: $(ls "$T/s1" | wc -l) files, all its own"
sleep 1

echo "== store release 2: one app newer (files 1.1.0), the other stays in release 1"
apps_zip "$T/a2.zip" files:1.1.0
deliver_store apps "$T/a2.zip" s2
[ "$(cat "$T/current.tag")" = "$TAG1" ] || fail "current release before 2: $(cat "$T/current.tag")"
[ "$(idx "$T/s2/ultar-delivery.json" 'd["files"]["editor-1.0.0.uap"]["release"]')" = "$TAG1" ] || fail "editor not referred to release 1"
[ "$(idx "$T/s2/ultar-delivery.json" 'd["files"]["ultar-revoked.list.sig"]["release"]')" = "$TAG1" ] || fail "revoked list not carried"
[ ! -e "$T/s2/editor-1.0.0.uap" ] && [ -e "$T/s2/files-1.1.0.uap" ] || fail "release 2 holds the wrong files"
[ "$(idx "$T/s2/ultar-delivery.json" '"files-1.0.0.uap" in d["files"]')" = False ] || fail "the old files package stayed"
TAG2=$(idx "$T/s2/ultar-delivery.json" 'd["tag"]')
ok "$TAG2: files-1.1.0 new, editor-1.0.0 and the revoked list from $TAG1"
sleep 1

echo "== store release 3: a runtime component (publish-component.sh)"
component_zip "$T/c1.zip" 1.0.0
deliver_store components "$T/c1.zip" s3
TAG3=$(idx "$T/s3/ultar-delivery.json" 'd["tag"]')
[ "$(idx "$T/s3/ultar-delivery.json" 'd["files"]["editor-1.0.0.uap"]["release"]')" = "$TAG1" ] || fail "release 3: editor"
[ "$(idx "$T/s3/ultar-delivery.json" 'd["files"]["files-1.1.0.uap"]["release"]')" = "$TAG2" ] || fail "release 3: files"
[ -e "$T/s3/foreign.linux-runtime-1.0.0-amd64.tar.gz" ] && [ -e "$T/s3/foreign.linux-runtime-1.0.0-amd64.uap" ] \
  || fail "release 3: the component"
ok "$TAG3: the component, the apps from $TAG2 and $TAG1"
sleep 1

echo "== store release 4: the apps again – the component stays in release 3"
apps_zip "$T/a3.zip" editor:1.1.0
deliver_store apps "$T/a3.zip" s4
TAG4=$(idx "$T/s4/ultar-delivery.json" 'd["tag"]')
[ "$(idx "$T/s4/ultar-delivery.json" 'd["files"]["foreign.linux-runtime-1.0.0-amd64.tar.gz"]["release"]')" = "$TAG3" ] \
  || fail "release 4: the component's archive"
ok "$TAG4"

echo "== what a device gets: every file of the newest index through its release, checked with the device code"
mkdir -p "$T/device/keys"
python3 - "$T/device" <<'PY' || fail "fetching the newest store release"
import json, os, sys, urllib.request
api, repo, tok = os.environ["GITHUB_API_URL"], os.environ["ULTAR_RELEASE_REPO"], os.environ["ULTAR_RELEASE_TOKEN"]
H = {"Authorization": "Bearer " + tok}
class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a): return None
op = urllib.request.build_opener(NoRedirect)
def get(url, headers=H):
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers)).read()
rels = json.loads(get(f"{api}/repos/{repo}/releases?per_page=100&page=1"))
store = max((r for r in rels if r["tag_name"].startswith("store-") and not r["draft"]), key=lambda r: r["tag_name"])
by_tag = {r["tag_name"]: {a["name"]: a["id"] for a in r["assets"]} for r in rels}
def asset(tag, name):
    try:
        op.open(urllib.request.Request(f"{api}/repos/{repo}/releases/assets/{by_tag[tag][name]}",
                                       headers={**H, "Accept": "application/octet-stream"}))
    except urllib.error.HTTPError as e:
        return get(e.headers["Location"], {})
    raise SystemExit("no redirect")
index = json.loads(asset(store["tag_name"], "ultar-delivery.json"))
import hashlib
for path, e in index["files"].items():
    data = asset(e.get("release", store["tag_name"]), e["asset"])
    assert len(data) == e["size"] and hashlib.sha256(data).hexdigest() == e["sha256"], path
    os.makedirs(os.path.dirname(os.path.join(sys.argv[1], path)), exist_ok=True)
    open(os.path.join(sys.argv[1], path), "wb").write(data)
print("fetched", len(index["files"]), "files of", store["tag_name"])
PY
"$ULTAR_TOOLS/catalog-check" "$T/device/ultar-catalog.toml" "$TRUST/trusted-keys" >"$T/device.log" 2>&1 \
  || { cat "$T/device.log"; fail "the device code refuses the delivered catalogue"; }
python3 - "$T/device" <<'PY' || fail "a catalogue pin does not match the delivered file"
import hashlib, os, sys, tomllib
d = sys.argv[1]; cat = tomllib.load(open(os.path.join(d, "ultar-catalog.toml"), "rb"))
for a in cat["app"]:
    p = os.path.join(d, a["package"]); assert os.path.isfile(p), a["package"]
for c in cat.get("component", []):
    for f, s, h in ((c["package"], c["size_download"], c["sha256"]), (c["archive"], c["size_archive"], c["sha256_archive"])):
        data = open(os.path.join(d, f), "rb").read()
        assert len(data) == s and hashlib.sha256(data).hexdigest() == h, f
PY
ok "$(ls "$T/device" | wc -l) files: catalogue signature with this run's store key, every pin"
refused "the catalogue against another store key" "" \
  "$ULTAR_TOOLS/catalog-check" "$T/device/ultar-catalog.toml" "$REPO/rootfs/etc/ultar/trusted-keys"

echo "== evidence: provenance and SBOM, checked with the recipient's tool"
PRUEF=(python3 -I "$R/pruefe-lieferung.py") SIGNERS=$ULTAR_KEYS/ultar-allowed-signers
FP=$(ssh-keygen -lf <(cut -d' ' -f3- "$SIGNERS") | cut -d' ' -f2)
"${PRUEF[@]}" "$T/s4" --signierer "$SIGNERS" --fingerabdruck "$FP" >"$T/pruef.log" || { cat "$T/pruef.log"; fail "pruefe-lieferung.py"; }
grep -q '^LIEFERUNG: ALLES OK' "$T/pruef.log" || fail "pruefe-lieferung.py without its verdict"
for f in provenance.json provenance.json.sig sbom.cdx.json sbom.cdx.json.sig quellen.tar; do
  [ "$(idx "$T/s4/ultar-delivery.json" "'release' in d['files']['nachweise/ultar-$f']")" = False ] || fail "evidence $f of release 4 is not its own"
done
ok "release 4: provenance, SBOM and source package, signed with the release key"
for p in "editor-1.1.0.uap False" "files-1.1.0.uap True" "foreign.linux-runtime-1.0.0-amd64.uap True"; do
  read -r u alt <<<"$p"
  for f in cdx.json cdx.json.sig provenance.json provenance.json.sig; do
    [ "$(idx "$T/s4/ultar-delivery.json" "'release' in d['files']['nachweise/${u%.uap}.$f']")" = "$alt" ] || fail "release 4: evidence $f of $u"
  done
done
[ "$(idx "$T/s4/ultar-delivery.json" "[k for k in d['files'] if k.startswith(('nachweise/files-1.0', 'nachweise/editor-1.0'))]")" = "[]" ] \
  || fail "the evidence of a package that left the store stayed"
ok "every package keeps its own SBOM and provenance as long as it is in the store"

echo "== one package alone, with nothing but its own evidence (from the release it came with)"
allein() { rm -rf "$T/p"; mkdir -p "$T/p"; cp "$1/$2.uap" "$1/nachweise--$2".* "$T/p/"; [ ! -f "$1/$2.tar.gz" ] || cp "$1/$2.tar.gz" "$T/p/"; }
C=foreign.linux-runtime-1.0.0-amd64
allein "$T/s1" editor-1.0.0; "${PRUEF[@]}" "$T/p/editor-1.0.0.uap" --signierer "$SIGNERS" --fingerabdruck "$FP" >"$T/pruef.log" \
  && grep -q '^Paket editor 1.0.0, ' "$T/pruef.log" || { cat "$T/pruef.log"; fail "an app alone"; }
allein "$T/s3" "$C"; "${PRUEF[@]}" "$T/p/$C.uap" --signierer "$SIGNERS" >"$T/pruef.log" || { cat "$T/pruef.log"; fail "an area alone"; }
ok "an app and an area"
printf x >>"$T/p/$C.tar.gz"; refused "alone: a changed area" "$C.tar.gz: veraendert" "${PRUEF[@]}" "$T/p/$C.uap" --signierer "$SIGNERS"
allein "$T/s1" editor-1.0.0; printf x >>"$T/p/editor-1.0.0.uap"
refused "alone: a changed package" "editor-1.0.0.uap: veraendert" "${PRUEF[@]}" "$T/p/editor-1.0.0.uap" --signierer "$SIGNERS"
allein "$T/s1" editor-1.0.0; rm "$T/p/nachweise--editor-1.0.0.cdx.json.sig"
refused "alone: an SBOM without signature" "keine Unterschrift" "${PRUEF[@]}" "$T/p/editor-1.0.0.uap" --signierer "$SIGNERS"
allein "$T/s1" editor-1.0.0; for e in json json.sig; do cp "$T/s1/nachweise--files-1.0.0.provenance.$e" "$T/p/nachweise--editor-1.0.0.provenance.$e"; done
refused "alone: the provenance of another package" "nicht die von editor" "${PRUEF[@]}" "$T/p/editor-1.0.0.uap" --signierer "$SIGNERS"
fall() { rm -rf "$T/e"; cp -r "$T/s4" "$T/e"; }   # a copy to spoil
PROV=nachweise--ultar-provenance.json BOM=nachweise--ultar-sbom.cdx.json
fall; printf x >>"$T/e/editor-1.1.0.uap"; refused "evidence: a changed package" "editor-1.1.0.uap: veraendert" "${PRUEF[@]}" "$T/e" --signierer "$SIGNERS"
fall; sed -i 's/CycloneDX/Cyclone_X/' "$T/e/$BOM"; refused "evidence: a changed SBOM" "$BOM: veraendert" "${PRUEF[@]}" "$T/e" --signierer "$SIGNERS"
fall; sed -i 's/"channel": "beta"/"channel": "lts"/' "$T/e/$PROV"; refused "evidence: a changed provenance" "Unterschrift gilt nicht" "${PRUEF[@]}" "$T/e" --signierer "$SIGNERS"
fall; rm "$T/e/$PROV.sig"; refused "evidence: a provenance without signature" "keine Unterschrift" "${PRUEF[@]}" "$T/e" --signierer "$SIGNERS"
fall; printf x >"$T/e/mehr.uap"; refused "evidence: an added file" "gehoert nicht zur Lieferung" "${PRUEF[@]}" "$T/e" --signierer "$SIGNERS"
fall; rm "$T/e/editor-1.1.0.uap"; refused "evidence: a missing file" "fehlt: editor" "${PRUEF[@]}" "$T/e" --signierer "$SIGNERS"
"${PRUEF[@]}" "$T/e" --signierer "$SIGNERS" --teil >/dev/null || fail "--teil with a missing file"
fall; cp "$T/s2/$PROV" "$T/s2/$PROV.sig" "$T/e/"; refused "evidence: the provenance of another delivery" "LIEFERUNG: FEHLER" "${PRUEF[@]}" "$T/e" --signierer "$SIGNERS"
refused "evidence: another release key" "Unterschrift gilt nicht" "${PRUEF[@]}" "$T/s4" --signierer "$REPO/tools/release/keys/ultar-allowed-signers"
refused "evidence: another fingerprint" "Fingerabdruck" "${PRUEF[@]}" "$T/s4" --signierer "$SIGNERS" --fingerabdruck SHA256:x
refused "evidence: another commit" "erwartet" "${PRUEF[@]}" "$T/s4" --signierer "$SIGNERS" --commit 0000
mkdir -p "$T/ohne"; cp "$ULTAR_BEILAGEN/ultar-build.json" "$T/ohne/"
apps_zip "$T/a5.zip" files:1.3.0
refused "a delivery without SBOM" "ultar-sbom.cdx.json missing" env ULTAR_BEILAGEN="$T/ohne" ULTAR_STORE_CURRENT= bash "$R/deliver.sh" apps "$T/a5.zip" "$T/x6"
cp "$ULTAR_BEILAGEN/ultar-sbom.cdx.json" "$T/ohne/"
refused "a package without its SBOM" "no SBOM of its own" env ULTAR_BEILAGEN="$T/ohne" ULTAR_STORE_CURRENT= bash "$R/deliver.sh" apps "$T/a5.zip" "$T/x8"
cp "$ULTAR_BEILAGEN"/paket--* "$T/ohne/"; sed -i 's/"content": "[0-9a-f]*"/"content": "00"/' "$T/ohne"/paket--*
refused "an SBOM made from other files" "was made from other files" env ULTAR_BEILAGEN="$T/ohne" ULTAR_STORE_CURRENT= bash "$R/deliver.sh" apps "$T/a5.zip" "$T/x9"
rm "$T/ohne"/paket--*
sed 's/"commit": "[0-9a-f]*"/"commit": "0000"/' "$ULTAR_BEILAGEN/ultar-build.json" >"$T/ohne/ultar-build.json"; cp "$ULTAR_BEILAGEN/ultar-sbom.cdx.json" "$T/ohne/"
refused "a build of another commit" "the build is of commit" env ULTAR_BEILAGEN="$T/ohne" ULTAR_STORE_CURRENT= bash "$R/deliver.sh" apps "$T/a5.zip" "$T/x7"

echo "== a model pack: fetched from a stand-in Hugging Face, cut, signed, published with its parts (OFFEN-PLAN 5.14d)"
pub store >"$ULTAR_KEYS/store.ed25519"
mkdir -p "$T/hf/wer/hoeren" "$T/modell-in"; head -c 3000000 /dev/urandom >"$T/hf/wer/hoeren/ggml-tiny.bin"
python3 -I "$R/fake-huggingface.py" "$T/hf" "$T/hf.port" --licence mit --break 700000 >"$T/hf.log" 2>&1 </dev/null &
GH_PIDS+=($!)
for _ in $(seq 50); do [ -s "$T/hf.port" ] && break; sleep 0.1; done
printf 'id = "mini"\ntier = "extra"\nversion = "1"\nram_mb = 10\n[name]\nar = "m"\nen = "m"\nde = "m"\n[[datei]]\nrole = "stt"\nrepo = "wer/hoeren"\npath = "ggml-tiny.bin"\nlicence = "MIT"\n' >"$T/mini.quelle.toml"
HOLEN=(env "ULTAR_MODELLQUELLE=http://127.0.0.1:$(cat "$T/hf.port")" "ULTAR_MODELPACK=$ULTAR_TOOLS/ultar-modelpack" ULTAR_MODELL_PAUSE=0
  python3 -I "$R/modell-holen.py")
"${HOLEN[@]}" festlegen "$T/mini.quelle.toml" >/dev/null && "${HOLEN[@]}" holen "$T/mini.quelle.toml" "$T/hf-arbeit" "$T/modell-in" >/dev/null \
  || fail "modell-holen.py"
printf '{"kind": "models", "model": "mini", "commit": "%s", "run": "1"}\n' "${GITHUB_SHA:-$(git rev-parse HEAD)}" >"$T/modell-in/ultar-build.json"
liefere_modell() { ULTAR_BEILAGEN=$T/modell-in bash "$R/deliver.sh" models "$T/modell-in/mini.modelpack.toml" "$1"; }
liefere_modell "$T/mod" >"$T/mod.log" 2>&1 && "${GHD[@]}" publish "$T/mod" >>"$T/mod.log" 2>&1 || { cat "$T/mod.log"; fail "deliver.sh models"; }
TEIL=$(sha256sum "$T/hf/wer/hoeren/ggml-tiny.bin" | cut -d' ' -f1)
[ "$(idx "$T/mod/ultar-delivery.json" "[d['tag'], d['models']['complete'], d['files']['ultar-models/$TEIL']['size']]")" = "['models-mini-1', True, 3000000]" ] \
  || fail "the index of the model pack"
ok "models-mini-1: manifest signed with the store key, its part in the release, evidence checked"
printf x >>"$T/modell-in/$TEIL"
refused "a model pack with a changed part" "has other bytes" liefere_modell "$T/mod2"

echo "== refusals"
apps_zip "$T/a4.zip" files:1.2.0
mkdir -p "$T/other-trust/trusted-keys"; openssl rand -hex 32 >"$T/other-trust/trusted-keys/km-code-craft.ed25519"
refused "a set the devices' store key does not verify" "does not pass the devices' check" \
  env ULTAR_TRUST="$T/other-trust" ULTAR_STORE_CURRENT= bash "$R/deliver.sh" apps "$T/a4.zip" "$T/x1"
refused "publishing a release twice" "exists already" "${GHD[@]}" publish "$T/s4"
cp -r "$T/s2" "$T/s2b"; python3 - "$T/s2b/ultar-delivery.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1])); d["tag"] = "store-29991231-000000"; json.dump(d, open(sys.argv[1], "w"))
PY
printf 'x' >>"$T/s2b/files-1.1.0.uap"
refused "a file changed after the index" "changed after the index" "${GHD[@]}" publish "$T/s2b"
refused "the test signer towards github.com" "is signed only through tools/release/" \
  env GITHUB_API_URL=https://api.github.com ULTAR_SIGNER="$R/test-signer.sh" "${GHD[@]}" publish "$T/s2b"
gh_start "$T/gh-public" PUB --public
refused "a public repository" "is not private" env GITHUB_API_URL="http://127.0.0.1:$PUB" "${GHD[@]}" current "$T/x2"
refused "a wrong token" "HTTP 401" env ULTAR_RELEASE_TOKEN=wrong "${GHD[@]}" current "$T/x3"
mkdir -p "$T/set-x"; cp "$T/s2/ultar-catalog.toml" "$T/s2/ultar-catalog.toml.sig" "$T/set-x/"
refused "a catalogue naming a file no release holds" "neither this set nor the previous" \
  "${GHD[@]}" index store "$T/set-x" "$T/x4" --catalog-tool "$R/vps/component-catalog.py"
mkdir -p "$T/x5"; python3 -c 'import sys,zipfile; z=zipfile.ZipFile(sys.argv[1],"w"); z.writestr("../evil","x"); z.close()' "$T/evil.zip"
refused "a path in the upload" "zip: name" "${GHD[@]}" unpack "$T/evil.zip" "$T/x5"

echo "== which keys KMS was asked for"
grep -q 'sign --key-id alias/ultar-store' "$T/aws.log" || fail "the store key was never used"
if grep -E 'alias/ultar-(boot-root|sb-pk|sb-kek)' "$T/aws.log"; then fail "a root key reached KMS"; fi
if grep -vE '^kms (get-public-key|sign) --key-id alias/ultar-(store|system|os|update|boot-kernel|boot-rescue|sb-db) ' "$T/aws.log"; then
  fail "another KMS call"
fi
ok "$(wc -l <"$T/aws.log") KMS calls, online keys only"
echo "TEST-DELIVER: ALLES OK (4 store releases through kms-signer.sh and the stand-in GitHub, device check, refusals)"
