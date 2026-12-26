#!/usr/bin/env bash
# The whole life of an installation on ONE disk, with ONE firmware variable store (Secure Boot on, laboratory keys) and
# ONE TPM (swtpm), as on a device (OFFEN-PLAN 7.29 d; docs/archiv/integration/installer-boot.md, "Life cycle test"):
#   installation from the medium (data encrypted, PIN) -> first start: account, key sealed in the TPM -> the person's
#   files -> update N to N+1 -> trial start, confirmed -> floor raised -> a broken update, three trials, return by
#   itself -> the older release N-1 refused -> both system slots damaged: rescue image -> repair from a medium
#   (an older medium refused) -> the system starts again, the files have the same SHA-256, e2fsck finds nothing.
# The services are the shipped ones (ultar-init, logd, bus, settingsd, devd, firstboot, updated); the person and the
# administrator are the test program lebenslauf (tools/kern-test/ab-agent) with the orders of each start on a stick.
# TEIL=fehler runs the faults of the installation instead (installer-fehler.py: power cuts, failing and too small
# disks, a pulled medium, a repair cut off); TEIL=alles both. TEIL=geraet: the dry run of the device check
# (tools/geraet-lebenszyklus) – its package, its two scripts and its check script against image files and QEMU.
# Verdict lines: "ok / FAIL" per step, then "LEBENSZYKLUS: ALLES OK (<n> checks)", "INSTALLER-FEHLER: ALLES OK (...)".
# Needs: rustc/cargo 1.97 (+ rust-src), qemu-system-x86, ovmf, swtpm, mtools, dosfstools, e2fsprogs, python3, openssl,
# sbsigntool, python3-virt-firmware. With a usable /dev/kvm the machines run with KVM (LZ_KVM=0: pure emulation).
# LZ_WORK=<dir>: where the run's work directory is made; LZ_KEEP=1 keeps it (serial log of every start in <work>/log).
# LZ_STOERUNG=daten changes one block of the person's data on the disk before the last start: the run must then FAIL
# (counter check of the test itself).
set -euo pipefail
cd "$(dirname "$0")/../.."
fail() { echo "LEBENSZYKLUS: FEHLER ($*)"; exit 1; }
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export CARGO_INCREMENTAL=0
for tool in qemu-system-x86_64 swtpm mkfs.vfat mcopy mmd mke2fs debugfs e2fsck python3 cargo openssl sbsign virt-fw-vars; do
  command -v "$tool" >/dev/null || fail "tool missing: $tool"
done
BB=$(bash scripts/static-busybox.sh); [ -n "$BB" ] || fail "static busybox missing"
for f in /usr/share/OVMF/OVMF_CODE_4M.secboot.fd /usr/share/OVMF/OVMF_VARS_4M.fd; do [ -f "$f" ] || fail "firmware missing: $f"; done
mkdir -p "${LZ_WORK:-${TMPDIR:-/tmp}}"
W=$(mktemp -d "${LZ_WORK:-${TMPDIR:-/tmp}}/lebenszyklus.XXXXXX")
cleanup() { [ -n "${LZ_KEEP:-}" ] || rm -rf "${W:?}"; }
trap cleanup EXIT
mkdir -p "$W/log"
T0=$SECONDS

# 1) Programs: laboratory kernel and loader (they trust the development key), the shipped services, the test program
step() { "$@" >"$W/build.log" 2>&1 || { tail -20 "$W/build.log"; fail "build: $*"; }; }
KERN_FEATURES=verity-labor step env -u CARGO_TARGET_DIR bash scripts/build-kern.sh
LOADER_FEATURES=labor step env -u CARGO_TARGET_DIR bash scripts/build-loader.sh
KERNEL=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
LOADER=kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi
PROGRAMS="ultar-init ultar-busd ultar-logd ultar-settingsd ultar-devd ultar-updated uupdate ultar-firstboot ultar-install-headless lebenslauf"
SERVICES="logd bus settingsd devd firstboot updated"; MORE=()
# the device check also brings a model pack on its stick (OFFEN-PLAN 5.14c)
[ "${TEIL:-zyklus}" != geraet ] || { PROGRAMS="$PROGRAMS ultar-modeld"; SERVICES="$SERVICES modeld"; MORE=(-p ultar-modeld); }
RUSTFLAGS="-C target-feature=+crt-static" CARGO_PROFILE_RELEASE_DEBUG=0 step cargo build --release --target x86_64-unknown-linux-gnu \
  -p ultar-init -p ultar-busd -p ultar-logd -p ultar-settingsd -p ultar-devd -p ultar-update -p ultar-installer-ui -p ab-agent "${MORE[@]}" --bins
UT=${CARGO_TARGET_DIR:-target}
BIN=$UT/x86_64-unknown-linux-gnu/release
for p in $PROGRAMS uupdate-sign; do [ -x "$BIN/$p" ] || fail "program missing: $BIN/$p"; done
step cargo build --release -p ultar-verity --features werkzeug --bin uverity-mk
MK=$UT/release/uverity-mk
DEV=system/core/ultar-secure/keys/verity-dev.secret
SBK=$W/sb
bash tools/secureboot/sb.sh lab-keys "$SBK" >/dev/null || fail "laboratory Secure Boot keys"
bash tools/secureboot/sb.sh vars "$SBK" "$W/vars.fd" >/dev/null || fail "variable store"
sbsig() { bash tools/secureboot/sb.sh sign "$SBK" "$1" "$2" >/dev/null || fail "Authenticode $2"; }
sbsig "$LOADER" "$W/loader.efi"
sbsig "$KERNEL" "$W/installer.efi"
for v in 1 2 3; do
  cp "$W/installer.efi" "$W/kernel-$v.efi"; cp "$W/installer.efi" "$W/rescue-$v.efi"
  "$MK" kern-sign --image "$W/kernel-$v.efi" --role kernel --version $v --key $DEV >/dev/null || fail "kernel signature"
  "$MK" kern-sign --image "$W/rescue-$v.efi" --role rescue --version $v --key $DEV >/dev/null || fail "rescue signature"
done
"$BIN/uupdate-sign" keygen --secret "$W/release.secret" --public "$W/release.ed25519" --lang en >/dev/null

# 2) System trees N (0.7.0), N+1 (0.8.0) and the broken 0.9.0; one tree is both the medium's system (profile installer)
# and the installed one (profile system)
root_owned() { # image source-dir: owners do not depend on who builds
  { printf 'sif / uid 0\nsif / gid 0\n'
    (cd "$2" && find . -mindepth 1 | sed 's|^\.||') | while read -r p; do printf 'sif %s uid 0\nsif %s gid 0\n' "$p" "$p"; done
  } >"$W/owners"
  debugfs -w -f "$W/owners" "$1" >/dev/null 2>&1
}
tree() { # version index
  local R=$W/root-$2 s
  mkdir -p "$R"/{bin,sbin,usr/bin,etc/ultar/services,etc/ultar/update-keys,data,tmp,run,root,home,var,proc,sys,dev,media,usr/lib/ultar/drivers}
  for p in $PROGRAMS; do cp "$BIN/$p" "$R/usr/bin/"; strip "$R/usr/bin/$p" 2>/dev/null || true; done
  mv "$R/usr/bin/ultar-init" "$R/sbin/"
  # the shell of the image: the device dry run's check script needs it (TEIL=geraet)
  cp "$BB" "$R/bin/busybox"; "$BB" --list >"$R/bin/.applets"
  for s in init.toml ids.toml bus-policy.toml; do cp "rootfs/etc/ultar/$s" "$R/etc/ultar/"; done
  cp -r rootfs/etc/ultar/trusted-keys "$R/etc/ultar/"
  cp "$W/release.ed25519" "$R/etc/ultar/update-keys/"
  chmod -R go-w "$R/etc/ultar" # a checkout made under umask 002: a key directory a group may write to is refused
  for s in $SERVICES; do cp "rootfs/etc/ultar/services/$s.toml" "$R/etc/ultar/services/"; done
  cat >"$R/etc/ultar/services/install-headless.toml" <<'SERVICE'
exec = "/usr/bin/ultar-install-headless"
args = ["--source", "/dev/ultar/medium", "--disks-dir", "/dev/ultar/disk", "--spec", "/boot/efi/ultar-install.conf"]
oneshot = true
console = true
# Identity and rights: the installer's own user and group (840), nothing else.
# right raw_device: the whole-disk nodes (with the installer's identity).
user = 840
rights = ["raw_device"]
restart = "never"

[profiles]
installer = "start"
SERVICE
  cat >"$R/etc/ultar/services/lebenslauf.toml" <<'SERVICE'
exec = "/usr/bin/lebenslauf"
args = ["--stick"]
oneshot = true
console = true
after = ["firstboot", "updated"]
# Identity: root with the right file_admin (test only): the administrator's bus socket is busd's (0600)
rights = ["file_admin"]
restart = "never"
SERVICE
  cat >"$R/etc/ultar/services/kontoliste.toml" <<'SERVICE'
exec = "/usr/bin/ultar-firstboot"
args = ["--list", "--auth-dir", "/data/ultar/auth"]
oneshot = true
console = true
after = ["firstboot"]
# Identity: root with the right file_admin (test only): the account file is authd's, mode 0600
rights = ["file_admin"]
SERVICE
  cat >"$R/etc/ultar/update.conf" <<CONF
device=pc-uefi
arch=x86_64
edition=desktop
version=$1
rollback_index=$2
roles=kernel,system
partition_dir=/dev/ultar/part
running_slot_file=/proc/ultar/boot_slot
state_dir=/data/ultar/update
keys_dir=/etc/ultar/update-keys
admin=system.admin
offline_root=/media
reserve_mib=1
health_service=settings
health_service=devices
CONF
  printf 'desktop\n' >"$R/etc/ultar/edition"; printf 'init\n' >"$R/etc/ultar/session"; printf 'en\n' >"$R/etc/ultar/sprache"
  printf 'ultar\n' >"$R/etc/hostname"; cp rootfs/etc/os-release "$R/etc/os-release"
  mke2fs -q -t ext4 -L ultar-compat -d "$R" "$W/sys-$2.ext4" "$(($(du -sm "$R" | cut -f1) * 13 / 10 + 16))M"
  root_owned "$W/sys-$2.ext4" "$R"
  UVERITY_MK=$MK bash tools/release/mkverity.sh "$W/sys-$2.ext4" "$2" --sign-lab >/dev/null || fail "verity area of $1"
}
tree 0.7.0 1; tree 0.8.0 2; tree 0.9.0 3
# the broken release: one block of its root directory's inode table changed after signing (as G in ab-test.sh)
AT=$(debugfs -R 'imap <2>' "$W/sys-3.ext4" 2>/dev/null | sed -n 's/.*located at block \([0-9]*\), offset \(0x[0-9a-f]*\).*/\1 \2/p')
BS=$(dumpe2fs -h "$W/sys-3.ext4" 2>/dev/null | sed -n 's/^Block size: *//p')
[ -n "$AT" ] && [ -n "$BS" ] || fail "inode table of the broken release"
python3 - "$W/sys-3.ext4" "$BS" $AT <<'PY'
import sys
at = int(sys.argv[3]) * int(sys.argv[2]) + int(sys.argv[4], 16) + 0x10
f = open(sys.argv[1], "r+b"); f.seek(at); b = f.read(1); f.seek(at); f.write(bytes([b[0] ^ 0x5a]))
PY
NOW=$(date +%s)
bundle() { # version index
  local M=$W/m-$2 K=$W/kernel-$2.efi S=$W/sys-$2.ext4
  "$BIN/uupdate-sign" manifest --out "$M.txt" --version "$1" --rollback-index "$2" --channel stable --edition desktop \
    --arch x86_64 --devices pc-uefi --min-version 0.7.0 --notes-key update.notes.generic --created $((NOW - 3600)) \
    --expires $((NOW + 30 * 86400)) --payload "kernel=$K" --payload "system=$S:$("$MK" root --image "$S")" --lang en >/dev/null
  "$BIN/uupdate-sign" sign --manifest "$M.txt" --key "$W/release.secret" --out "$M.sig" --lang en >/dev/null
  "$BIN/uupdate-sign" bundle --signed "$M.sig" --out "$W/$2.uup" --payload "kernel=$K" --payload "system=$S" --lang en >/dev/null
}
bundle 0.7.0 1; bundle 0.8.0 2; bundle 0.9.0 3

# 3) Installation media of N and N+1 (the spec is put on them by the test), the stick with the bundles
mkdir -p "$W/data-root/ultar"; mke2fs -q -t ext4 -L ultar-data -d "$W/data-root" "$W/data.ext4" 64M
root_owned "$W/data.ext4" "$W/data-root"
printf 'Ultar OS installation medium\nsession=init\n' >"$W/marker"; printf 'Ultar OS\n' >"$W/inst"; printf 'en\n' >"$W/lang"
for v in 1 2; do
  truncate -s 16M "$W/install-$v.fat"; mkfs.vfat -n ULTAR-INST "$W/install-$v.fat" >/dev/null
  mmd -i "$W/install-$v.fat" ::/EFI ::/EFI/BOOT; mcopy -i "$W/install-$v.fat" "$W/installer.efi" ::/EFI/BOOT/BOOTX64.EFI
  mcopy -i "$W/install-$v.fat" "$W/marker" ::/ultar-installer
  truncate -s 64M "$W/esp-$v.fat"; mkfs.vfat -F 32 -n ULTAR-EFI "$W/esp-$v.fat" >/dev/null
  mmd -i "$W/esp-$v.fat" ::/EFI ::/EFI/BOOT ::/EFI/ULTAR ::/ultar; mcopy -i "$W/esp-$v.fat" "$W/loader.efi" ::/EFI/BOOT/BOOTX64.EFI
  mcopy -i "$W/esp-$v.fat" "$W/rescue-$v.efi" ::/EFI/ULTAR/RESCUE.EFI
  mcopy -i "$W/esp-$v.fat" "$W/inst" ::/ultar/installiert; mcopy -i "$W/esp-$v.fat" "$W/lang" ::/ultar/sprache
  python3 tools/kern-test/gptimg.py "$W/medium-$v.img" "ULTAR-INSTALL:esp:$W/install-$v.fat" "ULTAR-EFI:linux:$W/esp-$v.fat" \
    "ultar-kernel:raw:$W/kernel-$v.efi" "ultar-compat:linux:$W/sys-$v.ext4" "ultar-data:linux:$W/data.ext4" >/dev/null
  python3 tools/release/esp-park.py "$W/medium-$v.img" hide >/dev/null
done
truncate -s $(($(du -cm "$W/1.uup" "$W/2.uup" "$W/3.uup" | tail -1 | cut -f1) + 64))M "$W/stick.img"; mkfs.vfat -F 32 -n UPDATES "$W/stick.img" >/dev/null
mcopy -i "$W/stick.img" "$W/1.uup" "$W/2.uup" "$W/3.uup" ::/
echo "note  built in $((SECONDS - T0)) s"

# 4) The runs
cp "$BIN/lebenslauf" "$W/lebenslauf"
T1=$SECONDS; rc=0
case "${TEIL:-zyklus}" in zyklus | alles) python3 tools/kern-test/lebenszyklus.py "$W" "$MK" || rc=1; echo "note  life cycle: $((SECONDS - T1)) s" ;; esac
T1=$SECONDS
case "${TEIL:-zyklus}" in fehler | alles) python3 tools/kern-test/installer-fehler.py "$W" "$MK" || rc=1; echo "note  faults: $((SECONDS - T1)) s" ;; esac
T1=$SECONDS
case "${TEIL:-zyklus}" in geraet) python3 tools/geraet-lebenszyklus/trockenlauf.py "$W" "$MK" "$BIN" || rc=1; echo "note  device dry run: $((SECONDS - T1)) s" ;; esac
exit $rc
