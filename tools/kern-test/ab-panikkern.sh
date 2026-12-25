#!/usr/bin/env bash
# The broken release of the A/B gate (ab-test.sh, update C): a copy of the kernel's source with one panic right after the
# clock is set up – the product source has no such hook.   ab-panikkern.sh <ultar-kern.efi>
# The copy is kept in AB_KPANIC_DIR (default target/ab-kpanic) with its own target/: the sources are copied with their
# times, so a runner that keeps target/ rebuilds only the patched kernel crate, not every dependency.
set -euo pipefail
cd "$(dirname "$0")/../.."
AUS=${1:?usage: ab-panikkern.sh <ultar-kern.efi>}
[ -d /usr/lib/rust-1.97/bin ] && [ "${RUST_PAKET:-1}" != 0 ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
KP=${AB_KPANIC_DIR:-$PWD/target/ab-kpanic}
LOG=$(mktemp); trap 'rm -f "$LOG"' EXIT
# copies directory $1 to $2 with file times, $2/target stays (what was removed from $1 goes from $2 too)
copy_kept() {
  mkdir -p "$2"
  find "$2" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
  # not the ring-3 programs: another build may write them right now, and the kernel holds none of them
  tar -C "$1" --exclude=./target --exclude=./user -cf - . | tar -C "$2" -xpf -
}
find "$KP" -mindepth 1 -maxdepth 1 ! -name kernel ! -name drivers ! -name system ! -name platform 2>/dev/null \
  -exec rm -rf {} + || true
mkdir -p "$KP/kernel" "$KP/assets"
copy_kept kernel/ultar-kern "$KP/kernel/ultar-kern"
cp -a assets/fonts assets/brand "$KP/assets/"   # the kernel draws the brand mark (ultar-brand, feature bitmaps)
# every path dependency of the kernel, read from its manifest (a new one - the Intel GT and NPU
# drivers - was missing from a fixed list: the copy did not build and the gate ended without a word)
# and of the loader, whose library the kernel uses (kernel/ultar-loader)
copy_kept kernel/ultar-loader "$KP/kernel/ultar-loader"
for dep in $(sed -n 's/.*path = "\.\.\/\.\.\/\([^"]*\)".*/\1/p' kernel/ultar-kern/Cargo.toml kernel/ultar-loader/Cargo.toml | sort -u); do
  copy_kept "$dep" "$KP/$dep"
done
# files the dependencies build in (ultar-verity: the release key and the development key)
mkdir -p "$KP/rootfs/etc/ultar" "$KP/system/core/ultar-secure"
rm -rf "$KP/rootfs/etc/ultar/update-keys" "$KP/system/core/ultar-secure/keys"
cp -a rootfs/etc/ultar/update-keys "$KP/rootfs/etc/ultar/"; cp -a system/core/ultar-secure/keys "$KP/system/core/ultar-secure/"
# the repository's toolchain (rust-toolchain.toml), as for the product kernel: outside the repository rustup's
# default toolchain would build the copy (without rust-src on some hosts)
cp -p rust-toolchain.toml "$KP/"
python3 - "$KP/kernel/ultar-kern/src/main.rs" <<'PY'
import sys
p = sys.argv[1]; s = open(p).read()
anchor = "        bootslot::report();\n"
assert anchor in s
open(p, "w").write(s.replace(anchor, anchor + '        panic!("ab-test-panic: kernel built to fail its start");\n', 1))
PY
( cd "$KP/kernel/ultar-kern" && env -u CARGO_TARGET_DIR RUSTC_BOOTSTRAP=1 cargo build --release -q --features verity-labor >"$LOG" 2>&1 ) \
  || { tail -20 "$LOG"; echo "ab-panikkern: FEHLER (the kernel that panics did not build)"; exit 1; }
cp "$KP/kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi" "$AUS"
