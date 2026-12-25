#!/bin/sh
# Assembles the language packs shipped with the image (docs/archiv/integration/sprachpakete.md).
#
#   scripts/locale-packs.sh <out-dir>
#
# For every pack in rootfs/usr/share/ultar/locales/<tag>/ (its lang.toml) the texts of every part
# are gathered from the source tree: <crate>/locales/<tag>.ftl becomes <out-dir>/<tag>/<package>.ftl
# (the package name of the crate is the part name the programs ask for), <crate>/locales/<sub>/<tag>.ftl
# becomes <package>-<sub>.ftl. Arabic and English are built into the programs and are never packed.
# A catalogue that finds no part stops the run (until 2026-12-24 the eight parts of ultar-bus were left
# out silently: the questions of the system and the helper's words stayed English on German devices).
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
  # (every catalogue of the tree, wherever it lies)
  for ftl in $(git ls-files "*/$tag.ftl"); do
    crate=$(dirname "$(dirname "$ftl")")
    suffix=
    if [ ! -f "$crate/Cargo.toml" ]; then
      # a folder locales/<sub>/ of a crate is the part <package>-<sub> (ultar-bus: agent, foreign)
      suffix=-$(basename "$(dirname "$ftl")")
      crate=$(dirname "$crate")
    fi
    case "$ftl" in */tests/*) continue ;; esac
    name=
    [ ! -d "$crate/locales" ] ||
      name=$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\(.*\)"/\1/p' "$crate/Cargo.toml" 2>/dev/null | head -1)
    # texts that would be left out: all of them are named, then the run ends
    [ -n "$name" ] || { missing="$missing $ftl"; continue; }
    name=$name$suffix
    cp "$ftl" "$OUT/$tag/$name.ftl"
    n=$((n + 1))
  done
  [ -z "$missing" ] || { echo "locale pack $tag: no crate for$missing" >&2; exit 1; }
  echo "locale pack $tag: $n parts"
done
