#!/usr/bin/env bash
# Builds every app of tools/release/apps.list as an UNSIGNED package pair for the store
# (an app whose crate directory has an executable prepare-payload.sh adds to its payload there):
#   <out>/<id>-<version>.manifest.toml   the app's ultar-app.toml + arch + exec (signed bytes later)
#   <out>/<id>-<version>.payload.tar.gz  <binary> (+ assets): the app's own directory, which the launcher
#                                        unpacks below its programs root and the app sees at /app
#   <out>/<id>-<version>.cdx.json        what is in it: SBOM of this one package (tools/ci/paket_sbom.py, OFFEN-PLAN 7.34 e);
#                                        the licence texts of what is linked into it travel in the payload (lizenzen/)
#   <out>/apps.tsv                       id, version, key role, file stem
#   <out>/ultar-catalog.in.toml          the catalogue with @SIZE:/@SHA256: placeholders; every entry names what its app
#                                        takes once it is unpacked (size_installed, ausgepackt.py): the Store asks for
#                                        that much room before it loads anything
# Signing happens only on the release server (tools/release/vps/publish-store.sh through the
# signing service); no key is ever on the build machine.
# Runs on a builder (B2): `bash tools/release/build-apps.sh [out-dir] [app ...]` from the repo root.
# With apps named (crate `ultar-media`, binary or short name `media`) only those are built and packed:
# the release server keeps every other app of the live store (publish-store.sh), so one app is
# updated without building the rest.
# Then: tools/release/check-staging.sh <out> (installs every package through the launcher),
# then tools/release/publish.ps1 copies <out> to the release server and runs publish-store.sh.
set -euo pipefail
cd "$(dirname "$0")/../.."
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
OUT=${1:-out/store-staging}
shift || true
ONLY=("$@")
TARGET=x86_64-unknown-linux-gnu
ARCH=x86_64
fail() { echo "BUILD-APPS: ERROR ($*)" >&2; exit 1; }
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
# apps.list, or only the lines of the apps named on the command line
LIST="$W/apps.list"
if [ ${#ONLY[@]} -eq 0 ]; then
  cp tools/release/apps.list "$LIST"
else
  : >"$LIST"
  for want in "${ONLY[@]}"; do
    line=$(awk -v w="$want" '$1 !~ /^#/ && NF >= 4 && ($1 == w || $2 == w || $1 == "ultar-" w) { print; exit }' tools/release/apps.list)
    [ -n "$line" ] || fail "$want is not in tools/release/apps.list"
    grep -qxF "$line" "$LIST" || printf '%s\n' "$line" >>"$LIST"
  done
fi
rm -rf "$OUT"; mkdir -p "$OUT"

# 1) one static build of every app binary
PKGS=(); FEATS=()
while read -r crate bin feats role more; do
  case "$crate" in ''|'#'*) continue ;; esac
  PKGS+=(-p "$crate")
  # fifth column: more crates of the same package (their programs are put into the payload by prepare-payload.sh)
  # (`crate/feature` builds that crate with one feature, e.g. the kit's runtime window)
  for extra in ${more//,/ }; do
    PKGS+=(-p "${extra%%/*}")
    [[ "$extra" == */* ]] && FEATS+=("$extra")
  done
  [ "$feats" != - ] && FEATS+=("$crate/$feats")
done < "$LIST"
FEATURE_ARG=()
[ ${#FEATS[@]} -gt 0 ] && FEATURE_ARG=(--features "$(IFS=,; echo "${FEATS[*]}")")
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked --target $TARGET \
  "${PKGS[@]}" "${FEATURE_ARG[@]}" --bins >"$W/build.log" 2>&1 || { tail -30 "$W/build.log"; fail "cargo build"; }
BIN="${CARGO_TARGET_DIR:-target}/$TARGET/release"
python3 -I tools/ci/paket_sbom.py baum "$LIST" "$W/baum.txt" >/dev/null || fail "the dependency tree of the apps"

# 2) per app: manifest + payload + catalogue entry
cat tools/release/catalog/header.toml | sed "s/@DATE@/$(date -u +%F)/" >"$OUT/ultar-catalog.in.toml"
: >"$OUT/apps.tsv"
while read -r crate bin feats role more; do
  case "$crate" in ''|'#'*) continue ;; esac
  dir=$(cargo metadata --format-version 1 --no-deps --locked | python3 -c '
import json,sys,os
m=json.load(sys.stdin)
p=[x for x in m["packages"] if x["name"]==sys.argv[1]][0]
print(os.path.dirname(p["manifest_path"]))' "$crate")
  man="$dir/ultar-app.toml"
  [ -f "$man" ] || fail "$crate has no ultar-app.toml"
  [ -x "$BIN/$bin" ] || fail "binary missing: $bin"
  file "$BIN/$bin" | grep -Eq "statically linked|static-pie linked" || fail "$bin is not static"
  id=$(sed -n 's/^id *= *"\(.*\)".*/\1/p' "$man" | head -1)
  ver=$(sed -n 's/^version *= *"\(.*\)".*/\1/p' "$man" | head -1)
  [ -n "$id" ] && [ -n "$ver" ] || fail "$man: id/version"
  stem="$id-$ver"
  exec_path="/app/$bin"
  # Manifest: arch and exec go before the first [table] (TOML: keys after a table belong to it); the app's names from
  # its catalogues into [form] (the launcher names it with them when it asks before a change).
  python3 - "$man" "$ARCH" "$exec_path" <<'PY' | python3 -I tools/release/app-names.py "$dir" >"$OUT/$stem.manifest.toml"
import sys,re
text=open(sys.argv[1],encoding="utf-8").read()
arch,exe=sys.argv[2],sys.argv[3]
lines=text.split("\n")
first=next((i for i,l in enumerate(lines) if re.match(r"^\s*\[",l)),len(lines))
head=[l for l in lines[:first] if not re.match(r"^\s*(arch|exec)\s*=",l)]
add=[f'arch        = "{arch}"']
if not re.search(r'^\s*exec\s*=',"\n".join(lines[:first]),re.M):
    add.append(f'exec        = "{exe}"')
else:
    add.append([l for l in lines[:first] if re.match(r"^\s*exec\s*=",l)][0])
print("\n".join(head+add+[""]+lines[first:]).rstrip("\n"))
PY
  P="$W/payload-$id"; mkdir -p "$P"
  install -m 0755 "$BIN/$bin" "$P/$bin"
  [ -d "$dir/assets" ] && cp -r "$dir/assets" "$P/assets"
  # A package that ships more than its one program and its assets (Ultar Office: the office suite itself, built
  # elsewhere, and the package's helper programs) fills the payload itself; a failure stops the build.
  if [ -x "$dir/prepare-payload.sh" ]; then
    rc=0; "$dir/prepare-payload.sh" "$P" "$BIN" >"$W/payload-$id.log" 2>&1 || rc=$?
    if [ "$rc" = 77 ]; then   # the package's other part is not on this machine: the store is built without it
      rm -f "$OUT/$stem.manifest.toml"; echo "BUILD-APPS: $stem NOT PACKED ($(tail -1 "$W/payload-$id.log"))"; continue
    fi
    [ "$rc" = 0 ] || { tail -20 "$W/payload-$id.log"; fail "$id: prepare-payload.sh"; }
  fi
  extras=(); for extra in ${more//,/ }; do extras+=("${extra%%/*}"); done
  python3 -I tools/ci/paket_sbom.py texte "$W/baum.txt" "$P" "$crate" "${extras[@]}" >"$W/texte-$id.log" 2>&1 \
    || { tail -5 "$W/texte-$id.log"; fail "$id: licence texts"; }
  tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$P" -cf - . | gzip -9n >"$OUT/$stem.payload.tar.gz"
  entry="tools/release/catalog/$id.toml"
  [ -f "$entry" ] || fail "no catalogue entry $entry"
  room=$(python3 -I tools/release/ausgepackt.py "$OUT/$stem.payload.tar.gz") || fail "$id: how much it takes unpacked"
  { echo; sed -e "s/@VERSION@/$ver/" -e "s/@PACKAGE@/$stem.uap/" -e "s/^size_download *=.*/&\nsize_installed = $room/" \
      -e "s/@SIZE@/@SIZE:$stem.uap@/" -e "s/@SHA256@/@SHA256:$stem.uap@/" "$entry"; } >"$W/entry"
  [ "$(grep -c '^size_installed = ' "$W/entry")" = 1 ] || fail "$entry: exactly one size_download and no size_installed"
  cat "$W/entry" >>"$OUT/ultar-catalog.in.toml"
  printf '%s\t%s\t%s\t%s\n' "$id" "$ver" "$role" "$stem" >>"$OUT/apps.tsv"
  echo "BUILD-APPS: $stem ($role) $(stat -c %s "$OUT/$stem.payload.tar.gz") bytes"
done < "$LIST"
# OFFEN-PLAN 2.16: apps this delivery takes out of the store (ULTAR_STORE_REMOVE, ids separated by
# spaces) – part of the build, so the owner's approval covers them; publish-store.sh carries them no
# longer. An id that this delivery also builds is refused.
if [ -n "${ULTAR_STORE_REMOVE:-}" ]; then
  : >"$W/remove.list"
  for id in $ULTAR_STORE_REMOVE; do
    [[ $id =~ ^[a-z0-9][a-z0-9._-]{0,127}$ ]] || fail "remove: '$id' is not an app id"
    if cut -f1 "$OUT/apps.tsv" | grep -qxF "$id"; then fail "remove: $id is built by this delivery"; fi
    printf '%s\n' "$id" >>"$W/remove.list"
  done
  sort -u "$W/remove.list" >"$OUT/remove.list"
  echo "BUILD-APPS: removes $(tr '\n' ' ' <"$OUT/remove.list")"
fi
python3 -I tools/ci/paket_sbom.py apps "$LIST" "$W/baum.txt" "$OUT" || fail "the SBOM of a package"
(cd "$OUT" && sha256sum ./* >SHA256SUMS)
echo "BUILD-APPS: OK $(wc -l <"$OUT/apps.tsv") apps in $OUT"
