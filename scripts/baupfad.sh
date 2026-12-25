# shellcheck shell=bash
# Build paths out of the artefacts (reproducible builds); sourced by scripts/build-kern.sh, scripts/build-loader.sh,
# tools/vm/make-vmware.sh, tools/release/build-release.sh and tools/ci/reproduzierbar.sh.
# Reproducible builds (P7.1, docs/archiv/integration/release.md "Reproducible builds"): cargo hashes the absolute path of a
# path dependency outside the package's own workspace (system/core/*, drivers/kernel/* for the kernel and the
# loader) into -C metadata, i.e. into every symbol name and type id – the same sources gave another image in another
# directory. The kernel and the loader are therefore built through one fixed path, a link to this checkout:
# ULTAR_BAUPFAD (default /tmp/ultar-os-bau; another value builds, but not bit for bit the release image). A lock
# keeps two checkouts on one computer from moving the link under each other: the builds of one checkout go side by side
# under a shared lock (vorbau.sh builds a dozen kernels), moving the link to another checkout waits for all of them.
#   baupfad_cargo <package directory in the repository> <cargo arguments…>
baupfad_cargo() {
  local pkg=$1 repo link
  shift
  repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
  link=${ULTAR_BAUPFAD:-/tmp/ultar-os-bau}
  # the link of another user (root builds of another checkout on the same computer) cannot be moved in /tmp: a
  # build nobody compares takes a path of its own; one that is compared (ULTAR_BAUPFAD_FEST=1: release, reproduzierbar.sh) stops below
  if [ -z "${ULTAR_BAUPFAD:-}${ULTAR_BAUPFAD_FEST:-}" ] && [ -L "$link" ] && [ "$(stat -c %u "$link")" != "$(id -u)" ]; then
    link=$link-$(id -u)
    echo "BAUPFAD: /tmp/ultar-os-bau belongs to another user, building through $link" >&2
  fi
  (
    (umask 000; : >>"$link.lock") 2>/dev/null || true
    exec 9<"$link.lock" || { echo "BAUPFAD: FEHLER ($link.lock nicht lesbar)" >&2; exit 1; }
    while flock -s 9; [ "$(readlink "$link" 2>/dev/null)" != "$repo" ]; do
      flock -u 9; flock 9
      if ! ln -sfn "$repo" "$link" 2>/dev/null || [ "$(readlink "$link")" != "$repo" ]; then
        echo "BAUPFAD: FEHLER ($link lässt sich nicht auf $repo setzen – gehört er einem anderen Benutzer? ULTAR_BAUPFAD=<Pfad>)" >&2
        exit 1
      fi
      flock -u 9   # shared from here on; another checkout may have been first: look again
    done
    # 9<&-: cargo and what it starts do not inherit the lock. A compiler cache server (sccache) that cargo starts
    # outlives the build; holding fd 9 it kept the lock forever and every later build on the computer waited in flock.
    cd "$link/$pkg" && cargo "$@" --manifest-path "$link/$pkg/Cargo.toml" 9<&-
  )
}

# baupfad_umgebung: the build environment of the programs of the system image (tools/vm/make-vmware.sh,
# tools/release/build-release.sh, tools/ci/reproduzierbar.sh): no build path in the Rust code (cargo trim-paths)
# nor in the C/C++ of the -sys crates (__FILE__ in the asserts of llama.cpp, openh264 …); the checkout becomes
# /ultar, CARGO_HOME /cargo. BAUPFAD_RUSTFLAGS: the flags of the static programs; --strip-all also drops the
# symbol table some C and assembler objects keep (their file names are absolute build paths).
baupfad_umgebung() {
  local repo home real map
  repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
  home=${CARGO_HOME:-$HOME/.cargo}
  map="-ffile-prefix-map=$repo=/ultar -ffile-prefix-map=$home=/cargo"
  real=$(cd "$home" 2>/dev/null && pwd -P) || real=$home
  [ "$real" = "$home" ] || map="$map -ffile-prefix-map=$real=/cargo"
  export RUSTC_BOOTSTRAP=1 CARGO_UNSTABLE_TRIM_PATHS=true CARGO_PROFILE_RELEASE_TRIM_PATHS=all
  export CFLAGS="${CFLAGS:+$CFLAGS }$map" CXXFLAGS="${CXXFLAGS:+$CXXFLAGS }$map"
  # ggml (llama.cpp) puts a compiler cache in front of the compiler when it finds one. The cache server of the computer
  # compiles then, as whoever started it: root's build on the CI computer was compiled by the runner's user and failed
  # ("opening dependency file: Permission denied", 25.12.2026). What is delivered is compiled by its own build.
  export CMAKE_C_COMPILER_LAUNCHER=/usr/bin/env CMAKE_CXX_COMPILER_LAUNCHER=/usr/bin/env
  BAUPFAD_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=-Wl,--strip-all"
}
