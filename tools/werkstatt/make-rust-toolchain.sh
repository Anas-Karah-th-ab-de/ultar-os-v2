#!/usr/bin/env bash
# Makes the Rust toolchain of the Code-Werkstatt (WERKSTATT-PLAN W3, docs/archiv/integration/ultar-codewerk.md):
# the folder the app package carries as /app/rust, so the helper builds apps on the device without
# network and without a C compiler.
#
#   bash tools/werkstatt/make-rust-toolchain.sh <out-dir> [prefix]
#
# <out-dir>  the toolchain (rustc, cargo, rust-std for x86_64-unknown-linux-musl, rust-lld, the musl
#            loader and libgcc_s it needs, and the app SDK in sdk/ with its crates vendored)
# [prefix]   where the folder lies when it runs (default /app/rust: the app's own directory in its
#            cell); rustc and cargo get <prefix>/lib/ld-musl-x86_64.so.1 as their loader.
#
# The host of the toolchain is x86_64-unknown-linux-musl: rustc and cargo need only the musl loader
# and libgcc_s (both in lib/, from Alpine, checked by SHA-256), every program it builds – app,
# build script, proc macro – is linked by rust-lld with musl's own start files. Nothing is taken
# from the building machine but this repository's SDK crates.
# Needs: curl, tar, xz, sha256sum, patchelf, strip (binutils), python3, and a cargo on the building machine (for
# `cargo vendor`, which fetches the crates once – the only step with network).
# ULTAR_DL_CACHE=<dir>: the pinned files are kept there and fetched only once (the checksum is compared on
# every use); a broken line continues where it stopped.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=${1:?out dir}; PREFIX=${2:-/app/rust}
RUST=1.97.0; HOST=x86_64-unknown-linux-musl
fail() { echo "MAKE-RUST: ERROR ($*)" >&2; exit 1; }
for t in curl tar xz sha256sum patchelf strip python3 cargo; do command -v "$t" >/dev/null || fail "$t missing"; done
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
# name  url  sha256 (pinned; a new Rust version or Alpine package changes this table)
FILES="
rustc.tar.xz https://static.rust-lang.org/dist/rustc-$RUST-$HOST.tar.xz 712bde0e2bafeec1b9d3b2fed802910a0e37436892f343244da47b0ef589c62d
cargo.tar.xz https://static.rust-lang.org/dist/cargo-$RUST-$HOST.tar.xz 558ae82d2951ab9f6a43f4c4a8d7534d052b0752c840ed35379b098b5992f3c4
rust-std.tar.xz https://static.rust-lang.org/dist/rust-std-$RUST-$HOST.tar.xz 9744b43bed4a89db05e83dc8054d3e92e23ddb70a6c08c54ccde9a58d7b28627
musl.apk https://dl-cdn.alpinelinux.org/alpine/v3.21/main/x86_64/musl-1.2.5-r12.apk abfcfe822d37bb6fa621d7d682e26eba95152c642dc5619b768b4e4a9789133e
libgcc.apk https://dl-cdn.alpinelinux.org/alpine/v3.21/main/x86_64/libgcc-14.2.0-r4.apk 8675867db77b5af11b88fd19186450333202d94cccd84a76a066dccd5b6e8cf1
"
while read -r name url sha; do
  [ -n "$name" ] || continue
  kept=${ULTAR_DL_CACHE:+$ULTAR_DL_CACHE/$sha}
  if [ -z "$kept" ] || ! cp "$kept" "$W/$name" 2>/dev/null || ! echo "$sha  $W/$name" | sha256sum -c --status -; then
    rm -f "$W/$name"
    for try in 1 2 3 4 5 6; do
      curl -fsSL --connect-timeout 20 --speed-limit 1000 --speed-time 60 -C - -o "$W/$name" "$url" </dev/null && break
      [ "$try" -lt 6 ] || fail "download $url"
      sleep $((try * 5))
    done
    echo "$sha  $W/$name" | sha256sum -c --quiet - || fail "checksum of $name"
    if [ -n "$kept" ]; then
      mkdir -p "$ULTAR_DL_CACHE"
      cp "$W/$name" "$kept.$$" && mv -f "$kept.$$" "$kept"
    fi
  fi
done <<<"$FILES"

# 1) rustc, cargo, rust-std into <out> (no docs, no debuggers, no rustdoc: doc tests are not run)
rm -rf "$OUT"; mkdir -p "$OUT"
for c in rustc cargo rust-std; do
  tar -xJf "$W/$c.tar.xz" -C "$W"
  "$W/$c-$RUST-$HOST/install.sh" --prefix="$OUT" --disable-ldconfig >/dev/null || fail "install $c"
done
rm -rf "$OUT/share" "$OUT/etc" "$OUT/libexec" "$OUT"/bin/rust-gdb* "$OUT/bin/rust-lldb" "$OUT/bin/rustdoc" \
  "$OUT"/lib/rustlib/{components,install.log,manifest-*,rust-installer-version,uninstall.sh}
# what an app build never uses: sanitizer runtimes, the dynamic std, wasm and objcopy tools, the
# gcc-ld wrappers (cargo calls rust-lld itself) – keeps the package well under the launcher's 1 GiB
rm -rf "$OUT"/lib/rustlib/$HOST/lib/librustc-stable_rt.*.a "$OUT"/lib/rustlib/$HOST/lib/libstd-*.so \
  "$OUT"/lib/rustlib/$HOST/bin/{wasm-component-ld,rust-objcopy,gcc-ld}

# 2) the musl loader (also musl's libc.so) and libgcc_s next to librustc_driver
mkdir -p "$W/musl" "$W/libgcc"
tar -xzf "$W/musl.apk" -C "$W/musl" 2>/dev/null; tar -xzf "$W/libgcc.apk" -C "$W/libgcc" 2>/dev/null
install -m 0755 "$W/musl/lib/ld-musl-x86_64.so.1" "$OUT/lib/ld-musl-x86_64.so.1"
install -m 0755 "$W/musl/lib/ld-musl-x86_64.so.1" "$OUT/lib/libc.so"
install -m 0644 "$W/libgcc/usr/lib/libgcc_s.so.1" "$OUT/lib/libgcc_s.so.1"
# the names rust-lld links proc macros against (-lc -lgcc_s); copies, not links (a package holds none)
install -m 0644 "$W/libgcc/usr/lib/libgcc_s.so.1" "$OUT/lib/libgcc_s.so"

# 3) every dynamic program of the toolchain gets the loader at <prefix> (only the loader: patchelf
#    breaks rust-lld when it also rewrites the search path; the Code-Werkstatt sets
#    LD_LIBRARY_PATH=<prefix>/lib, rustc and cargo find lib/ through their own $ORIGIN/../lib);
#    the building machine's `strip` takes the debug information out (it is not needed to build)
while IFS= read -r f; do
  if patchelf --print-interpreter "$f" >/dev/null 2>&1; then
    patchelf --set-interpreter "$PREFIX/lib/ld-musl-x86_64.so.1" "$f"
  fi
  strip --strip-debug "$f" 2>/dev/null || true
done < <(find "$OUT/bin" "$OUT/lib" -type f \( -perm -u+x -o -name '*.so' \) ! -name 'ld-musl*' ! -name 'libc.so' ! -name 'libgcc_s*' ! -name '*.rlib')

# 4) the app SDK: the crates of this repository a workshop app may use, with their path
#    dependencies, in the repository's own layout (so `path = "../.."` stays right), the assets
#    they include, and a workspace of their own; tests, benches and examples are left out.
SDK="$OUT/sdk"; mkdir -p "$SDK"
CRATES=$(cargo metadata --format-version 1 --no-deps --locked | python3 tools/werkstatt/sdk-crates.py ultar-ui ultar-surface ultar-i18n)
cp -r assets "$SDK/assets"
for dir in $CRATES; do
  python3 tools/werkstatt/sdk-crates.py --copy "$dir" "$SDK/$dir"
done
# the template app joins the workspace only to vendor what it needs
mkdir -p "$SDK/werkstatt-app/src"
cp apps/ultar-codewerk/vorlage/lib.rs "$SDK/werkstatt-app/src/lib.rs"
cp apps/ultar-codewerk/vorlage/main.rs "$SDK/werkstatt-app/src/main.rs"
python3 tools/werkstatt/sdk-crates.py --app "$SDK/werkstatt-app/Cargo.toml"
python3 tools/werkstatt/sdk-crates.py --workspace "$SDK/Cargo.toml" $CRATES werkstatt-app
cp Cargo.lock "$SDK/Cargo.lock"
(cd "$SDK" && cargo vendor --quiet vendor >/dev/null 2>"$W/vendor.log") || { cat "$W/vendor.log"; fail "cargo vendor"; }
rm -rf "$SDK/werkstatt-app" "$SDK/target" "$SDK/Cargo.lock"
python3 tools/werkstatt/sdk-crates.py --workspace "$SDK/Cargo.toml" $CRATES
# the launcher unpacks at most 1 GiB and 8192 entries per app (ultar-pkg PayloadLimits::APP)
size=$(du -sb "$OUT" | cut -f1); entries=$(find "$OUT" | wc -l)
[ "$size" -lt 900000000 ] && [ "$entries" -lt 7500 ] || fail "too large for an app: $size bytes, $entries entries"
echo "MAKE-RUST: OK $(du -sh "$OUT" | cut -f1), $entries entries in $OUT (loader at $PREFIX/lib)"
