#!/bin/sh
# Assembles the language packs shipped with the image (docs/archiv/integration/sprachpakete.md).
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
  n=0
  for ftl in $(git ls-files "*/locales/$tag.ftl"); do
    crate=$(dirname "$(dirname "$ftl")")
    suffix=
    if [ ! -f "$crate/Cargo.toml" ]; then
      # a folder locales/<sub>/ of a crate is the part <package>-<sub> (ultar-bus: agent, foreign)
      suffix=-$(basename "$(dirname "$ftl")")
      crate=$(dirname "$crate")
      [ -f "$crate/Cargo.toml" ] || continue
    fi
    case "$crate" in */tests|*/tests/*) continue ;; esac
    name=$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\(.*\)"/\1/p' "$crate/Cargo.toml" | head -1)
    [ -n "$name" ] || continue
    name=$name$suffix
    cp "$ftl" "$OUT/$tag/$name.ftl"
    n=$((n + 1))
  done
  echo "locale pack $tag: $n parts"
done
