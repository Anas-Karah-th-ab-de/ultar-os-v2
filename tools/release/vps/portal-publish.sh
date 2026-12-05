#!/bin/bash
# Release server: signs and publishes the builds an administrator approved in the portal
# (https://code-craft.tech/portal → Ultar OS; repository codecraft-platform, crates/server/src/routes/ultar.rs).
#
# The portal runs as the unprivileged user `codecraft` and has no access to any key or to the signing socket.
# After an approval it writes a request  <queue>/<id>.json  next to the upload  <builds>/<id>/upload.zip.
# This script (root, started by ultar-portal-publish.path whenever a request appears) treats everything the
# portal wrote as untrusted:
#   * the request names an id, a kind and the SHA-256 of the ZIP the administrator approved – and may carry
#     the uploader's words in three languages (`news`), which only ever become text in the catalogue;
#   * the ZIP must have exactly that SHA-256; it is unpacked here, into root's own work directory, with the same
#     rules the portal checked (flat names, regular files only, bounded) – the portal's unpacked copy is not used;
#   * SHA256SUMS inside must match; nothing from the ZIP is ever executed (system updates are signed with the
#     program installed here, UUPDATE_SIGN);
#   * then the usual publish scripts run: publish-store.sh (store packages + catalogue through ultar-signd),
#     publish-component.sh (one runtime component: its small .uap and the catalogue through ultar-signd, the
#     archive next to them) or publish-update.sh (system update).
# Result for the portal (root-owned, the portal only reads):  <results>/<id>/result.json  and  signatures/.
# After a published build (ok=true) its <builds>/<id>/upload.zip is removed; a failed one keeps it.
set -uo pipefail
QUEUE=${ULTAR_PORTAL_QUEUE:-/var/lib/codecraft/ultar/queue}
BUILDS=${ULTAR_PORTAL_BUILDS:-/var/lib/codecraft/ultar/builds}
RESULTS=${ULTAR_PORTAL_RESULTS:-/var/lib/ultar-portal/results}
WORK=${ULTAR_PORTAL_WORK:-/var/lib/ultar-portal/work}
LIB=${ULTAR_PORTAL_LIB:-/usr/local/lib/ultar-sign/portal}
GROUP=${ULTAR_PORTAL_GROUP:-codecraft}
STORE_LIVE=${ULTAR_STORE_LIVE:-/opt/ultar/web/store/v1}
UPDATE_PUBLIC=${ULTAR_UPDATE_PUBLIC:-/var/lib/ultar-sign/update/km-code-craft.ed25519}
export UUPDATE_SIGN=${UUPDATE_SIGN:-/usr/local/lib/ultar-sign/uupdate-sign}
# the verity area of system.ext4 is signed with these (publish-update.sh → sign-verity.sh image, OFFEN-PLAN 7.3)
export UVERITY_SIGN=${UVERITY_SIGN:-/usr/local/lib/ultar-sign/uverity-sign}
export UVERITY_MK=${UVERITY_MK:-/usr/local/lib/ultar-sign/uverity-mk}
MAX_ZIP=$((2 * 1024 * 1024 * 1024 + 1024 * 1024))
umask 027
exec 9>"${ULTAR_PORTAL_LOCK:-/run/ultar-portal-publish.lock}"
flock -n 9 || exit 0

# Unpacks the approved ZIP flat into $2 and prints nothing; any rule broken ends with a reason.
unpack() {
  python3 - "$1" "$2" <<'PY'
import os, re, stat, sys, zipfile
src, dest = sys.argv[1], sys.argv[2]
NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,149}$")
LIMIT, left = 400, 6 << 30
with zipfile.ZipFile(src) as z:
    infos = [i for i in z.infolist() if not i.filename.endswith("/")]
    if not infos or len(infos) > LIMIT:
        sys.exit("zip: entry count")
    first = infos[0].filename.split("/")[0] + "/"
    prefix = first if all(i.filename.startswith(first) for i in infos) else ""
    seen = set()
    for i in infos:
        name = i.filename[len(prefix):]
        if not NAME.match(name) or ".." in name or name in seen:
            sys.exit("zip: name " + repr(i.filename))
        if stat.S_ISLNK(i.external_attr >> 16):
            sys.exit("zip: link " + name)
        seen.add(name)
        with z.open(i) as r, open(os.path.join(dest, name), "xb") as w:
            while True:
                chunk = r.read(1 << 20)
                if not chunk:
                    break
                left -= len(chunk)
                if left < 0:
                    sys.exit("zip: too large")
                w.write(chunk)
PY
}

# Writes result.json ($1 = true|false) from the log and the files in signatures/.
finish() {
  local ok=$1 res=$2
  python3 - "$ok" "$res" <<'PY'
import datetime, json, os, sys
ok, res = sys.argv[1] == "true", sys.argv[2]
log = open(os.path.join(res, "log.txt"), errors="replace").read()[-20000:]
sigs = sorted(os.listdir(os.path.join(res, "signatures")))
out = {"ok": ok, "log": log, "signatures": sigs if ok else [],
       "finished_at": datetime.datetime.now(datetime.timezone.utc).isoformat()}
tmp = os.path.join(res, ".result.tmp")
with open(tmp, "w") as f:
    json.dump(out, f)
os.replace(tmp, os.path.join(res, "result.json"))
PY
  chgrp -R "$GROUP" "$res" 2>/dev/null || true
  find "$res" -type d -exec chmod 0750 {} +; find "$res" -type f -exec chmod 0640 {} +
}

# What the uploader wrote, in three languages (the portal translates it), becomes the catalogue's
# [news]: the Store shows it with the updates. Only when Arabic and English are there (the catalogue's
# required languages) and the build brought none itself; text only, bounded, written as TOML strings.
add_news() {
  python3 - "$1" "$2" <<'PY'
import json, sys
req, cat = sys.argv[1], sys.argv[2]
news = json.load(open(req)).get("news")
news = news if isinstance(news, dict) else {}
def clean(v):
    if not isinstance(v, str):
        return ""
    return "".join(c for c in v if c == "\n" or (c >= " " and c != "\x7f")).strip()[:2000]
ar, en, de = (clean(news.get(k)) for k in ("ar", "en", "de"))
body = open(cat, encoding="utf-8").read()
if not (ar and en) or "\n[news]" in "\n" + body:
    sys.exit(0)
q = lambda v: json.dumps(v, ensure_ascii=False)
lines = ["", "[news]", "ar = " + q(ar), "en = " + q(en)] + (["de = " + q(de)] if de else [])
open(cat, "a", encoding="utf-8").write("\n".join(lines) + "\n")
# the staging's SHA256SUMS (checked just before) follows the one file changed here: publish-store.sh checks it
import hashlib, os
sums, name = os.path.join(os.path.dirname(cat), "SHA256SUMS"), os.path.basename(cat)
digest = hashlib.sha256(open(cat, "rb").read()).hexdigest()
rows = [digest + "  " + name if l.endswith("  " + name) else l for l in open(sums).read().splitlines()]
open(sums, "w").write("\n".join(rows) + "\n")
print("PORTAL-PUBLISH: what is new: added to the catalogue (ar, en%s)" % (", de" if de else ""))
PY
}

# Runs a store publish script ($1) on the work directory and copies the new set's catalogue, its
# signature and the public keys into signatures/; prints the new set's directory.
publish_set() {
  local script=$1 work=$2 res=$3 before after
  before=$(readlink -f "$STORE_LIVE" 2>/dev/null || true)
  bash "$LIB/$script" "$work" >&2 || return 1
  after=$(readlink -f "$STORE_LIVE")
  [ -n "$after" ] && [ "$after" != "$before" ] || { echo "PORTAL-PUBLISH: the store did not switch to a new set" >&2; return 1; }
  cp "$after/ultar-catalog.toml" "$after/ultar-catalog.toml.sig" "$res/signatures/"
  cp "$after/keys/km-code-craft.ed25519" "$res/signatures/store-key.ed25519"
  cp "$after/keys/system-km-code-craft.ed25519" "$res/signatures/system-key.ed25519"
  echo "$after"
}

publish_apps() {
  local work=$1 res=$2 after
  after=$(publish_set publish-store.sh "$work" "$res") || return 1
  local uap; local -a uaps=("$after"/*.uap)
  [ -e "${uaps[0]:-}" ] || { echo "PORTAL-PUBLISH: the new set holds no package"; return 1; }
  (cd "$after" && sha256sum -- *.uap) >"$res/signatures/packages.sha256"
  for uap in "${uaps[@]}"; do
    tar -xOf "$uap" ultar-sig.ed25519 >"$res/signatures/$(basename "$uap").sig" || return 1
  done
}

publish_components() {
  local work=$1 res=$2 after archive stem
  archive=$(cd "$work" && ls -A | grep -x 'foreign\.linux-runtime-.*\.tar\.gz' | head -1)
  [ -n "$archive" ] || { echo "PORTAL-PUBLISH: no component archive"; return 1; }
  stem=${archive%.tar.gz}
  after=$(publish_set publish-component.sh "$work" "$res") || return 1
  [ -f "$after/$stem.uap" ] && [ -f "$after/$archive" ] || { echo "PORTAL-PUBLISH: the new set lacks $stem"; return 1; }
  tar -xOf "$after/$stem.uap" ultar-sig.ed25519 >"$res/signatures/$stem.uap.sig" || return 1
  (cd "$after" && sha256sum -- "$stem.uap" "$archive") >"$res/signatures/component.sha256"
}

publish_update() {
  local work=$1 res=$2 channel bundle
  [ -x "$UUPDATE_SIGN" ] || { echo "PORTAL-PUBLISH: no installed signing program ($UUPDATE_SIGN); install it with install-portal-publish.sh"; return 1; }
  [ -x "$UVERITY_SIGN" ] && [ -x "$UVERITY_MK" ] || { echo "PORTAL-PUBLISH: no installed verity programs ($UVERITY_SIGN, $UVERITY_MK); install them with install-portal-publish.sh"; return 1; }
  channel=$(sed -n 's/^channel=//p' "$work/manifest.txt")
  [[ $channel =~ ^[a-z][a-z0-9-]{0,19}$ ]] || { echo "PORTAL-PUBLISH: channel in manifest.txt"; return 1; }
  # the unpacked system image is bounded too (16 GiB)
  (ulimit -f 16777216; bash "$LIB/publish-update.sh" publish "$work" "$channel") || return 1
  bundle=$(ls "$work"/ultar-os-*.uup 2>/dev/null | head -1)
  [ -n "$bundle" ] || { echo "PORTAL-PUBLISH: no signed bundle"; return 1; }
  cp "$work/manifest.txt" "$work/manifest.sig" "$res/signatures/"
  cp "$UPDATE_PUBLIC" "$res/signatures/update-key.ed25519"
  (cd "$work" && sha256sum -- "$(basename "$bundle")") >"$res/signatures/$(basename "$bundle").sha256"
}

# The approved ZIP of a published build is not needed any more (the live set and result.json hold what was
# made of it): it is removed once result.json says ok=true. A failed build keeps it for a look and a new try.
# The builds directory belongs to the portal's user: only a regular file named upload.zip is unlinked, never
# through a link (rm does not follow the last name; a linked build directory is left alone).
drop_upload() {
  local id=$1 res=$2 dir=$BUILDS/$1
  python3 -c 'import json,sys; sys.exit(0 if json.load(open(sys.argv[1])).get("ok") is True else 1)' \
    "$res/result.json" 2>/dev/null || return 0
  if [ -d "$dir" ] && [ ! -L "$dir" ] && [ -f "$dir/upload.zip" ] && [ ! -L "$dir/upload.zip" ]; then
    rm -f -- "$dir/upload.zip"
  fi
}

process() {
  local id=$1 req=$2 res=$RESULTS/$1 work=$WORK/$1 kind want zip ok=false
  rm -rf "$res" "$work"; mkdir -p "$res/signatures" "$work"
  {
    echo "PORTAL-PUBLISH: $id $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    if [ "$(stat -c %s "$req")" -gt 65536 ]; then echo "PORTAL-PUBLISH: request too large"
    else
      kind=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("kind",""))' "$req" 2>/dev/null)
      want=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("sha256",""))' "$req" 2>/dev/null)
      zip=$BUILDS/$id/upload.zip
      if [[ ! $kind =~ ^(apps|update|components)$ ]] || [[ ! $want =~ ^[0-9a-f]{64}$ ]]; then echo "PORTAL-PUBLISH: request not readable"
      elif [ ! -f "$zip" ] || [ -L "$zip" ] || [ "$(stat -c %s "$zip")" -gt "$MAX_ZIP" ]; then echo "PORTAL-PUBLISH: upload missing"
      elif [ "$(sha256sum <"$zip" | cut -d' ' -f1)" != "$want" ]; then echo "PORTAL-PUBLISH: the upload is not the approved file (SHA-256 differs)"
      elif ! unpack "$zip" "$work"; then echo "PORTAL-PUBLISH: the ZIP breaks the rules"
      elif ! (cd "$work" && sha256sum -c --quiet SHA256SUMS); then echo "PORTAL-PUBLISH: checksums"
      else
        chmod 0644 "$work"/*
        echo "PORTAL-PUBLISH: $kind, approved file $want"
        case "$kind" in
          apps) add_news "$req" "$work/ultar-catalog.in.toml" && publish_apps "$work" "$res" && ok=true ;;
          components) publish_components "$work" "$res" && ok=true ;;
          *) publish_update "$work" "$res" && ok=true ;;
        esac
      fi
    fi
    echo "PORTAL-PUBLISH: $([ $ok = true ] && echo OK || echo FAILED)"
  } >"$res/log.txt" 2>&1 </dev/null
  finish $ok "$res"
  rm -rf "$work"
  drop_upload "$id" "$res"
  logger -t ultar-portal-publish "$id $([ $ok = true ] && echo published || echo failed)" 2>/dev/null || true
}

mkdir -p "$RESULTS" "$WORK"
shopt -s nullglob
for req in "$QUEUE"/*.json; do
  id=$(basename "$req" .json)
  if [ -f "$req" ] && [ ! -L "$req" ] && [[ $id =~ ^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$ ]] \
     && [ ! -e "$RESULTS/$id/result.json" ]; then
    process "$id" "$req"
  fi
  rm -f -- "$req"
done
exit 0
