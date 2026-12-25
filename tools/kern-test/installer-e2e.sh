#!/usr/bin/env bash
# The graphical installation from A to Z (tools/kern-test/installer-e2e.py): an installation medium whose
# marker asks for the installer session (session=init: ultar-init with the profile installer, the compositor
# and ultar-installer-ui, no desktop), an empty second disk; the installer is driven by keys through the
# QEMU monitor (language -> … -> disk -> account -> summary -> install), then the installed disk starts alone
# and its first start creates the account the installer was given (ultar-firstboot).
# FERN=1: the remote installation instead (installer.toml --auto: a spec ultar-fern.conf on the medium, no key pressed,
# the target found by its old ultar-data, a second foreign disk untouched).
# G1=1 with FERN=1: the same on the disks of the test device (another system's NVMe first, the old Ultar NVMe second,
# the medium a USB stick with a further FAT partition) with the spec of the device check: data encrypted, TPM.
# USED=1: the target disk was in use before (old bytes everywhere).
# FEHLT=1 with FERN=1: the spec asks for a partition no disk has. The installer says so on the console, in ultar-fern.log
# on the medium and on step 1; Ctrl+Alt+Del restarts; started again, Cancel restarts too. No disk is written.
# ABSTURZ=1 with FERN=1: the installer is killed while it writes. init starts it again, and Cancel must not say that
# nothing was written.
# UNTER=1 with FERN=1: the TPM holds a rollback floor above the medium's version. The remote installation and the
# graphical installer both refuse the medium before anything is written.
# Verdict line: "INSTALLER: ALLES OK".
# BIN=<dir> with static ultar-init, ultar-busd, ultar-logd, ultar-devd, ultar-devd-seat, ultar-compositor,
# ultar-installer-ui and ultar-firstboot (else they are built here); KEEP_LOG=<dir> keeps the serial logs. Also from
# vorbau.sh, else built here: KERN_LAB=<efi>, LOADER_LABOR=<efi>, UVERITY_MK=<program>, HOST_BIN=<dir with ultar-modelpack>.
# Needs what make-vmware.sh needs (qemu-system-x86, ovmf, mtools, dosfstools, e2fsprogs, python3) and openssl.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export RUSTC_BOOTSTRAP=1
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
fail() { echo "INSTALLER: FEHLER ($*)"; exit 1; }
# laboratory kernel of the verified start: it trusts the open development key this test signs the system with
KERNEL=${KERN_LAB:-}
if [ -z "$KERNEL" ]; then
  KERN_FEATURES=verity-labor env -u CARGO_TARGET_DIR bash scripts/build-kern.sh >"$W/build-kern.log" 2>&1 || { tail -20 "$W/build-kern.log"; fail "kernel build"; }
  KERNEL=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
fi
# laboratory loader: trusts the development key the slot kernel and RESCUE.EFI are signed with below (P3.2/P3.5)
LOADER=${LOADER_LABOR:-}
if [ -z "$LOADER" ]; then
  LOADER_FEATURES=labor env -u CARGO_TARGET_DIR bash scripts/build-loader.sh >"$W/build-loader.log" 2>&1 || { tail -20 "$W/build-loader.log"; fail "loader build"; }
  LOADER=kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi
fi
PROGRAMS="ultar-init ultar-busd ultar-logd ultar-devd ultar-devd-seat ultar-compositor ultar-installer-ui ultar-firstboot"
if [ -z "${BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --target x86_64-unknown-linux-gnu \
    -p ultar-init -p ultar-busd -p ultar-logd -p ultar-devd -p ultar-compositor -p ultar-installer-ui --bins \
    >"$W/build-programs.log" 2>&1 || { tail -20 "$W/build-programs.log"; fail "program build"; }
  BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
for p in $PROGRAMS; do [ -x "$BIN/$p" ] || fail "program missing: $BIN/$p"; done

# The system tree: the same tree is the medium's live system (profile installer) and, copied by the
# installer, the installed system (profile system).
R=$W/root
mkdir -p "$R"/{bin,sbin,usr/bin,etc/ultar/services,data,tmp,run,root,home,var,proc,sys,dev,media}
cp "$BIN/ultar-init" "$R/sbin/"
for p in $PROGRAMS; do [ "$p" = ultar-init ] || { cp "$BIN/$p" "$R/usr/bin/"; strip "$R/usr/bin/$p" 2>/dev/null || true; }; done
strip "$R/sbin/ultar-init" 2>/dev/null || true
for f in init.toml ids.toml bus-policy.toml compositor-rights.toml devd-seat.toml; do cp "rootfs/etc/ultar/$f" "$R/etc/ultar/"; done
cp -r rootfs/etc/ultar/trusted-keys "$R/etc/ultar/"
# Step 8 › Assistant (boards InstallerModelTier, InstallerModelSource): a small model pack signed with a throw-away key
# on a "stick" below /media, its public key beside the trusted ones – in this test's tree only. The installer offers
# its size and the stick as the source; the choice goes into the selection record ([models]).
if [ -z "${HOST_BIN:-}" ]; then
  cargo build --release -p ultar-modelpack --bin ultar-modelpack >"$W/build-modelpack.log" 2>&1 \
    || { tail -20 "$W/build-modelpack.log"; fail "ultar-modelpack build"; }
  HOST_BIN=${CARGO_TARGET_DIR:-target}/release
fi
MP=$HOST_BIN/ultar-modelpack
openssl genpkey -algorithm ed25519 -out "$W/pack.pem" 2>/dev/null || fail "throw-away key"
openssl pkey -in "$W/pack.pem" -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n' >"$W/pack.key"
{ openssl pkey -in "$W/pack.pem" -pubout -outform DER | tail -c 32 | od -An -v -tx1 | tr -d ' \n'; echo; } \
  >"$R/etc/ultar/trusted-keys/e2e-model-test.ed25519"
# the tree takes the checkout's modes, and a key directory that a group may write to is refused as on a device: with a
# checkout made under umask 002 the installer saw no pack and went past its size page (ComponentsTier, runner `server`)
chmod -R go-w "$R/etc/ultar"
{ printf GGUF; head -c 1000000 /dev/urandom; } >"$W/e2e.gguf"
"$MP" make "$R/media/e2e-stick/ultar-models" --id e2e-mini --tier klein --version 1 --ram-mb 64 \
  --name-ar "نموذج التجربة" --name-en "Test model" --file "chat=$W/e2e.gguf=Apache-2.0" >/dev/null || fail "model pack"
"$MP" sign "$R/media/e2e-stick/ultar-models/e2e-mini.modelpack.toml" --key "$W/pack.key" || fail "model pack signature"
"$MP" find "$R/media" --trusted "$R/etc/ultar/trusted-keys" | grep -q '^pack e2e-mini ' || fail "the stick's pack is not found"
rm -f "$W/pack.pem" "$W/pack.key" "$W/e2e.gguf"
for s in logd bus devd seat compositor installer firstboot; do cp "rootfs/etc/ultar/services/$s.toml" "$R/etc/ultar/services/"; done
# test only: after the first start, list the accounts on the console
cat >"$R/etc/ultar/services/accountcheck.toml" <<'EOF'
exec = "/usr/bin/ultar-firstboot"
args = ["--list", "--auth-dir", "/data/ultar/auth"]
oneshot = true
console = true
after = ["firstboot"]
# Identity: root with the right file_admin, like firstboot (the account file is authd's, mode 0600, in a
# directory init made for firstboot; root without a right may not read it)
rights = ["file_admin"]
EOF
if [ "${ABSTURZ:-0}" = 1 ]; then # test only: kills the installer once, half a second after its first byte
  BB=$(bash scripts/static-busybox.sh); [ -n "$BB" ] || fail "static busybox missing"
  cp "$BB" "$R/bin/busybox"
  cat >"$R/etc/ultar/services/absturz.toml" <<'EOF'
exec = "/bin/busybox"
args = ["sh", "-c", "B=/bin/busybox; while ! [ -e /run/ultar/installer/writing ]; do $B usleep 50000; done; $B usleep 500000; $B kill -9 $($B pidof ultar-installer-ui); echo '[absturz] killed'"]
oneshot = true
console = true
rights = ["file_admin", "kill_any"]
[profiles]
installer = "start"
EOF
fi
printf 'desktop\n' >"$R/etc/ultar/edition"
printf 'init\n' >"$R/etc/ultar/session"
printf 'en\n' >"$R/etc/ultar/sprache"
printf 'ultar\n' >"$R/etc/hostname"
cp rootfs/etc/os-release "$R/etc/os-release"
awk -v P="$R/etc/passwd" -v G="$R/etc/group" '
  /^\[/ { sec = $0; next }
  /^[a-z][a-z0-9_-]* *= */ {
    name = $1; v = $0; sub(/^[^=]*= */, "", v); sub(/ *#.*$/, "", v)
    if (sec == "[users]") { uid[name] = v; order[++n] = name; gid[name] = v }
    else if (sec == "[groups]") { gid[name] = v; order[++n] = name }
    else if (sec == "[members]") { gsub(/[][" ]/, "", v); mem[name] = v }
  }
  END {
    printf "" > P; printf "" > G
    for (i = 1; i <= n; i++) {
      k = order[i]
      if (k in uid) print k ":x:" uid[k] ":" uid[k] ":" k ":" (k == "root" ? "/root:/bin/sh" : "/nonexistent:/bin/false") >> P
      print k ":x:" gid[k] ":" mem[k] >> G
    }
  }' rootfs/etc/ultar/ids.toml
root_owned() { # image source-dir
  local cmds; cmds=$(mktemp)
  { printf 'sif / uid 0\nsif / gid 0\n'
    (cd "$2" && find . -mindepth 1 | sed 's|^\.||') | while read -r p; do printf 'sif %s uid 0\nsif %s gid 0\n' "$p" "$p"; done
  } >"$cmds"
  debugfs -w -f "$cmds" "$1" >/dev/null 2>&1
  rm -f "$cmds"
}
SYS_MIB=$(($(du -sm "$R" | cut -f1) * 13 / 10 + 16))
mke2fs -q -t ext4 -L ultar-compat -d "$R" "$W/system.ext4" "${SYS_MIB}M"
root_owned "$W/system.ext4" "$R"
# verity area signed with the development key: the installer copies it into slot A, which then starts verified
bash tools/release/mkverity.sh "$W/system.ext4" 1 --sign-lab >"$W/mkverity.log" 2>&1 || { cat "$W/mkverity.log"; fail "verity area"; }
# start-image signatures with the development key (uverity-mk was built by mkverity.sh): the slot kernel the
# installer copies into slot A and the rescue image on the start partition
VMK=${UVERITY_MK:-${CARGO_TARGET_DIR:-target}/release/uverity-mk}
cp "$KERNEL" "$W/kernel-slot.efi"; cp "$KERNEL" "$W/rescue.efi"
"$VMK" kern-sign --image "$W/kernel-slot.efi" --role kernel --version 1 --key system/core/ultar-secure/keys/verity-dev.secret >/dev/null || fail "kernel signature"
"$VMK" kern-sign --image "$W/rescue.efi" --role rescue --version 1 --key system/core/ultar-secure/keys/verity-dev.secret >/dev/null || fail "RESCUE.EFI signature"
mkdir -p "$W/data-root/ultar"
mke2fs -q -t ext4 -L ultar-data -d "$W/data-root" "$W/data.ext4" 64M
root_owned "$W/data.ext4" "$W/data-root"
# installation medium: the marker asks for the graphical installer session
truncate -s 16M "$W/install.fat"; mkfs.vfat -n ULTAR-INST "$W/install.fat" >/dev/null
mmd -i "$W/install.fat" ::/EFI ::/EFI/BOOT; mcopy -i "$W/install.fat" "$KERNEL" ::/EFI/BOOT/BOOTX64.EFI
printf 'Ultar OS installation medium\nsession=init\n' >"$W/marker"; mcopy -i "$W/install.fat" "$W/marker" ::/ultar-installer
# the account's password of this run only (letters, digits, a dash – what the emulated keyboard types): made here,
# never a fixed one in the repository
export INSTALL_PW="${INSTALL_PW:-k$(od -An -N6 -tx1 /dev/urandom | tr -d ' \n')-Zx}"
# FERN=1: remote installation – the spec beside the marker (installer.toml --auto ultar-fern.conf); the target is the
# disk that holds an old ultar-data, a second foreign disk must stay as it is
if [ "${FERN:-0}" = 1 ]; then
  cat >"$W/fern.conf" <<SPEC
disk = *
erase = *
require = ultar-data
user = anas
full_name = Anas Kara
password = $INSTALL_PW
lang = en
keyboard = us
timezone = UTC
device = fern-test
ssh_key = ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl pc
ssh = on
SPEC
  # G1=1: the spec of the device check (encrypt = labor), whose first run on G1 stayed on step 1 (2026-12-23)
  if [ "${G1:-0}" = 1 ]; then
    python3 -c 'import re, sys
s = open("tools/geraet-lebenszyklus/vorbereiten.py").read()
print(eval(re.search(r"^SPEC = (\(.*?\))$", s, re.M | re.S).group(1)).format(pw=sys.argv[1]).replace("user = pruefer", "user = anas"), end="")' "$INSTALL_PW" >"$W/fern.conf"
  fi
  [ "${FEHLT:-0}" = 1 ] && sed -i 's/^require = .*/require = gibt-es-nicht/' "$W/fern.conf"
  mcopy -i "$W/install.fat" "$W/fern.conf" ::/ultar-fern.conf
  printf '%4096s' '' | mcopy -i "$W/install.fat" - ::/ultar-fern.log
fi
truncate -s 64M "$W/esp.fat"; mkfs.vfat -F 32 -n ULTAR-EFI "$W/esp.fat" >/dev/null
mmd -i "$W/esp.fat" ::/EFI ::/EFI/BOOT ::/EFI/ULTAR ::/ultar; mcopy -i "$W/esp.fat" "$LOADER" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$W/esp.fat" "$W/rescue.efi" ::/EFI/ULTAR/RESCUE.EFI
printf 'Ultar OS\n' >"$W/inst"; mcopy -i "$W/esp.fat" "$W/inst" ::/ultar/installiert
printf 'en\n' >"$W/lang"; mcopy -i "$W/esp.fat" "$W/lang" ::/ultar/sprache
MORE=()
if [ "${G1:-0}" = 1 ]; then # the device check's stick has a FAT partition for bundles and results
  truncate -s 300M "$W/pruef.fat"; mkfs.vfat -F 32 -n ULTAR-PRUEF "$W/pruef.fat" >/dev/null; mmd -i "$W/pruef.fat" ::/ultar-pruef
  MORE=("ULTAR-PRUEF:linux:$W/pruef.fat")
fi
python3 tools/kern-test/gptimg.py "$W/medium.img" "ULTAR-INSTALL:esp:$W/install.fat" "ULTAR-EFI:linux:$W/esp.fat" \
  "ultar-kernel:raw:$W/kernel-slot.efi" "ultar-compat:linux:$W/system.ext4" "ultar-data:linux:$W/data.ext4" "${MORE[@]}" >/dev/null
# the payload start partition parked: the firmware boot menu offers only the installer (tools/release/esp-park.py)
python3 tools/release/esp-park.py "$W/medium.img" hide >/dev/null
rm -rf "$R" "$W/data-root" "$W"/*.fat "$W"/*.ext4
truncate -s "${DISK_MIB:-2048}M" "$W/target.raw"
# USED=1: a disk that was in use. Everywhere 16 empty bytes, then 16 others – the pattern that the checksums of /data
# took for "never written", so that data was left out (device G1, 23.12.2026)
if [ "${USED:-0}" = 1 ]; then
  python3 -c 'import sys; b = (bytes(16) + b"\x41" * 16) * 32768; f = open(sys.argv[1], "r+b"); [f.write(b) for _ in range(int(sys.argv[2]))]' "$W/target.raw" "${DISK_MIB:-2048}"
fi
if [ "${FERN:-0}" = 1 ]; then
  # the old Ultar disk (only its partition names count) and a foreign disk with data
  truncate -s 1M "$W/part.bin"
  python3 tools/kern-test/gptimg.py "$W/target.raw" --size "${DISK_MIB:-2048}" "ULTAR-EFI:esp:$W/part.bin" "ultar-data:linux:$W/part.bin" >/dev/null
  python3 tools/kern-test/gptimg.py "$W/other.raw" --size 1024 "EFI system:esp:$W/part.bin" "root:linux:$W/part.bin" >/dev/null
  head -c 4M /dev/urandom | dd of="$W/other.raw" bs=1M seek=8 conv=notrunc status=none
  if [ "${G1:-0}" = 1 ]; then # Ubuntu as on G1: start partition, ext4 /boot, an LVM physical volume
    truncate -s 64M "$W/u-esp"; mkfs.vfat -F 32 "$W/u-esp" >/dev/null; mmd -i "$W/u-esp" ::/EFI ::/EFI/ubuntu
    truncate -s 64M "$W/u-boot"; mke2fs -q -t ext4 "$W/u-boot"
    truncate -s 256M "$W/u-lvm"; printf 'LABELONE\001\000\000\000\000\000\000\000\000\000\000\000\040\000\000\000LVM2 001' | dd of="$W/u-lvm" bs=512 seek=1 conv=notrunc status=none
    python3 tools/kern-test/gptimg.py "$W/other.raw" --size 1024 "EFI System Partition:esp:$W/u-esp" ":linux:$W/u-boot" ":linux:$W/u-lvm" >/dev/null
  fi
  export FERN="$W/other.raw"
fi
[ -z "${KEEP_LOG:-}" ] || mkdir -p "$KEEP_LOG"
PREFIX="${KEEP_LOG:-$W}/installer-e2e"
# a refused system call of a filtered service (installer, first start; plan 5.6) fails the run
LOGS=("$PREFIX-install.log" "$PREFIX-first.log" "$PREFIX-again.log")
if out=$(SMP="${SMP:-2}" timeout 3600 python3 tools/kern-test/installer-e2e.py "$W/medium.img" "$W/target.raw" "$PREFIX") \
  && ! grep -aqs "\[filter\].*verweigert" "${LOGS[@]}"; then
  echo "$out"; echo "INSTALLER: ALLES OK"
else
  echo "$out"; [ -f "$PREFIX-install.log" ] && grep -aE "\[installer-ui\]|\[installer\]|ultar-init.*(refused|exit|failed)|PANIK" "$PREFIX-install.log" | tail -25
  grep -ahs "\[filter\].*verweigert" "${LOGS[@]}" | head -5 || true
  echo "INSTALLER: FEHLER"; exit 1
fi
