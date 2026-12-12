#!/usr/bin/env bash
# Ultar OS, minimal edition without helper or language model, for the TV box MXQ Pro 4K 5G (Rockchip RK3128A,
# 32-bit ARMv7, board ZQ01F) on the box's own Android kernel (Linux 3.10.104), docs/integration/tv-box-rk3128.md:
#   out/tvbox/ultar-system.img   ext4 with the Ultar tree (ultar-init as /sbin/ultar-init)
#   out/tvbox/boot-ultar.img     the same ramdisk for the boot partition: with ultar-system.img written to the system
#                                partition in the loader mode Ultar replaces Android (tools/release/tvbox-flash.bat)
#   out/tvbox/recovery-ultar.img the recovery partition (Rockchip "KRNL" ramdisk): mounts userdata, loop-mounts
#                                /data/ultar-tv/system.img, moves on to ultar-init (switch_root)
# Android stays the normal start: `adb reboot recovery` (or the reset button at power-on) starts Ultar, a plain
# power cycle Android again. Install: tools/release/tvbox-install.sh (adb, root on the box).
# BIN=<dir> (with TOOL_BIN=<dir>) takes programs built elsewhere instead of step 1.
# WEB_BUNDLE=<ultar-web-bundle-armv7.tar.zst> puts the browser's full engine (WPE WebKit) into the image: the
# artefact of the workflow tvbox-web-host (tools/release/tvbox-web-bundle.sh); without it the reader engine.
# Needs: rustup toolchain 1.97.0 with target armv7-unknown-linux-gnueabihf, gcc-arm-linux-gnueabihf,
# e2fsprogs, cpio, gzip, python3; BUSYBOX_ARM=<static armhf busybox> (default: downloaded once from
# ports.ubuntu.com into out/tvbox/cache). Experimental: built here; see STAND.md for what ran on the box.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH=$PATH:/usr/sbin:/sbin
fail() { echo "BUILD-TVBOX: FEHLER ($*)"; exit 1; }
for tool in arm-linux-gnueabihf-gcc arm-linux-gnueabihf-g++ mke2fs debugfs cpio gzip python3 cargo file; do command -v "$tool" >/dev/null || fail "tool missing: $tool"; done
TARGET=armv7-unknown-linux-gnueabihf
TOOLCHAIN=${TOOLCHAIN:-1.97.0}
# through rustup when there is one (a cargo outside rustup knows no "+toolchain")
# (and with that toolchain's rustc, not one earlier on PATH without the ARMv7 standard library)
if command -v rustup >/dev/null; then
  CARGO=("$(rustup which --toolchain "$TOOLCHAIN" cargo)")
  RUSTC=$(rustup which --toolchain "$TOOLCHAIN" rustc); export RUSTC
else
  CARGO=(cargo)
fi
TDIR=${CARGO_TARGET_DIR:-target}-tvbox
W=out/tvbox; mkdir -p "$W/cache"

echo "== 1/4 programs for $TARGET (static)"
if [ -z "${BIN:-}" ]; then
export CC_armv7_unknown_linux_gnueabihf=arm-linux-gnueabihf-gcc CXX_armv7_unknown_linux_gnueabihf=arm-linux-gnueabihf-g++
export AR_armv7_unknown_linux_gnueabihf=arm-linux-gnueabihf-ar CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER=arm-linux-gnueabihf-gcc
CRATES="ultar-init ultar-luks ultar-unlock ultar-busd ultar-logd ultar-settingsd ultar-devd ultar-compositor ultar-auth ultar-desktop ultar-tv
  ultar-launcher ultar-sessiond ultar-powerd ultar-notifyd ultar-mediad ultar-captured ultar-volumed ultar-displayd ultar-accountd
  ultar-screend ultar-ident ultar-mesh ultar-settings ultar-files ultar-terminal ultar-images ultar-media ultar-web ultar-netd ultar-audiod"
args=(); for c in $CRATES; do args+=(-p "$c"); done
CARGO_TARGET_DIR=$TDIR RUSTFLAGS="-C target-feature=+crt-static -C target-cpu=cortex-a7" \
  "${CARGO[@]}" build --release --target $TARGET "${args[@]}" --bins >"$W/build.log" 2>&1 \
  || { grep -E '^error' -A6 "$W/build.log" | head -60; fail "program build"; }
BIN=$TDIR/$TARGET/release
CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-target} "${CARGO[@]}" build --release -p ultar-pkg --bins >"$W/host.log" 2>&1 \
  || { tail -20 "$W/host.log"; fail "host tools"; }
TOOL_BIN=${CARGO_TARGET_DIR:-target}/release
else
  BIN_GIVEN=1
  # BIN=<armv7 programs> TOOL_BIN=<host upkg-keygen/upkg-sign>: built elsewhere (e.g. with -Z build-std)
  TOOL_BIN=${TOOL_BIN:?TOOL_BIN: host programs upkg-keygen, upkg-sign}
fi

echo "== 2/4 system tree (minimal desktop edition)"
MINIMAL=1 TV=1 EDITION=desktop TREE_ONLY=1 BIN=$BIN TOOL_BIN=$TOOL_BIN LANG_CODE=${LANG_CODE:-ar} bash tools/vm/make-vmware.sh
R=out/vmware/UltarOS-v2-tree
[ -x "$R/sbin/ultar-init" ] || fail "tree without ultar-init"
file -L "$R/sbin/ultar-init" | grep -q "ARM, EABI5" || fail "ultar-init is not a 32-bit ARM program"
ln -sf sbin/ultar-init "$R/init"
# where the ramdisk leaves Android's userdata (holder of the system image) mounted
mkdir -p "$R/dev" "$R/proc" "$R/sys" "$R/run" "$R/tmp" "$R/data" "$R/android"
# the shell of the USB debug bridge (adbd runs /system/bin/sh): rootsh on userdata
mkdir -p "$R/system/bin" && ln -sf /android/ultar-tv/rootsh "$R/system/bin/sh"
# The box's framebuffer is the compositor's display (no DRM/KMS in Linux 3.10)
sed -i 's|^args = \[$|args = [\n    "--fb", "/dev/fb0",\n    "--allow-virtual-input", "ultar-tv-remote",|' "$R/etc/ultar/services/compositor.toml"
grep -q '"--fb", "/dev/fb0"' "$R/etc/ultar/services/compositor.toml" || fail "compositor.toml: --fb"
# the virtual remote of the USB door (tvkey, made by root only: /dev/uinput is 0600) reaches the compositor
grep -q '"ultar-tv-remote"' "$R/etc/ultar/services/compositor.toml" || fail "compositor.toml: tv remote"
sed -i 's/^virtual_allowed = \[\]$/virtual_allowed = ["ultar-tv-remote"]/' "$R/etc/ultar/devd-seat.toml"
grep -q '^virtual_allowed = \["ultar-tv-remote"\]$' "$R/etc/ultar/devd-seat.toml" || fail "devd-seat.toml: tv remote"
# ion for every user, as on Android: the video unit's decoder in the browser's pages takes its picture memory there
grep -q '^shared_ion' "$R/etc/ultar/devd-seat.toml" || echo 'shared_ion = true' >> "$R/etc/ultar/devd-seat.toml"
# Linux 3.10 of the box has no cgroup2 (memory/pids limits) and no Ultar kernel ("internet only"
# barrier): without accepting both, the launcher refuses every app - on 11.12.2026 the home screen
# showed no app (app-browser etc.: "the kernel lacks an isolation feature"). Apps from other
# systems still need everything (accept_missing never counts for them).
# On this Linux kernel there are no Ultar rights: a service that needs privileges keeps them only as root
# (root_on_linux, and --allow-root for its hardening). The box's log of 11.12.2026: the launcher as user 805
# saw ids, cell and net all missing (no app installed, the home screen empty); netd as 826 could configure
# nothing. Each stays in its own bus identity (its own socket), not more on the bus.
root_service() {
  local f="$R/etc/ultar/services/$1.toml"
  [ -f "$f" ] || fail "$1.toml missing"
  grep -q '^root_on_linux = true$' "$f" || sed -i '0,/^user = .*$/s//&\nroot_on_linux = true/' "$f"
  grep -q '"--allow-root"' "$f" || sed -i '0,/^args = \[$/s//args = [\n    "--allow-root",/' "$f"
  grep -q '^root_on_linux = true$' "$f" && grep -q '"--allow-root"' "$f" || fail "$1.toml: root on Linux"
}
root_service launcher
root_service netd
# Sound: the box's HDMI (and analog) output is ALSA card 0, device 0 (RK312X, i2s; Android's primary
# output, AUX_DIGITAL); /dev/snd is root-only on this kernel, so the sound server stays root too.
root_service audiod
sed -i 's|^    "--device", "/dev/ultar/pcm",$|    "--alsa-play", "/dev/snd/pcmC0D0p",\n    "--alsa-capture", "/dev/snd/pcmC0D0c",|' "$R/etc/ultar/services/audiod.toml"
grep -q '"--alsa-play", "/dev/snd/pcmC0D0p"' "$R/etc/ultar/services/audiod.toml" || fail "audiod.toml: ALSA card"
sed -i 's/^accept_missing = .*$/accept_missing = ["net", "groups", "net-guard", "cell"]/' "$R/etc/ultar/launcher.toml"
grep -q '^accept_missing = \["net", "groups", "net-guard", "cell"\]$' "$R/etc/ultar/launcher.toml" || fail "launcher.toml: accept_missing"

# names: every program reads the name servers netd writes (rootfs/etc/ultar/services/netd.toml)
ln -sfn /run/ultar/net/resolv.conf "$R/etc/resolv.conf"
mkdir -p "$R/var" && rm -rf "$R/var/tmp" && ln -sfn /data/tmp "$R/var/tmp"
# the browser's full engine, when given (docs/integration/wpe-engine.md): the browser starts it from
# /usr/lib/ultar/web as soon as it is there, else it keeps the reader engine
if [ -n "${WEB_BUNDLE:-}" ]; then
  [ -f "$WEB_BUNDLE" ] || fail "WEB_BUNDLE: no file $WEB_BUNDLE"
  tar --zstd -xpf "$WEB_BUNDLE" -C "$R" --no-same-owner || fail "WEB_BUNDLE: unpack"
  [ -x "$R/usr/lib/ultar/web/libexec/ultar-web-engine" ] || fail "WEB_BUNDLE: no engine in the bundle"
  # Our own Mali-400 driver (system/hal/ultar-hal-mali): the Lima interface over /dev/mali for Mesa's
  # lima driver of the bundle, preloaded into the engine; linked against the bundle's C library, so
  # without crt-static. The probe checks the chip: ld-linux-armhf.so.3 --library-path <web>/lib <probe>.
  if [ -z "${BIN_GIVEN:-}" ]; then
    CARGO_TARGET_DIR=$TDIR-dyn RUSTFLAGS="-C target-cpu=cortex-a7" \
      "${CARGO[@]}" build --release --target $TARGET -p ultar-hal-mali --features preload >"$W/mali.log" 2>&1 \
      || { grep -E '^error' -A6 "$W/mali.log" | head -30; fail "ultar-hal-mali build"; }
    install -m 0755 "$TDIR-dyn/$TARGET/release/libultar_hal_mali.so" "$R/usr/lib/ultar/web/lib/libultar_hal_mali.so"
    install -m 0755 "$TDIR-dyn/$TARGET/release/ultar-mali-probe" "$R/usr/lib/ultar/web/libexec/ultar-mali-probe"
  fi
  # MESA_LIMA=<tgz of tools/release/tvbox-mesa.sh>: Mesa with lima and softpipe in place of the bundle's, for a
  # bundle whose runtime has no lima yet
  if [ -n "${MESA_LIMA:-}" ]; then
    [ -f "$MESA_LIMA" ] || fail "MESA_LIMA: no file $MESA_LIMA"
    rm -f "$R"/usr/lib/ultar/web/lib/libgallium-*.so
    tar -xzf "$MESA_LIMA" -C "$R/usr/lib/ultar/web/lib" --no-same-owner --exclude=pkgconfig --exclude=libdrm.so.2 \
      || fail "MESA_LIMA: unpack"
  fi
  ls "$R"/usr/lib/ultar/web/lib/libgallium-*.so >/dev/null 2>&1 || fail "no Mesa (libgallium) in the bundle"
fi

echo "== 3/4 ultar-system.img (ext4 for Linux 3.10)"
MIB=$(($(du -sm "$R" | cut -f1) * 13 / 10 + 32))
rm -f "$W/ultar-system.img"
mke2fs -q -t ext4 -b 4096 -I 256 -L ultar-tv \
  -O ^metadata_csum,^64bit,^huge_file,^metadata_csum_seed,^orphan_file,^fast_commit -E root_owner=0:0 -d "$R" "$W/ultar-system.img" "${MIB}M" \
  || fail "mke2fs"
debugfs -w -f - "$W/ultar-system.img" >/dev/null 2>&1 <<'NODES'
cd /dev
mknod null c 1 3
mknod console c 5 1
sif null mode 020666
sif console mode 020600
NODES

echo "== 4/4 recovery-ultar.img (ramdisk: userdata, loop, switch_root)"
BB=${BUSYBOX_ARM:-$W/cache/busybox-armhf}
if [ ! -x "$BB" ]; then
  # Ubuntu's static busybox for armhf (same version on every build: noble's pool)
  DEB=busybox-static_1.37.0-7ubuntu1.2_armhf.deb
  curl -fsSL -o "$W/cache/$DEB" "http://ports.ubuntu.com/pool/main/b/busybox/$DEB" || fail "busybox download"
  (cd "$W/cache" && rm -rf bb && mkdir bb && dpkg-deb -x "$DEB" bb && cp "$(find bb -name busybox -type f | head -1)" busybox-armhf) || fail "busybox unpack"
fi
file -L "$BB" | grep -q "ARM, EABI5.*statically linked" || fail "busybox is not a static 32-bit ARM program"
RD=$W/ramdisk; rm -rf "$RD"; mkdir -p "$RD"/{bin,dev,proc,sys,newroot,android}
cp "$BB" "$RD/bin/busybox"
# rkloader: restart into the Rockchip loader mode (reboot(2) RESTART2 "bootloader", the flag the box's U-Boot reads)
cat >"$W/rkloader.c" <<'C'
#include <linux/reboot.h>
#include <sys/syscall.h>
#include <unistd.h>
int main(void) {
    sync();
    return (int)syscall(SYS_reboot, LINUX_REBOOT_MAGIC1, LINUX_REBOOT_MAGIC2, LINUX_REBOOT_CMD_RESTART2, "bootloader");
}
C
arm-linux-gnueabihf-gcc -static -Os -s -o "$RD/bin/rkloader" "$W/rkloader.c" || fail "rkloader"
# rootsh: the shell of the USB debug bridge (below). adbd may drop to user 2000 without Android's properties;
# its /system/bin/sh is this program, setuid root on userdata only while ultar-tv/adb-enable exists: a root
# busybox shell with the busybox applets in the path.
cat >"$W/rootsh.c" <<'C'
#include <unistd.h>
#include <stdlib.h>
int main(int argc, char **argv) {
  (void)argc;
  if (setgid(0) != 0 || setuid(0) != 0) { /* not setuid: stays the caller */ }
  setenv("PATH", "/android/ultar-tv/bin:/usr/bin:/bin:/sbin", 1);
  setenv("HOME", "/android/ultar-tv", 1);
  argv[0] = "sh";
  execv("/android/ultar-tv/busybox", argv);
  return 127;
}
C
arm-linux-gnueabihf-gcc -static -Os -s -o "$RD/bin/rootsh" "$W/rootsh.c" || fail "rootsh"
# tvkey: a virtual remote control (uinput "ultar-tv-remote") for tests from the PC over the USB door
arm-linux-gnueabihf-gcc -static -Os -s -o "$RD/bin/tvkey" tools/release/tvbox-tvkey.c || fail "tvkey"
cat >"$RD/init" <<'INIT'
#!/bin/busybox sh
# Ultar OS on the TV box. Root: the system partition (third from last) when it carries the Ultar file system (label
# ultar-tv, written in the loader mode: Ultar replaces Android), otherwise the image /data/ultar-tv/system.img
# on Android's userdata (next to Android, started through the recovery partition). Ultar's /data is always the
# directory ultar-tv/data on userdata (the last partition).
/bin/busybox --install -s /bin
mount -t proc proc /proc; mount -t sysfs sysfs /sys; mount -t devtmpfs devtmpfs /dev
log() { echo "ultar-tv: $*" >/dev/kmsg; [ -d /android/ultar-tv ] && echo "$(cut -d' ' -f1 /proc/uptime) $*" >>/android/ultar-tv/boot.log; }
# On failure: log, wait, restart - without the recovery flag the loader then starts Android again (no hanging logo).
die() { log "$*"; sync; sleep 5; reboot -f; exec sh; }
# Partition numbers differ by boot mode: in a recovery start the loader puts "parameter" first into mtdparts, so
# every partition moves up by one (userdata p15 instead of p14). userdata is always the last partition, system the
# third from last (system, radical_update, userdata).
# The eMMC can take longer than 10 s to show its partitions (seen once: none after 10 s, "userdata (p0)"): wait up
# to 30 s for the twelfth, then a moment for the rest, and never take a number below 12.
i=0; while [ ! -b /dev/mmcblk0p12 ] && [ $i -lt 300 ]; do sleep 0.1; i=$((i+1)); done
sleep 0.5
last=0; for b in /sys/class/block/mmcblk0p*; do n=${b##*mmcblk0p}; [ "$n" -gt "$last" ] 2>/dev/null && last=$n; done
[ "$last" -ge 12 ] || die "no userdata partition after 30 s (last mmcblk0p$last)"
DATA=/dev/mmcblk0p$last; SYS=/dev/mmcblk0p$((last - 2))
mount -t ext4 -o noatime $DATA /android || die "userdata ($DATA) not mountable"
mkdir -p /android/ultar-tv/data
# Loader mode without the reset button: three starts in a row that each end (power off) within 40 s restart the box
# into the loader mode. The counter on userdata is cleared by the helper below after 40 s of running.
Q=/android/ultar-tv/quickstarts
n=$(cat $Q 2>/dev/null); n=$((${n:-0} + 1))
if [ $n -ge 3 ]; then echo 0 >$Q; sync; log "3 quick starts: loader mode"; umount /android; rkloader; fi
echo $n >$Q; sync
# the ext4 volume name: superblock at byte 1024, s_volume_name at offset 120 of it
if [ "$(dd if=$SYS bs=1 skip=1144 count=8 2>/dev/null)" = ultar-tv ]; then
  log "start (ramdisk, system partition $SYS, data $DATA)"
  mount -t ext4 -o ro,noatime $SYS /newroot || die "system partition ($SYS) not mountable"
else
  log "start (ramdisk, image on userdata $DATA)"
  losetup /dev/loop0 /android/ultar-tv/system.img 2>/dev/null || { mknod /dev/loop0 b 7 0; losetup /dev/loop0 /android/ultar-tv/system.img; }
  mount -t ext4 -o ro,noatime /dev/loop0 /newroot || die "system image not mountable"
fi
# Wi-Fi: the ESP8285's driver (esp8089.ko, firmware inside) is a module of Android's system partition, loaded by
# Android only when Wi-Fi is switched on. Kept on userdata (ultar-tv/modules) so it is there also after Ultar has
# replaced Android, and loaded here; the chip is already powered (rfkill-wlan at boot), wlan0 appears after it.
M=/android/ultar-tv/modules; mkdir -p $M
if [ ! -f $M/esp8089.ko ] && [ "$(dd if=$SYS bs=1 skip=1144 count=8 2>/dev/null)" != ultar-tv ]; then
  mkdir -p /asys && mount -t ext4 -o ro $SYS /asys 2>/dev/null && {
    cp /asys/lib/modules/esp8089.ko $M/ 2>/dev/null && log "Wi-Fi driver copied from Android"; umount /asys; }
fi
if [ -f $M/esp8089.ko ]; then
  insmod $M/esp8089.ko && log "Wi-Fi driver loaded" || log "Wi-Fi driver not loaded"
else
  log "no Wi-Fi driver (esp8089.ko) found"
fi
# ashmem is how apps share pictures with each other on this kernel (no memfd_create): the browser's page frames
# came out blank while it was 0600 root. Android opens it to everyone too (ueventd: 0666); each region stays
# private to the processes that hold its descriptor. devtmpfs is one instance, the mode outlives switch_root.
[ -c /dev/ashmem ] && chmod 666 /dev/ashmem
# the video unit (H.264/H.265 decoder) and its memory: the browser's pages decode video there as Android's media
# server does (system/hal/ultar-hal-wpe/gst/ultarmppdec.c); Rockchip's Android opens them to all as well
for d in vpu_service hevc_service ion mali; do [ -c /dev/$d ] && chmod 666 /dev/$d; done
# the box runs on mains power: every core at its highest clock (the owner's choice: everything at maximum), the
# graphics unit with its fixed clock; Android's interactive governor idled at 816 MHz while Ultar drew its pages
for g in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_governor; do [ -w "$g" ] && echo performance > "$g"; done
dmesg >/android/ultar-tv/dmesg-ramdisk.txt 2>&1
# /var/tmp (a link to /data/tmp in the image): WebKit buffers a progressively downloaded video there (its path is
# fixed: /var/tmp/WebKit-Media-XXXXXX); on userdata rather than in RAM, emptied at each start
rm -rf /android/ultar-tv/data/tmp; mkdir -p /android/ultar-tv/data/tmp && chmod 1777 /android/ultar-tv/data/tmp
# bound before ultar-init starts: it would otherwise mount the largest eMMC partition (the system partition) as /data
mount --bind /android/ultar-tv/data /newroot/data || die "/data not bindable"
mount --move /android /newroot/android
# a copy of busybox on userdata (switch_root empties the ramdisk) for the helpers that run on after the hand-over:
# the start counter is cleared after 40 s of running
cp /bin/busybox /newroot/android/ultar-tv/busybox
(cd /newroot/android/ultar-tv && ./busybox nohup ./busybox sh -c './busybox sleep 40; echo 0 > quickstarts; ./busybox sync' >/dev/null 2>&1 &)
# diagnosis while ultar-tv/nodiag is missing on userdata (first starts on a board): 45 s after the hand-over a copy of busybox on userdata (the ramdisk is
# emptied by switch_root) writes the kernel log, the framebuffer and the processes to ultar-tv/diag-*.txt
if [ ! -f /newroot/android/ultar-tv/nodiag ]; then
  # paths relative to the working directory ultar-tv on userdata: the ramdisk and its /newroot are gone after
  # switch_root, ../.. is then the Ultar root
  (cd /newroot/android/ultar-tv && ./busybox nohup ./busybox sh -c '
    ./busybox sleep 45
    ./busybox dmesg > diag-dmesg.txt 2>&1
    { ./busybox ls -l ../../dev/fb0 ../../dev/graphics ../../dev/input
      for f in name bits_per_pixel virtual_size modes mode stride; do echo "$f: $(./busybox cat ../../sys/class/graphics/fb0/$f 2>&1)"; done
      ./busybox ls -l ../../sys/class/graphics/fb0/ ../../sys/class/graphics/fb0/device/driver
    } > diag-fb.txt 2>&1
    for p in ../../proc/[0-9]*; do echo "$p $(./busybox tr "\0" " " < $p/cmdline 2>/dev/null)"; done > diag-ps.txt 2>&1
    ./busybox sync' >/dev/null 2>&1 &)
fi
# USB debug bridge (developer switch: ultar-tv/adb-enable on userdata, set by tools/release/tvbox-flash): Android's
# own adbd (ultar-tv/adbd, static, copied from the box's stock recovery by the PC) on the OTG port, so the PC
# reaches the running Ultar with "adb shell" as under Android. The gadget is the kernel's android_usb with
# functionfs; started 20 s after the hand-over, chrooted into the Ultar root (../.. from ultar-tv).
cp /bin/rootsh /newroot/android/ultar-tv/rootsh
cp /bin/tvkey /newroot/android/ultar-tv/tvkey
if [ -f /newroot/android/ultar-tv/adb-enable ] && [ -f /newroot/android/ultar-tv/adbd ]; then
  chown 0:0 /newroot/android/ultar-tv/rootsh; chmod 4755 /newroot/android/ultar-tv/rootsh
  chmod 755 /newroot/android/ultar-tv/adbd
  (cd /newroot/android/ultar-tv && ./busybox nohup ./busybox sh -xc '
    exec 2> adb-steps.log
    ./busybox sleep 20
    ./busybox mkdir -p bin && ./busybox --install -s /android/ultar-tv/bin 2>/dev/null
    G=../../sys/class/android_usb/android0
    ./busybox mkdir -p ../../dev/usb-ffs/adb ../../dev/pts ../../data/local/tmp
    ./busybox grep -q " /dev/pts " ../../proc/mounts || ./busybox mount -t devpts devpts ../../dev/pts
    ./busybox mount -t functionfs adb ../../dev/usb-ffs/adb
    # the OTG port to device mode (RK usb20_otg: 0 auto, 1 host, 2 device); Ultar logged "currently in Host mode"
    for m in ../../sys/bus/platform/drivers/usb20_otg/force_usb_mode ../../sys/devices/*usb*/force_usb_mode; do
      [ -w "$m" ] && echo 2 > "$m" && echo "device mode: $m" >&2
    done
    # Disabling the gadget oopses this kernel in usb_remove_function (acm unbind, box log 11.12.2026), enabled or
    # not: an enabled gadget is left as it is (its functions are logged), only a disabled one is set up for adb.
    E=$(./busybox cat $G/enable); echo "enable=$E functions=$(./busybox cat $G/functions)" >&2
    if [ "$E" != 1 ]; then
      echo 2207 > $G/idVendor; echo 0006 > $G/idProduct
      echo adb > $G/f_ffs/aliases; echo adb > $G/functions
      echo KM-Code-Craft > $G/iManufacturer; echo Ultar-TV > $G/iProduct
    fi
    ./busybox chroot ../.. /android/ultar-tv/adbd > adbd.log 2>&1 &
    # The serial port of the gadget (function acm, "Ultar OS" 1209:0001) is the USB door of ultar-init (src/diag.rs
    # cmd_server): commands through /system/bin/sh = rootsh. PC side: tools/release/tvbox-serial.ps1.
    # (no apostrophe in this single-quoted block: one ended it and the ramdisk died, kernel panic, 11.12.2026)
    ./busybox sleep 2; [ "$E" != 1 ] && echo 1 > $G/enable
    ./busybox sleep 3; ./busybox cat $G/state $G/functions $G/enable >&2; ./busybox ls -l ../../dev/usb-ffs/adb >&2
    ./busybox dmesg | ./busybox tail -30 >&2
    echo "$(./busybox cat ../../proc/uptime) adb bridge up" >> boot.log' >/dev/null 2>&1 &)
else
  chmod 755 /newroot/android/ultar-tv/rootsh
fi
umount /proc /sys 2>/dev/null
mount --move /dev /newroot/dev
exec switch_root /newroot /sbin/ultar-init
INIT
chmod 755 "$RD/init"
# a shell error in the ramdisk ends init and panics the kernel: checked here
sh -n "$RD/init" || fail "ramdisk init: shell syntax"
(cd "$RD" && find . | LC_ALL=C sort | cpio -o -H newc -R 0:0 --quiet | gzip -9n) >"$W/ramdisk.cpio.gz"
python3 - "$W/ramdisk.cpio.gz" "$W/recovery-ultar.img" <<'KRNL'
# Rockchip legacy image: "KRNL", length, data, CRC (polynomial 0x04c10db7, not reflected, start 0)
import struct, sys
t = []
for i in range(256):
    c = i << 24
    for _ in range(8):
        c = ((c << 1) ^ 0x04C10DB7) if c & 0x80000000 else (c << 1)
        c &= 0xFFFFFFFF
    t.append(c)
d = open(sys.argv[1], 'rb').read()
crc = 0
for b in d:
    crc = ((crc << 8) & 0xFFFFFFFF) ^ t[((crc >> 24) ^ b) & 0xFF]
open(sys.argv[2], 'wb').write(b'KRNL' + struct.pack('<I', len(d)) + d + struct.pack('<I', crc))
KRNL
# the same ramdisk for the boot partition (Ultar replaces Android, written in the loader mode)
cp "$W/recovery-ultar.img" "$W/boot-ultar.img"
ls -la "$W/ultar-system.img" "$W/recovery-ultar.img" "$W/boot-ultar.img"
echo "BUILD-TVBOX: ALLES OK ($W)"
