# shellcheck shell=bash
# Build paths out of the artefacts (reproducible builds); sourced by scripts/build-kern.sh, scripts/build-loader.sh,
# tools/vm/make-vmware.sh, tools/release/build-release.sh and tools/ci/reproduzierbar.sh.
# Reproducible builds (P7.1, docs/integration/release.md "Reproducible builds"): cargo hashes the absolute path of a
# path dependency outside the package's own workspace (system/core/*, drivers/kernel/* for the kernel and the
# loader) into -C metadata, i.e. into every symbol name and type id – the same sources gave another image in another
# directory. The kernel and the loader are therefore built through one fixed path, a link to this checkout:
# ULTAR_BAUPFAD (default /tmp/ultar-os-bau; another value builds, but not bit for bit the release image). A lock
# keeps two builds on one computer from moving the link under each other.
#   baupfad_cargo <package directory in the repository> <cargo arguments…>
baupfad_cargo() {
  local pkg=$1 repo link
  shift
  repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
  link=${ULTAR_BAUPFAD:-/tmp/ultar-os-bau}
  (
    (umask 000; : >>"$link.lock") 2>/dev/null || true
    exec 9<"$link.lock" || { echo "BAUPFAD: FEHLER ($link.lock nicht lesbar)"; exit 1; }
    flock 9
    if ! ln -sfn "$repo" "$link" 2>/dev/null || [ "$(readlink "$link")" != "$repo" ]; then
      echo "BAUPFAD: FEHLER ($link lässt sich nicht auf $repo setzen – gehört er einem anderen Benutzer? ULTAR_BAUPFAD=<Pfad>)"
      exit 1
    fi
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
  # C++ of the -sys crates (openh264, ???): the cc crate asks for libstdc++ as a plain (dylib) link. In a static-pie
  # rustc may put that -lstdc++ after its closing -Wl,-Bdynamic (it did once ring joined ultar-web's graph): ld then
  # took libstdc++.so, the program carried NEEDED libstdc++.so.6 and TLS relocations against errno, and glibc's start
  # crashed before main (fs:0x8f8, "cannot allocate memory in static TLS block"). static=stdc++ bundles libstdc++.a
  # into the rlib instead (static:-bundle would be nicer, but openh264 names the library four times and rustc refuses
  # repeated link modifiers); -L native: where rustc finds libstdc++.a, the directory the C++ compiler links it from.
  local stdcxx
  stdcxx=$(${CXX:-c++} -print-file-name=libstdc++.a 2>/dev/null)
  BAUPFAD_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=-Wl,--strip-all"
  case $stdcxx in
    /*) export CXXSTDLIB_x86_64_unknown_linux_gnu=static=stdc++
        BAUPFAD_RUSTFLAGS="$BAUPFAD_RUSTFLAGS -L native=${stdcxx%/*}" ;;
  esac
}
