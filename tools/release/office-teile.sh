#!/usr/bin/env bash
# The parts of Ultar Office (external/ibis-office) that are not built by this repository's cargo workspace, so that
# tools/release/build-apps.sh can pack the package office-suite and the desktop image can carry it
# (tools/release/build-release.sh, tools/vm/make-vmware.sh OFFICE_STAGING):
#   laufzeit  the runtime: tools/ultar-paketbau builds pakete/grafik-laufzeit and pakete/buero-laufzeit from their
#             pinned upstream releases (as root: they are built at /pkg/<id>), their shipped copies go to
#             <out>/pkg/<id>, the licence texts of the shipped parts (and of LLVM, linked into Mesa's software
#             driver) to <out>/pkg/lizenzen/<part>
#   office    ibisOffice: external/ibis-office/build.sh (pinned upstream commit + our patches), the program and
#             upstream's licence texts to <out>/src (the layout prepare-payload.sh reads them from)
#   env       prints the three variables for build-apps.sh (ULTAR_OFFICE_BIN, ULTAR_OFFICE_RUNTIME,
#             ULTAR_OFFICE_RUNTIME_LICENSES) as `export` lines
# Usage: tools/release/office-teile.sh laufzeit|office|all|env <work directory> <out directory>
# Environment: ULTAR_PAKETBAU_NO_DEVICE=1 on a machine without an Intel GPU (a CI runner): the two checks of
# grafik-laufzeit that need the GPU are skipped and say so, the check of buero-laufzeit (Vulkan in software, the
# driver the office suite draws with) runs; RUST_TOOLCHAIN for build.sh (upstream may want a newer Rust).
set -euo pipefail
cd "$(dirname "$0")/../.."
step=${1:?laufzeit|office|all|env}
W=$(mkdir -p "${2:?work directory}" && cd "$2" && pwd)
OUT=$(mkdir -p "${3:?out directory}" && cd "$3" && pwd)
fail() { echo "OFFICE-TEILE: FEHLER ($*)" >&2; exit 1; }

laufzeit() {
  local pb="$W/paketbau" sudo=() pkg src
  [ "$(id -u)" = 0 ] || sudo=(sudo -E env "PATH=$PATH")
  (cd tools/ultar-paketbau && cargo build -q --locked --release) || fail "ultar-paketbau"
  local tool=$PWD/tools/ultar-paketbau/target/release/ultar-paketbau
  # one work directory for both: buero-laufzeit's tool parts are the same text and are not built twice (its recipe)
  for pkg in grafik-laufzeit buero-laufzeit; do
    "${sudo[@]}" "$tool" build "tools/ultar-paketbau/pakete/$pkg/paket.toml" "$pb" >"$W/paketbau-$pkg.log" 2>&1 \
      || { tail -40 "$W/paketbau-$pkg.log"; fail "ultar-paketbau build $pkg"; }
    grep -E '^check (ok|SKIPPED)|^closure' "$W/paketbau-$pkg.log" || true
    src="$pb/out/pkg/$pkg"
    [ -d "$src/lib" ] || fail "$pkg: no shipped copy in $src"
    rm -rf "${OUT:?}/pkg/$pkg"; mkdir -p "$OUT/pkg"; cp -a "$src" "$OUT/pkg/$pkg"
  done
  "${sudo[@]}" chown -R "$(id -u):$(id -g)" "$OUT/pkg"
  lizenzen "$pb/sources" "$OUT/pkg/lizenzen"
  echo "OFFICE-TEILE: laufzeit OK ($(du -sm "$OUT/pkg" | cut -f1) MB)"
}

# The licence texts of every shipped part of both recipes and of LLVM, straight from the pinned archives.
lizenzen() {
  local sources=$1 to=$2
  rm -rf "$to"; mkdir -p "$to"
  python3 - "$sources" "$to" <<'PY'
import re, sys, tarfile, tomllib, pathlib
sources, to = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
want = re.compile(r"^[^/]+/((llvm|clang)/)?(COPYING|LICEN[CS]E|NOTICE|COPYRIGHT|AUTHORS)[^/]*$"
                  r"|^[^/]+/(LICENSES|licenses)/[^/]+$|^[^/]+/docs/license\.rst$")
# parts whose release archive carries no licence file: the copyright and permission notice from the head of these
# files (libdrm: MIT, stated in every source file, no COPYING in the tarball)
notice_from = {"libdrm": ["xf86drm.c", "xf86drm.h"]}
done = set()
for recipe in ("grafik-laufzeit", "buero-laufzeit"):
    parts = tomllib.load(open(f"tools/ultar-paketbau/pakete/{recipe}/paket.toml", "rb"))["part"]
    for part in parts:
        name = part["name"]
        if name in done or (part.get("kind") != "runtime" and name != "llvm"):
            continue
        archive = next(iter(sorted(sources.glob(f"{name}-{part['version']}.tar*"))), None)
        if archive is None:
            sys.exit(f"no archive of {name} {part['version']} in {sources}")
        with tarfile.open(archive) as tar:
            members = [m for m in tar.getmembers() if m.isfile() and want.match(m.name)]
            if not members and name in notice_from:
                for m in tar.getmembers():
                    if m.isfile() and pathlib.Path(m.name).name in notice_from[name] and m.name.count("/") == 1:
                        text = tar.extractfile(m).read().decode("utf-8", "replace")
                        blocks = [b for b in re.findall(r"/\*.*?\*/", text, re.S)[:3] if "Copyright" in b or "Permission" in b]
                        if blocks:
                            dest = to / name / f"NOTICE-{pathlib.Path(m.name).name}"
                            dest.parent.mkdir(parents=True, exist_ok=True)
                            dest.write_text("\n\n".join(blocks) + "\n")
                if (to / name).is_dir():
                    (to / name / "SOURCE").write_text(f"{part['source']}\nversion {part['version']}\nsha256 {part['sha256']}\n"
                                                      f"licence {part.get('license', '?')}\n")
                    done.add(name)
                    continue
            if not members:
                sys.exit(f"{name}: no licence text in {archive.name}")
            for m in members:
                rel = pathlib.Path(*pathlib.Path(m.name).parts[1:])
                dest = to / name / rel
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(tar.extractfile(m).read())
        (to / name / "SOURCE").write_text(f"{part['source']}\nversion {part['version']}\nsha256 {part['sha256']}\n"
                                          f"licence {part.get('license', '?')}\n")
        done.add(name)
print("licence texts:", " ".join(sorted(done)))
PY
}

office() {
  bash external/ibis-office/build.sh "$W/ibis" >"$W/ibis-build.log" 2>&1 || { tail -40 "$W/ibis-build.log"; fail "external/ibis-office/build.sh"; }
  local src="$W/ibis/src" f
  rm -rf "${OUT:?}/src"; mkdir -p "$OUT/src/target/release" "$OUT/src/docs"
  install -m 0755 "$src/target/release/ibisOffice" "$OUT/src/target/release/ibisOffice"
  for f in LICENSE NOTICE COMMERCIAL-LICENSE.md docs/THIRD-PARTY-NOTICES.md docs/TRADEMARK.md; do
    [ -f "$src/$f" ] && cp "$src/$f" "$OUT/src/$f"
  done
  [ -f "$OUT/src/LICENSE" ] || fail "upstream's LICENSE is missing"
  echo "OFFICE-TEILE: office OK (ibisOffice $(stat -c %s "$OUT/src/target/release/ibisOffice") bytes)"
}

env_lines() {
  [ -x "$OUT/src/target/release/ibisOffice" ] || fail "no ibisOffice in $OUT (step office)"
  [ -d "$OUT/pkg/grafik-laufzeit" ] && [ -d "$OUT/pkg/buero-laufzeit" ] && [ -d "$OUT/pkg/lizenzen/glibc" ] || fail "no runtime in $OUT (step laufzeit)"
  echo "export ULTAR_OFFICE_BIN=$OUT/src/target/release/ibisOffice"
  echo "export ULTAR_OFFICE_RUNTIME=\"$OUT/pkg/buero-laufzeit $OUT/pkg/grafik-laufzeit\""
  echo "export ULTAR_OFFICE_RUNTIME_LICENSES=$OUT/pkg/lizenzen"
}

case "$step" in
  laufzeit) laufzeit ;;
  office) office ;;
  all) laufzeit; office ;;
  env) env_lines ;;
  *) fail "step $step: laufzeit|office|all|env" ;;
esac
