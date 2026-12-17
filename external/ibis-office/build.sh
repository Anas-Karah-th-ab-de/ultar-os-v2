#!/usr/bin/env bash
# Builds "Ultar Office": ibisOffice (AGPL-3.0, ibis inc.) at the pinned upstream commit with our patch files applied.
# Usage: external/ibis-office/build.sh <work-directory>      result: <work>/src/target/release/ibisOffice
# Nothing of the build reaches the image by itself; the bundle and the package are separate steps (README.md).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="${1:?work directory}"
# shellcheck disable=SC1091
. "$here/upstream.env"
mkdir -p "$work"
src="$work/src"
if [ ! -d "$src/.git" ]; then
  git init --quiet "$src"
  git -C "$src" remote add origin "$UPSTREAM_URL"
fi
# Only the pinned commit, without history (the full history is large and the transfer breaks on slow lines).
retry() { # a build server on a slow line: name resolution and transfers fail now and then
  for attempt in 1 2 3 4 5 6 7 8; do
    "$@" && return 0
    echo "build.sh: attempt $attempt failed: $*" >&2
    sleep 10
  done
  return 1
}
# A source tree that already holds the commit (copied over from a machine with a better line) is used as it is.
git -C "$src" cat-file -e "$UPSTREAM_COMMIT^{commit}" 2>/dev/null || retry git -C "$src" fetch --quiet --depth 1 origin "$UPSTREAM_COMMIT"
git -C "$src" checkout --quiet --force "$UPSTREAM_COMMIT"
git -C "$src" clean -qfd -e target -e ultar
retry git -C "$src" submodule update --init --depth 1
git -C "$src" reset --quiet --hard "$UPSTREAM_COMMIT"
for patch in "$here"/patches/*.patch; do
  git -C "$src" apply --index "$patch"
done
# Our changes to upstream's GPUI forks (git submodules of their own): patches/forks/<fork>/*.patch.
for dir in "$here"/patches/forks/*/; do
  fork="$src/forks/$(basename "$dir")"
  git -C "$fork" checkout --quiet --force HEAD
  git -C "$fork" clean -qfd
  for patch in "$dir"*.patch; do
    git -C "$fork" apply "$patch"
  done
done
# The client of the Ultar compositor is linked in from this repository (forks/gpui-pre-linux depends on ../../ultar/…).
repo="$(cd "$here/../.." && pwd)"
rm -rf "$src/ultar"
for crate in platform/ultar-surface platform/ultar-ui system/hal/ultar-hal-gfx system/hal/ultar-hal system/core/ultar-profile system/core/ultar-i18n system/core/ultar-brand; do
  mkdir -p "$src/ultar/$(dirname "$crate")"
  cp -r "$repo/$crate" "$src/ultar/$crate"
done
# The Arabic words (external/ibis-office/i18n: translate.py join writes them; a missing key is shown in English).
cp "$here"/i18n/ar/*.tsv "$src/crates/ibis-office-base/i18n/ar/"
# German the same way (ULTAR_LANG=de).
mkdir -p "$src/crates/ibis-office-base/i18n/de"; cp "$here"/i18n/de/*.tsv "$src/crates/ibis-office-base/i18n/de/"
cd "$src"
# The toolchain upstream asks for (newer than the system's): through rustup when RUST_TOOLCHAIN names one.
cargo="cargo"; [ -z "${RUST_TOOLCHAIN:-}" ] || cargo="rustup run $RUST_TOOLCHAIN cargo"
# The name of the derivative and the offline build (crates/ibis-office-base/src/dist.rs, from our patch).
export IBIS_DIST_NAME="${IBIS_DIST_NAME:-Ultar Office}"
export IBIS_DIST_OFFLINE=1
# Symbols before the names of the menu bar, no access letters in parentheses ("ملف" instead of "ملف(F)").
export IBIS_DIST_MENU_SYMBOLS=1
# Arabic words: the windows are laid out from right to left (patches/forks/gpui-pre).
export IBIS_DIST_MIRROR=1
# As upstream's scripts/dist-profile.sh builds what it distributes.
export CARGO_PROFILE_RELEASE_INCREMENTAL=false CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_DEBUG=0
# Our crates linked in above carry the workspace's version, which moves with every release (0.9.0 in the patched
# lock file); only their entries are brought up to date, every crate from the registry stays as pinned.
ours=$(sed -n 's/^name = "\(ultar-[a-z0-9-]*\)"$/-p \1/p' Cargo.lock | tr '\n' ' ')
# shellcheck disable=SC2086
[ -z "$ours" ] || retry $cargo update --quiet $ours
retry $cargo fetch --locked
$cargo build --release --locked -p ibis-office-app -j "$(nproc)"
ls -l target/release/ibisOffice
