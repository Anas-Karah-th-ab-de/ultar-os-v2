#!/bin/sh
# Assembles the language packs shipped with the image (docs/integration/sprachpakete.md).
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
  n=0
  for ftl in $(git ls-files "*/$tag.ftl"); do
    crate=$(dirname "$(dirname "$ftl")")
    suffix=
    if [ ! -f "$crate/Cargo.toml" ]; then
      # a folder locales/<sub>/ of a crate is the part <package>-<sub> (ultar-bus: agent, foreign)
      suffix=-$(basename "$(dirname "$ftl")")
      crate=$(dirname "$crate")
    fi
    case "$ftl" in */tests/*) continue ;; esac
    [ -f "$crate/Cargo.toml" ] && [ -d "$crate/locales" ] || { echo "locale-packs: $ftl belongs to no crate" >&2; exit 1; }
    name=$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\(.*\)"/\1/p' "$crate/Cargo.toml" | head -1)
    [ -n "$name" ] || { echo "locale-packs: $crate has no package name" >&2; exit 1; }
    name=$name$suffix
    cp "$ftl" "$OUT/$tag/$name.ftl"
    n=$((n + 1))
  done
  echo "locale pack $tag: $n parts"
done
