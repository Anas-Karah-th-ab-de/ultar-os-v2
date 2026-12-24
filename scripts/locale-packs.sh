#!/bin/sh
# Assembles the language packs shipped with the image (docs/integration/sprachpakete.md).
#
#   scripts/locale-packs.sh <out-dir>
#
# For every pack in rootfs/usr/share/ultar/locales/<tag>/ (its lang.toml) the texts of every part
# are gathered from the source tree: <crate>/locales/<tag>.ftl becomes <out-dir>/<tag>/<package>.ftl
# (the package name of the crate is the part name the programs ask for). Arabic and English are
# built into the programs and are never packed.
set -eu
OUT=${1:?usage: locale-packs.sh <out-dir>}
cd "$(dirname "$0")/.."
SRC=rootfs/usr/share/ultar/locales
mkdir -p "$OUT"
for pack in "$SRC"/*/; do
  tag=$(basename "$pack")
  [ -f "$pack/lang.toml" ] || continue
  mkdir -p "$OUT/$tag"
  cp "$pack"/* "$OUT/$tag/"
  n=0 missing=
  for ftl in $(git ls-files "*/locales/$tag.ftl" "*/locales/*/$tag.ftl"); do
    crate=$(dirname "$(dirname "$ftl")")
    suffix=
    if [ ! -f "$crate/Cargo.toml" ]; then
      # a folder locales/<sub>/ of a crate is the part <package>-<sub> (ultar-bus: agent, foreign)
      suffix=-$(basename "$(dirname "$ftl")")
      crate=$(dirname "$crate")
    fi
    case "$ftl" in */tests/*) continue ;; esac
    name=$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\(.*\)"/\1/p' "$crate/Cargo.toml" 2>/dev/null | head -1)
    # texts that would be left out: until 24.12.2026 the parts of ultar-bus were, and the system's questions
    # („… möchte: Install …“) and the helper's words stood in English on a device in German
    [ -n "$name" ] || { missing="$missing $ftl"; continue; }
    name=$name$suffix
    cp "$ftl" "$OUT/$tag/$name.ftl"
    n=$((n + 1))
  done
  [ -z "$missing" ] || { echo "locale pack $tag: no crate for$missing" >&2; exit 1; }
  echo "locale pack $tag: $n parts"
done
