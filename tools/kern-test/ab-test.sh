#!/usr/bin/env bash
# A/B gate: the whole start chain with the real updater, in QEMU (OVMF).
#   install (ultar-install-headless under the service manager, A/B layout) → start slot A → offline update to B (ultar-updated + uupdate,
#   .uup from a stick) → restart into B (trial) → confirm → C: kernel panics, given up after its 3 attempts →
#   D: never confirms, given up after its 3 attempts → E: power loss while staging and applying (several
#   points), then confirmed → F: power loss while the loader writes the slot table (6 cuts) → the device
#   starts the slot the table names → H: a bundle changed after signing, one signed by an untrusted key and an older
#   one (below the floor) are refused and leave the slot table as it was → I: power loss in the trial start, while it is
#   confirmed and while the floor is raised, from a log of every write (reordered as a write cache may). Loader time: median over all starts < 50 ms.
#   The updater runs as ultar-init starts it from the shipped updated.toml (ab-agent: user 841, only the right
#   raw_device, system call filter app; SECURITY-AUDIT S-09, plan 5.6).
#   Verified start (OFFEN-PLAN 7.3/7.5): every system image carries a verity area signed with the open development
#   key (laboratory kernel, feature verity-labor) and its root is in the manifest: each slot starts "geprueft"; a
#   changed block of the running slot reads as EIO; G (a block changed after signing) fails its 3 trial starts and
#   the device falls back; D (never confirmed) is ended each time by the TCO watchdog after ULTAR_PROBE_S.
# Verdict line: "AB-TEST: ALLES OK (<n> checks)" or "AB-TEST: FEHLER …". Exit code 0 only when all passed.
# Needs: rustc/cargo 1.97 (+ rust-src), qemu-system-x86, ovmf, mtools, dosfstools, e2fsprogs, python3.
# AB_WORK=<dir>: where the run's own fresh work directory is made (default $TMPDIR or /tmp); it is removed
# at the end unless AB_KEEP=1 (then the serial log of every start is in <work>/serial.log).
set -euo pipefail
cd "$(dirname "$0")/../.."
# every tool is required: a missing one is an error, not a skipped step
for tool in qemu-system-x86_64 mke2fs debugfs dumpe2fs e2fsck mkfs.vfat mcopy mmd python3 cargo; do
  command -v "$tool" >/dev/null || { echo "AB-TEST: FEHLER (tool missing: $tool)"; exit 1; }
done
for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_VARS_4M.fd; do
  [ -f "$f" ] || { echo "AB-TEST: FEHLER (firmware missing: $f)"; exit 1; }
done
ROOT=$PWD
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export CARGO_INCREMENTAL=0
mkdir -p "${AB_WORK:-${TMPDIR:-/tmp}}"
W=$(mktemp -d "${AB_WORK:-${TMPDIR:-/tmp}}/ab-test.XXXXXX")
cleanup() { [ -n "${AB_KEEP:-}" ] || rm -rf "$W"; }
trap cleanup EXIT

# 1) Programs: kernel, kernel that panics, loader, updater, agent
# kernel and loader are separate workspaces with their own target directories
# laboratory kernel of the verified start (trusts the development key the images are signed with); a short trial
# deadline and watchdog time-out so that the hang of D is ended within minutes (bootslot.rs, wachhund.rs)
export ULTAR_PROBE_S=${ULTAR_PROBE_S:-200} ULTAR_WDT_S=${ULTAR_WDT_S:-20}
# ... with the console of the kernel tests, through which the gate drives the installed system (feature konsole)
KERN_KONSOLE=1 KERN_FEATURES=verity-labor env -u CARGO_TARGET_DIR bash scripts/build-kern.sh >"$W/build-kern.log" 2>&1 \
  || { tail -20 "$W/build-kern.log"; echo "AB-TEST: FEHLER (kernel build)"; exit 1; }
KERN=kernel/ultar-kern/target/konsole/ultar-kern.efi
cp "$KERN" "$W/kernel.efi"
# The broken release: a copy of the kernel source with one panic right after the clock is set up
# (the product source has no such hook)
# It is kept in AB_KPANIC_DIR (default target/ab-kpanic) with its own target/: the sources are copied with their
# times, so a runner that keeps target/ rebuilds only the patched kernel crate, not every dependency.
KP=${AB_KPANIC_DIR:-$ROOT/target/ab-kpanic}
# copies directory $1 to $2 with file times, $2/target stays (what was removed from $1 goes from $2 too)
copy_kept() {
  mkdir -p "$2"
  find "$2" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
  tar -C "$1" --exclude=./target -cf - . | tar -C "$2" -xpf -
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
( cd "$KP/kernel/ultar-kern" && env -u CARGO_TARGET_DIR RUSTC_BOOTSTRAP=1 cargo build --release -q --features verity-labor >"$W/kpanic-build.log" 2>&1 ) \
  || { tail -20 "$W/kpanic-build.log"; echo "AB-TEST: FEHLER (the kernel that panics did not build)"; exit 1; }
cp "$KP/kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi" "$W/kernel-panic.efi"
# laboratory loader: it starts only kernels with a start-image signature and trusts the development key they are
# signed with below (P3.2/P3.5, docs/archiv/integration/boot-ab.md)
( cd kernel/ultar-loader && env -u CARGO_TARGET_DIR RUSTC_BOOTSTRAP=1 cargo build --release -q --features labor )
cp kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi "$W/loader.efi"
UT=${CARGO_TARGET_DIR:-target}
RUSTFLAGS="-C target-feature=+crt-static" CARGO_PROFILE_RELEASE_DEBUG=0 cargo build --release -q \
  --target x86_64-unknown-linux-gnu -p ultar-update -p ab-agent --bins
# the installation: the service manager and the installer without a screen (same wizard and engine as
# ultar-installer-ui), both static like the programs above
RUSTFLAGS="-C target-feature=+crt-static" CARGO_PROFILE_RELEASE_DEBUG=0 cargo build --release -q \
  --target x86_64-unknown-linux-gnu -p ultar-init -p ultar-installer-ui --bin ultar-init --bin ultar-install-headless
BIN=$UT/x86_64-unknown-linux-gnu/release
SIGN=$BIN/uupdate-sign
# the build step of the verified start (hash tree, verity.conf) and the laboratory signature
cargo build --release -q -p ultar-verity --features werkzeug --bin uverity-mk
MK=$UT/release/uverity-mk
# start-image signatures with the development key: both kernels (slot images, also inside the updates) and the
# rescue image on the start partition (the same kernel, signed as RESCUE.EFI)
cp "$W/kernel.efi" "$W/rescue.efi"
for k in kernel kernel-panic; do
  "$MK" kern-sign --image "$W/$k.efi" --role kernel --version 0 --key system/core/ultar-secure/keys/verity-dev.secret >/dev/null
done
"$MK" kern-sign --image "$W/rescue.efi" --role rescue --version 0 --key system/core/ultar-secure/keys/verity-dev.secret >/dev/null

# 2) Keys and system images (ext4): A 0.7.0 (factory), B 0.8.0, C 0.9.0 (kernel panics), D 0.10.0, E 0.11.0
"$SIGN" keygen --secret "$W/release.secret" --public "$W/release.ed25519" --lang en >/dev/null
# `mke2fs -d` keeps the owners of the source files: the images must not depend on who builds them
# (a CI runner is not root; the data partition's /data/ultar must be root's and passable: the updater, user
# 841, reaches its state directory /data/ultar/update through it, which ab-agent hands to 841 as init does)
root_owned() { # image source-dir
  local cmds; cmds=$(mktemp)
  { printf 'sif / uid 0\nsif / gid 0\n'
    ( cd "$2" && find . -mindepth 1 | sed 's|^\.||' ) | while read -r p; do printf 'sif %s uid 0\nsif %s gid 0\n' "$p" "$p"; done
  } > "$cmds"
  debugfs -w -f "$cmds" "$1" >/dev/null 2>&1
  rm -f "$cmds"
  [ "$(debugfs -R 'stat /' "$1" 2>/dev/null | sed -n 's/.*User: *\([0-9]*\).*/\1/p')" = 0 ] || { echo "AB-TEST: FEHLER (owners of $1)"; exit 1; }
}
# The medium's system (A) carries the installation: its marker asks for the service manager (session=init,
# the kernel then names the profile `installer`), which starts ultar-install-headless as the installer's
# user (840) with the right raw_device - exactly what the graphical installer runs with. The spec names the
# target twice (disk, erase): the confirmation the erase box is in the graphical installer. Installed, the
# same tree starts no session (no system language), so the gate drives it through the kernel console.
installer_session() { # root directory of the system tree
  mkdir -p "$1/sbin" "$1/etc/ultar/services" "$1"/{run,proc,sys,dev,root,home,var,media}
  cp "$BIN/ultar-init" "$1/sbin/"; cp "$BIN/ultar-install-headless" "$1/usr/bin/"
  strip "$1/sbin/ultar-init" "$1/usr/bin/ultar-install-headless" 2>/dev/null || true
  cp rootfs/etc/ultar/init.toml rootfs/etc/ultar/ids.toml "$1/etc/ultar/"
  printf 'init\n' > "$1/etc/ultar/session"
  cat > "$1/etc/ultar/services/install-headless.toml" <<'SERVICE'
exec = "/usr/bin/ultar-install-headless"
args = ["--source", "/dev/ultar/medium", "--disks-dir", "/dev/ultar/disk", "--spec", "/etc/ultar/install-headless.conf"]
oneshot = true
console = true
# Identity and rights: the installer's own user and group (840), nothing else.
# right raw_device: the whole-disk nodes (with the installer's identity).
user = 840
rights = ["raw_device"]
restart = "never"

[profiles]
installer = "start"

[cgroup]
"memory.max" = "512M"
"pids.max" = "16"
SERVICE
  cat > "$1/etc/ultar/install-headless.conf" <<'SPEC'
# test medium of the A/B gate (tools/kern-test/ab-test.sh): the account is never used
disk = nvme0n1
erase = nvme0n1
lang = en
keyboard = us
timezone = UTC
user = abtest
device = ab-test
password = ab-test-24680135792
SPEC
}
system() { # name version index [size]
  local R=$W/root-$1
  mkdir -p "$R/bin" "$R/usr/bin" "$R/etc/ultar/update-keys" "$R/data" "$R/tmp"
  cp "$BIN/ab-agent" "$R/bin/"; cp "$BIN/ultar-updated" "$BIN/uupdate" "$R/usr/bin/"
  cp "$W/release.ed25519" "$R/etc/ultar/update-keys/"
  printf '%s %s\n' "$1" "$2" > "$R/etc/ultar/release"
  cat > "$R/etc/ultar/update.conf" <<CONF
device=vm
arch=x86_64
edition=desktop
version=$2
rollback_index=$3
roles=kernel,system
partition_dir=/dev/ultar/part
running_slot_file=/proc/ultar/boot_slot
state_dir=/data/ultar/update
keys_dir=/etc/ultar/update-keys
admin=system.settings
offline_root=/media
reserve_mib=1
health_service=none
CONF
  # the gate drives the installed system through the test kernel's console; on an installed system that is open
  # only with developer access (shell::console_open, tools/kern-test/konsole-zu.sh)
  printf '# developer access on (test system)\n' > "$R/etc/ultar/entwickler"
  # a file the gate changes on the disk to see EIO (64 KiB of a pattern it finds again)
  python3 -c "import sys; sys.stdout.write('VERITY-PROBE-$1 ' * 4096)" > "$R/verity-probe"
  # B carries 32 MiB of random bytes, the data partition the same file: read throughput with and without verity
  [ "$1" != b ] || cp "$W/verity-mess" "$R/verity-mess"
  [ "$1" != a ] || installer_session "$R"
  mke2fs -q -t ext4 -L "system-$1" -d "$R" "$W/sys-$1.ext4" "${4:-16M}"
  root_owned "$W/sys-$1.ext4" "$R"
  # verity area: hash tree + verity.conf with the image's version, signed with the development key
  UVERITY_MK=$MK bash tools/release/mkverity.sh "$W/sys-$1.ext4" "$3" --sign-lab >/dev/null \
    || { echo "AB-TEST: FEHLER (verity area of $1)"; exit 1; }
  rm -rf "$R"
}
head -c 32M /dev/urandom >"$W/verity-mess"
# B is larger than one written file may be on the Ultar kernel (64 MiB): the updater stages it in
# segments (A is the medium's system: the installer makes each system slot twice its size)
system a 0.7.0 1 64M; system b 0.8.0 2 100M; system c 0.9.0 3; system d 0.10.0 4; system e 0.11.0 5; system f 0.12.0 6 ; system g 0.13.0 7; system i 0.14.0 8
# G: one block of its root directory's inode table changed after signing (as on a manipulated disk): the
# manifest is made over the changed image, the updater installs it, the kernel refuses the block at start
G_AT=$(debugfs -R 'imap <2>' "$W/sys-g.ext4" 2>/dev/null | sed -n 's/.*located at block \([0-9]*\), offset \(0x[0-9a-f]*\).*/\1 \2/p')
G_BS=$(dumpe2fs -h "$W/sys-g.ext4" 2>/dev/null | sed -n 's/^Block size: *//p')
[ -n "$G_AT" ] && [ -n "$G_BS" ] || { echo "AB-TEST: FEHLER (inode table of G)"; exit 1; }
python3 - "$W/sys-g.ext4" "$G_BS" $G_AT <<'PY2'
import sys
at = int(sys.argv[3]) * int(sys.argv[2]) + int(sys.argv[4], 16) + 0x10  # inside the root directory's inode
f = open(sys.argv[1], "r+b"); f.seek(at); b = f.read(1); f.seek(at); f.write(bytes([b[0] ^ 0x5a]))
PY2
NOW=$(date +%s)
bundle() { # name version index kernel
  local M=$W/m-$1
  "$SIGN" manifest --out "$M.txt" --version "$2" --rollback-index "$3" --channel stable --edition desktop \
    --arch x86_64 --devices vm --min-version 0.7.0 --notes-key update.notes.generic \
    --created $((NOW - 3600)) --expires $((NOW + 30 * 86400)) \
    --payload "kernel=$4" --payload "system=$W/sys-$1.ext4:$("$MK" root --image "$W/sys-$1.ext4")" --lang en >/dev/null
  "$SIGN" sign --manifest "$M.txt" --key "$W/release.secret" --out "$M.sig" --lang en >/dev/null
  "$SIGN" bundle --signed "$M.sig" --out "$W/$1.uup" --payload "kernel=$4" --payload "system=$W/sys-$1.ext4" --lang en >/dev/null
}
bundle b 0.8.0 2 "$W/kernel.efi"; bundle c 0.9.0 3 "$W/kernel-panic.efi"
bundle d 0.10.0 4 "$W/kernel.efi"; bundle e 0.11.0 5 "$W/kernel.efi"; bundle f 0.12.0 6 "$W/kernel.efi"; bundle g 0.13.0 7 "$W/kernel.efi"; bundle i 0.14.0 8 "$W/kernel.efi"
# H (OFFEN-PLAN 7.26 d): bundles the updater must refuse – x: g with one byte of its payload changed after signing;
# y: g's manifest signed by a key the device does not trust; the older b again (below the floor) needs no file of its own
cp "$W/g.uup" "$W/x.uup"
python3 - "$W/x.uup" <<'PY3'
import os, sys
f = open(sys.argv[1], "r+b"); n = os.path.getsize(sys.argv[1]); f.seek(n - 4096); b = f.read(1); f.seek(n - 4096); f.write(bytes([b[0] ^ 0x01]))
PY3
"$SIGN" keygen --secret "$W/fremd.secret" --public "$W/fremd.ed25519" --lang en >/dev/null
"$SIGN" sign --manifest "$W/m-g.txt" --key "$W/fremd.secret" --out "$W/m-y.sig" --lang en >/dev/null
"$SIGN" bundle --signed "$W/m-y.sig" --out "$W/y.uup" --payload "kernel=$W/kernel.efi" --payload "system=$W/sys-g.ext4" --lang en >/dev/null

# 3) Installation medium (GPT): installer, start partition with the loader, kernel, system, data
truncate -s 16M "$W/install.fat"; mkfs.vfat -n ULTAR-INST "$W/install.fat" >/dev/null
mmd -i "$W/install.fat" ::/EFI ::/EFI/BOOT; mcopy -i "$W/install.fat" "$W/kernel.efi" ::/EFI/BOOT/BOOTX64.EFI
printf 'Ultar OS installation medium\nsession=init\n' > "$W/marker"; mcopy -i "$W/install.fat" "$W/marker" ::/ultar-installer
truncate -s 16M "$W/esp.fat"; mkfs.vfat -n ULTAR-EFI "$W/esp.fat" >/dev/null
mmd -i "$W/esp.fat" ::/EFI ::/EFI/BOOT ::/EFI/ULTAR ::/ultar; mcopy -i "$W/esp.fat" "$W/loader.efi" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$W/esp.fat" "$W/rescue.efi" ::/EFI/ULTAR/RESCUE.EFI
printf 'Ultar OS\n' > "$W/inst"; mcopy -i "$W/esp.fat" "$W/inst" ::/ultar/installiert
mkdir -p "$W/data-root/ultar"; cp "$W/verity-mess" "$W/data-root/verity-mess"; mke2fs -q -t ext4 -L ultar-data -d "$W/data-root" "$W/data.ext4" 256M
root_owned "$W/data.ext4" "$W/data-root"; rm -rf "$W/data-root"
python3 tools/kern-test/gptimg.py "$W/medium.img" "ULTAR-INSTALL:esp:$W/install.fat" "ULTAR-EFI:linux:$W/esp.fat" \
  "ultar-kernel:raw:$W/kernel.efi" "ultar-compat:linux:$W/sys-a.ext4" "ultar-data:linux:$W/data.ext4"
python3 tools/release/esp-park.py "$W/medium.img" hide >/dev/null
# 4) The stick with the offline bundles (FAT32, no partition table)
rm -f "$W/stick.img"; truncate -s 512M "$W/stick.img"; mkfs.vfat -F 32 -n UPDATES "$W/stick.img" >/dev/null
mcopy -i "$W/stick.img" "$W/b.uup" "$W/c.uup" "$W/d.uup" "$W/e.uup" "$W/f.uup" "$W/g.uup" "$W/i.uup" "$W/x.uup" "$W/y.uup" ::/
rm -f "$W"/sys-*.ext4 "$W"/*.fat "$W/data.ext4"

# 5) The runs in QEMU
ULTAR_PROBE_S=$ULTAR_PROBE_S ULTAR_WDT_S=$ULTAR_WDT_S python3 tools/kern-test/abtest.py "$W"
