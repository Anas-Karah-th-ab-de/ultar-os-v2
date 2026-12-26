#!/usr/bin/env bash
# Ultar OS v2 as a VMware Workstation machine, built from this tree:
#   out/vmware/UltarOS-v2/UltarOS-v2.vmx     UEFI, 4 GiB, 4 processors, NVMe disk, e1000e (NAT), xHCI, no sound
#   out/vmware/UltarOS-v2/UltarOS-v2.vmdk    the installed disk (monolithicSparse, qemu-img)
#   out/vmware/UltarOS-v2.zip                both files (install on the PC: tools/vm/install-vmware.ps1)
# What the machine starts is what the tree holds today: loader (A/B) -> Ultar kernel -> ultar-init as PID 1 ->
# logd, bus, settingsd, devd, seat, authd, the app launcher and the shell's services -> ultar-compositor on the
# frame buffer, Arabic, locked at start, with the desktop session on it: ultar-lock, ultar-sysdialog,
# ultar-desktop (bar, sheets, overview), each as its own user; the system apps (Settings, Files, Store, Phone,
# browser) as signed packages installed with the launcher (docs/archiv/integration/vmware.md, Behaviour and limits).
# One account: VM_USER (ultar) with the password in VM_PASSWORD_FILE, or a random one written to
# out/vmware/UltarOS-v2.password (mode 0600) - never a fixed password in a delivered image.
# Steps:
#   1. build the kernel, the loader and the static programs (BIN=<dir> uses prebuilt programs instead)
#   2. system tree (ext4) and an installation medium as tools/kern-test/ab-test.sh builds it
#   3. the installer's engine writes the A/B layout into an empty disk file, on the build computer
#      (ultar-install-headless: the wizard and the writing engine of ultar-installer-ui without a screen; a build
#      tool, in no image). The account is the one made in step 2; the answers record the engine leaves for a
#      first start is applied to nothing and wiped by ultar-firstboot (this image has no first start)
#   4. the installed disk is started once (tools/vm/vmware-vm.py check): services, compositor, screenshot
#   5. qemu-img convert -O vmdk, the .vmx, and the .vmdk is started again on NVMe and on AHCI (CHECK=0 skips)
# INSTALLER_IMG=1 builds the public installation image instead (out/vmware/UltarOS-v2-installer.img, raw UEFI GPT
# for a USB stick): the same system tree plus ultar-installer-ui and ultar-firstboot, the medium's marker asks for
# the graphical installer session (session=init, docs/archiv/integration/installer-boot.md), NO account and no password
# in the image (the installer's account step creates it, ultar-firstboot writes it at the first start); its check
# boots it in QEMU with an empty NVMe disk until the installer reports its first step (screenshot). It also
# writes the VMware machine out/vmware/UltarOS-v2-installer.zip (medium as SATA disk, empty NVMe target of
# TARGET_GIB, default 32, sparse) to try the installation in VMware Workstation.
# LABOR=1 (with INSTALLER_IMG=1): a laboratory installation medium for the owner's own test machines – laboratory
# kernel and loader, kernel, RESCUE.EFI and system signed here with the open development key (as the private VMware
# image), so it installs a system that starts without the release server; never published or passed on (HW-8 rule 6).
# LAB_ROLLBACK_INDEX=<n> (only with LABOR=1, refused otherwise): kernel, RESCUE.EFI, verity area and update.conf get
# this rollback index instead of the one from the version – for a test machine whose loader floor (UEFI variable
# and TPM anchor) was raised above the tree's version by a laboratory kernel (STAND.md 1.1m); not lower than it.
# EDITION=phone (with INSTALLER_IMG=1) builds the phone edition on the Ultar kernel for x86_64 phones and tablets
# (and QEMU): the phone's own session (ultar-mobile, ultar-mobile-lock, ultar-mobile-dialog) instead of the
# desktop's, edition marker "phone"; out/vmware/UltarOS-v2-phone-installer.img.
# OHNE_VERBUND=1 leaves the device mesh out: no program, no service, no port, no page (tools/vm/ohne-verbund.sh).
# TREE_ONLY=1 stops after the system tree (out/vmware/<name>-tree, no kernel, no medium, no account), with
# BIN=<programs of another target> and TOOL_BIN=<host programs> (upkg-keygen, upkg-sign run here); it served the
# Galaxy A30 build (tools/release/build-a30.sh, removed 14.12.2026) and stays for the next device on a Linux kernel.
# KERN_LAB=<efi>, LOADER_LABOR=<efi>, UVERITY_MK=<program> (tools/kern-test/vorbau.sh): the laboratory kernel, loader and signing
# program of the private VMware image already built. Never taken for an installation image.
# Environment: FIRMWARE_DIR (/lib/firmware: a linux-firmware tree, source of the Intel Bluetooth firmware),
# LICENCE_TEXTS (0: a missing licence text is only a warning, for an image nobody gets),
# BT_FIRMWARE (0 leaves it out, 1 fails without it), BT_FIRMWARE_GLOB ("ibt-*"), INTEL_FIRMWARE (GuC, NPU, WLAN; same values),
# WEB_BUNDLE (the browser's full engine, see step 2), OFFICE_STAGING (Ultar Office, see step 2), WERKSTATT_STAGING (the Code-Werkstatt, see step 2), DISK_MIB (4096), LANG_CODE (ar | de | en), KEEP=1 keeps out/vmware/work, SYSTEM_KEY and
# SYSTEM_KEY_PUB (the system signing key, hex files; default: a key made for this build only); for the QEMU runs
# SMP (4), MEM (1024), WAIT, ACCEL (tcg | kvm), see tools/vm/vmware-vm.py.
# Needs: rustc/cargo 1.97 (+ rust-src), gcc, make, qemu-system-x86, qemu-utils (qemu-img), ovmf, mtools,
# dosfstools, e2fsprogs, python3. Nothing is downloaded and nothing outside out/ is written.
# VMware Workstation itself is not started here: QEMU is the test bed (docs/archiv/integration/vmware.md).
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH=$PATH:/usr/sbin:/sbin
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export RUSTC_BOOTSTRAP=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=0
# Reproducible images (P7.1, docs/archiv/integration/release.md "Reproducible builds"): every time stamp is the time of
# the last commit (SOURCE_DATE_EPOCH: mtools, mkfs.vfat --invariant, E2FSPROGS_FAKE_TIME, file times, update.conf),
# file system ids and GPT GUIDs are derived from it, modes do not follow the umask, nothing of the build computer's
# file system goes in (mke2fs configuration, extended attributes, allocated sizes), and the programs carry no
# build paths (scripts/baupfad.sh: cargo trim-paths, -ffile-prefix-map for C/C++, --strip-all). tools/ci/reproduzierbar.sh checks it.
umask 022
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)}
export E2FSPROGS_FAKE_TIME=$SOURCE_DATE_EPOCH
export TZ=UTC   # FAT stores local times (mtools): the same in every time zone
# globbing and sorting in code-point order and the tools' messages in English (the debugfs output parsed below),
# whatever the builder's language (C.UTF-8 is part of every glibc since 2.35; without it the C locale applies)
export LC_ALL=C.UTF-8
source scripts/baupfad.sh; baupfad_umgebung   # trim-paths, C/C++ prefix maps, BAUPFAD_RUSTFLAGS
# fixed_uuid <name>: a UUID that depends only on the name and SOURCE_DATE_EPOCH
fixed_uuid() {
  local h; h=$(printf 'ultar-%s-%s' "$1" "$SOURCE_DATE_EPOCH" | sha256sum | cut -c1-32)
  printf '%s-%s-4%s-8%s-%s\n' "${h:0:8}" "${h:8:4}" "${h:13:3}" "${h:17:3}" "${h:20:12}"
}
export EDITION=${EDITION:-desktop}
case "$EDITION" in desktop | phone) ;; *) echo "MAKE-VMWARE: FEHLER (EDITION must be desktop or phone)"; exit 1 ;; esac
NAME=UltarOS-v2
[ "$EDITION" = phone ] && NAME=UltarOS-v2-phone
[ "${LABOR:-0}" = 1 ] && NAME=$NAME-labor
OUT=out/vmware
VM=$OUT/$NAME
W=$OUT/work
LANG_CODE=${LANG_CODE:-ar}
DISK_MIB=${DISK_MIB:-4096}
fail() { echo "MAKE-VMWARE: FEHLER ($*)"; exit 1; }
TREE_ONLY=${TREE_ONLY:-}
if [ -z "$TREE_ONLY" ]; then
  for tool in qemu-img mke2fs debugfs mkfs.vfat mcopy mmd python3 cargo; do
    command -v "$tool" >/dev/null || fail "tool missing: $tool"
  done
  # QEMU and its firmware only where the image is started: an installation image with CHECK=0 starts nothing
  # (tools/ci/reproduzierbar.sh abbild)
  if [ -z "${INSTALLER_IMG:-}" ] || [ "${CHECK:-1}" != 0 ]; then
    command -v qemu-system-x86_64 >/dev/null || fail "tool missing: qemu-system-x86_64"
    for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_VARS_4M.fd; do [ -f "$f" ] || fail "firmware missing: $f"; done
  fi
fi
case "$LANG_CODE" in ar | de | en) ;; *) fail "LANG_CODE must be ar, de or en" ;; esac
rm -rf "$W" "$VM" "$OUT/$NAME.zip" "$OUT/$NAME-installer.img" "$OUT/$NAME-tree"
mkdir -p "$W" "$VM"
cleanup() { [ -n "${KEEP:-}" ] || rm -rf "$W"; }
trap cleanup EXIT

# 1) Programs
echo "== 1/5 build"
VORGEBAUT=""
if [ -z "${TREE_ONLY}${INSTALLER_IMG:-}" ] && [ "${LABOR:-0}" != 1 ] && [ -n "${KERN_LAB:-}" ] && [ -n "${LOADER_LABOR:-}" ]; then VORGEBAUT=1; fi
if [ -z "$TREE_ONLY" ] && [ -z "$VORGEBAUT" ]; then
  # verified start (OFFEN-PLAN 7.3a): the installation image and the update get the release kernel (a slot needs a
  # verity area signed on the release server); the private VMware image of step 3 is signed here with the open
  # development key and gets the laboratory kernel that trusts it (feature verity-labor, never published)
  if [ -n "${INSTALLER_IMG:-}" ] && [ "${LABOR:-0}" != 1 ]; then KERN_FEATURES=; else KERN_FEATURES=verity-labor; fi
  KERN_FEATURES=$KERN_FEATURES env -u CARGO_TARGET_DIR bash scripts/build-kern.sh >"$W/build-kern.log" 2>&1 || { tail -20 "$W/build-kern.log"; fail "kernel build"; }
  # start-image signature (P3.2/P3.5): the installation image gets the release loader (kernel and RESCUE.EFI are
  # signed on the release server, sign-verity.sh installer); the private image the laboratory loader, which trusts
  # the development key its kernel and RESCUE.EFI are signed with below
  if [ -n "${INSTALLER_IMG:-}" ] && [ "${LABOR:-0}" != 1 ]; then LOADER_FEATURES=; else LOADER_FEATURES=labor; fi
  LOADER_FEATURES=$LOADER_FEATURES env -u CARGO_TARGET_DIR bash scripts/build-loader.sh >"$W/build-loader.log" 2>&1 || { tail -20 "$W/build-loader.log"; fail "loader build"; }
fi
KERNEL=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
[ -z "$VORGEBAUT" ] || KERNEL=$KERN_LAB
# the kernel of the image and of the system update: never the laboratory's (feature ferntest, OFFEN-PLAN 7.1b)
[ -n "$TREE_ONLY" ] || FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh "$KERNEL" || fail "kernel built with ferntest"
# ... and never the kernel of the test image with its console (feature konsole, OFFEN-PLAN 3.7c)
[ -n "$TREE_ONLY" ] || bash tools/release/check-kern-konsole.sh "$KERNEL" || fail "kernel built with the console"
if [ -z "$TREE_ONLY" ] && [ -n "${INSTALLER_IMG:-}" ] && [ "${LABOR:-0}" != 1 ]; then
  VERITY_LABOR=0 bash tools/release/check-kern-verity.sh "$KERNEL" || fail "kernel built with verity-labor"
  # no GPL-2.0 code in a kernel that is given to others (DisplayLink driver, cargo feature displaylink)
  DISPLAYLINK_LABOR=0 bash tools/release/check-kern-gpl.sh "$KERNEL" || fail "kernel built with displaylink (GPL)"
fi
LOADER=kernel/ultar-loader/target/x86_64-unknown-uefi/release/ultar-loader.efi
[ -z "$VORGEBAUT" ] || LOADER=$LOADER_LABOR
if [ -z "$TREE_ONLY" ] && [ -n "${INSTALLER_IMG:-}" ] && [ "${LABOR:-0}" != 1 ]; then
  LADER_LABOR=0 bash tools/release/check-loader.sh "$LOADER" || fail "loader built with labor"
fi
# the session: service manager, bus, log, settings, devices, seat, compositor, lock, dialogs, shell
# the edition's own session programs (the phone and the desktop each have their own shell)
if [ "$EDITION" = phone ]; then
  SESSION_PROGRAMS="ultar-mobile-lock ultar-mobile-dialog ultar-mobile"; SESSION_CRATE=ultar-mobile
  SESSION_SERVICES="compositor mobile-lock mobile-dialog mobile"
else
  SESSION_PROGRAMS="ultar-lock ultar-sysdialog ultar-desktop"; SESSION_CRATE=ultar-desktop
  SESSION_SERVICES="compositor lock sysdialog desktop"
fi
PROGRAMS="ultar-init uinit ultar-luks ultar-unlock ultar-busd ultar-logd ulog ultar-settingsd usettings ultar-devd ultar-devd-seat udevctl ultar-compositor ultar-authd $SESSION_PROGRAMS"
# the services the shell talks to (wave 8) and the app launcher
PROGRAMS="$PROGRAMS ultar-launcher ulaunch ultar-sessiond ultar-powerd ultar-notifyd ultar-calendard ultar-contactsd ultar-docsignd ultar-stampd ultar-printd ultar-ocrd ultar-audiod ultar-mediad ultar-captured ultar-reader ultar-netd ultar-btd ultar-volumed ultar-mesh ultar-agentd ultar-voiced ultar-llm-bus ultar-modeld ultar-llm-cloud ultar-displayd ultar-accountd ultar-calld ultar-screend ultar-taskd ultar-folderwatch ultar-eapd ultar-apptestd ultar-apptest-cell"
# apps from other systems (docs/archiv/FREMD-APPS.md): the service; its Wayland bridge goes to its own directory below
# and the camera service for them (docs/archiv/integration/ultar-foreign.md, Camera): started only when an
# Android app the person allowed is about to use the camera
PROGRAMS="$PROGRAMS ultar-foreign ultar-camerad"
# the model service of the helper (docs/archiv/legacy/LLM-DIENST.md): static, computes on the processor; started by
# ultar-llm-bus when the person switches the helper on and a model lies in /data/ultar/models. With
# LLM_GPU_DIR=<dir from scripts/build-ultar-llm-gpu.sh> the build for the graphics unit comes along too
# NPU_DIR=<dir from scripts/build-npu-dienste.sh> the NPU builds of ultar-voiced and ultar-ocrd come along too
# (/usr/lib/ultar/llm-gpu); the service hands over to it where there is a graphics unit and its runtime (GPU_RUNTIME).
# LLM_AVX2_DIR=<dir from scripts/build-ultar-llm-avx2.sh>: the static build for processors with AVX2
# (/usr/lib/ultar/llm-avx2); the service hands over to it where processor and kernel can (OFFEN-PLAN 3.17).
PROGRAMS="$PROGRAMS ultar-llm"
# developer access (SSH, docs/archiv/integration/ssh.md): the kernel starts it at boot only when switched on
# (/data/ultar/entwickler/an) and it opens the port only with an allowed key (the installer's account step)
PROGRAMS="$PROGRAMS ultar-sshd"
# the device identity (docs/archiv/DEVICE-IDENTITY.md §12): the boot step `ident` creates the installation secret
# and publishes the device code before the launcher starts (each app gets its per-app id from the launcher)
PROGRAMS="$PROGRAMS ultar-ident"
# first driver in user mode (docs/archiv/integration/pci-griff.md): ends at once where no virtio-rng 1af4:1044 is left to it
PROGRAMS="$PROGRAMS ultar-zufallsquelle ultar-netztreiber ultar-usbtreiber ultar-tontreiber ultar-anzeigetreiber ultar-usb4treiber ultar-wlantreiber ultar-npu-treiber"
# the system apps (installed as signed packages through the launcher, step 2)
PROGRAMS="$PROGRAMS ultar-settings ultar-files ultar-store ultar-phone ultar-web ultar-editor ultar-pdf ultar-terminal ultar-remote ultar-camera ultar-images ultar-media ultar-disks ultar-tasks ultar-backup ultar-calendar ultar-manual"
# the small office apps only on the phone: the desktop has Ultar Office (OFFICE_STAGING, step 2; system-apps.sh)
[ "$EDITION" = phone ] && PROGRAMS="$PROGRAMS ultar-doc ultar-sheet"
INSTALLER_IMG=${INSTALLER_IMG:-}
[ -n "$INSTALLER_IMG" ] && PROGRAMS="$PROGRAMS ultar-installer-ui ultar-firstboot"
SERVICES_UP="logd bus settingsd devd seat authd ident launcher sessiond powerd notifyd calendard contactsd docsignd stampd printd audiod mediad captured reader ocrd netd btd volumed displayd accountd call mesh screend taskd folderwatch eapd apptestd agentd voiced llmbus modeld llmcloud llm foreign camerad"
# drivers as processes (docs/archiv/integration/pci-griff.md): the kernel hands every E610 port to ultar-netztreiber
# (drivers::USER_MODE) and binds no driver of its own – without these services a machine with an E610 has no wired
# network (G1, 14.12.2026: no LAN address after installing an image built without them)
SERVICES_UP="$SERVICES_UP netztreiber-e610 netztreiber-e610-b"
# Intel LAN of the e1000e family: a process where the kernel isolates the card (drivers::USER_MODE_ISOLATED), else the
# kernel driver keeps it and the service ends with code 0
SERVICES_UP="$SERVICES_UP netztreiber-e1000"
# Realtek RTL8139 likewise (its line interrupt watched by the kernel, svcdev/pci/leitung.rs)
SERVICES_UP="$SERVICES_UP netztreiber-rtl8139"
# VMware's vmxnet3 likewise (MSI-X); VMware without a virtual IOMMU cannot isolate it: there the kernel driver
# vmxnet3 keeps the card and the service ends with code 0
SERVICES_UP="$SERVICES_UP netztreiber-vmxnet3"
# Intel LAN of the igb family (82576, I350): a process where the kernel isolates the card, else the service ends with
# code 0 (the kernel has no driver of its own for these cards)
SERVICES_UP="$SERVICES_UP netztreiber-igb netztreiber-rtl8168 netztreiber-ixgbe usb4treiber wlantreiber npu-treiber"
# a USB host controller as a process (docs/archiv/integration/usb-treiber.md): only where the owner's switch
# \ultar\treiberprozess names it and the kernel isolates it, else the service ends with code 0
SERVICES_UP="$SERVICES_UP usbtreiber usbtreiber-b"
# the HDA sound card as a process (docs/archiv/integration/ton-treiber.md): only where the switch names it and the kernel
# isolates it, else the service ends with code 0 and gen-hda keeps the card
SERVICES_UP="$SERVICES_UP tontreiber anzeigetreiber"
# the developer access's switch (ultar-sshd schalter): follows sharing.ssh, asks an administrator in the system dialog;
# without it the switch in Settings does nothing (G1 14.12.2026)
SERVICES_UP="$SERVICES_UP sshd"
# The system updater (A/B slots of the Ultar kernel, docs/archiv/SYSTEM-UPDATE.md): not in a TREE_ONLY tree (the Galaxy A30
# on its Linux kernel has no A/B layout).
if [ -z "$TREE_ONLY" ]; then
  PROGRAMS="$PROGRAMS ultar-updated uupdate"
  SERVICES_UP="$SERVICES_UP updated"
fi
# OHNE_VERBUND=1: an image without the device mesh (tools/vm/ohne-verbund.sh, OFFEN-PLAN 6.6)
source tools/vm/ohne-verbund.sh
if [ "${OHNE_VERBUND:-0}" = 1 ]; then
  # shellcheck disable=SC2086 # lists of words
  PROGRAMS=$(ohne_verbund_liste ultar-mesh $PROGRAMS)
  # shellcheck disable=SC2086
  SERVICES_UP=$(ohne_verbund_liste mesh $SERVICES_UP)
fi
# launcher id : program : manifest arguments of the system apps (tools/vm/system-apps.sh, one source with
# tools/kern-test/apps-e2e.sh, which starts each of them through the launcher on the Ultar kernel)
source tools/vm/system-apps.sh
system_apps "" "$EDITION"   # no language: the launcher gives each app the person's
APPS=$SYSTEM_APPS
PROGRAMS="$PROGRAMS $SYSTEM_APP_HELPERS"
if [ -z "${BIN:-}" ]; then
  # one list and one build with the gates of the kernel chain (tools/kern-test/vorbau.sh), tools/vm/programme.sh
  source tools/vm/programme.sh
  abbild_programme "$SESSION_CRATE" >"$W/build-programs.log" 2>&1 || { tail -20 "$W/build-programs.log"; fail "program build"; }
  BIN=$ABBILD_BIN
fi
TOOL_BIN=${TOOL_BIN:-$BIN}
for p in $PROGRAMS; do [ -x "$BIN/$p" ] || fail "program missing: $BIN/$p"; done
# the programs run without a dynamic loader: a shared library the linker pulled in (NEEDED) crashes them at start
for p in $PROGRAMS; do
  if readelf -dW "$BIN/$p" 2>/dev/null | grep -q '(NEEDED)'; then
    fail "program not static: $BIN/$p needs $(readelf -dW "$BIN/$p" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' ')"
  fi
done
[ -x "$BIN/ultar-wayland" ] || fail "program missing: $BIN/ultar-wayland"
for p in upkg-keygen upkg-sign; do [ -x "$TOOL_BIN/$p" ] || fail "program missing: $TOOL_BIN/$p"; done
# step 3 runs these two on the build computer (package ultar-installer-ui)
if [ -z "$TREE_ONLY" ] && [ -z "$INSTALLER_IMG" ]; then
  for p in ultar-install-headless ultar-firstboot; do [ -x "$TOOL_BIN/$p" ] || fail "program missing: $TOOL_BIN/$p"; done
fi

# 2) System tree: the shipped configuration of rootfs/etc/ultar, the services this image has programs for
echo "== 2/5 system tree and installation medium"
R=$W/root
mkdir -p "$R"/{bin,sbin,usr/bin,usr/lib/ultar/drivers,usr/lib/ultar/apps,etc/ultar/services,data,tmp,run,root,home,var,proc,sys,dev,media,pkg}
if [ -n "${LLM_GPU_DIR:-}" ]; then
  [ -x "$LLM_GPU_DIR/ultar-llm" ] || fail "LLM_GPU_DIR: no ultar-llm in $LLM_GPU_DIR"
  mkdir -p "$R/usr/lib/ultar/llm-gpu" && cp "$LLM_GPU_DIR"/* "$R/usr/lib/ultar/llm-gpu/"
fi
# GPU_RUNTIME=<shipped copy of the package grafik-laufzeit> with GPU_RUNTIME_LICENSES=<its licence texts, one folder per
# part> (both from tools/release/office-teile.sh): what that build runs with – its loader and C library, the Vulkan
# loader, Mesa's Intel driver – in the checked system image; the kernel shows the folder at /pkg (fs.rs, packages)
if [ -n "${GPU_RUNTIME:-}" ]; then
  P=$R/usr/lib/ultar/pkg/grafik-laufzeit; mkdir -p "$P/lib" "$P/share/vulkan" "$R/usr/share/ultar/lizenzen/grafik-laufzeit"
  for f in ld-linux-x86-64.so.2 lib{c,m}.so.6 lib{dl,resolv,drm}.so.2 libpthread.so.0 lib{rt,z,vulkan}.so.1 libvulkan_intel.so; do
    install -m 0755 "$(readlink -f "$GPU_RUNTIME/lib/$f")" "$P/lib/$f" && strip --strip-unneeded "$P/lib/$f" || fail "GPU_RUNTIME: $f"
  done
  cp -r "$GPU_RUNTIME/share/vulkan/icd.d" "$P/share/vulkan/" || fail "GPU_RUNTIME: no driver description"
  for f in $(readelf -d "$P"/lib/* "$R/usr/lib/ultar/llm-gpu/ultar-llm" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort -u); do
    [ -e "$P/lib/$f" ] || [ -e "$R/usr/lib/ultar/llm-gpu/$f" ] || fail "GPU_RUNTIME: $f is needed and not there"
  done
  for part in glibc zlib libdrm vulkan-loader mesa llvm; do
    cp -r "${GPU_RUNTIME_LICENSES:?}/$part" "$R/usr/share/ultar/lizenzen/grafik-laufzeit/" || fail "GPU_RUNTIME_LICENSES: $part"
  done
fi
# The voice of the screen reader and of voice control (docs/technik/oberflaeche.md): eSpeak NG, a GPL program of its
# own, built from a fixed release (SHA-256; the source stays in out/lager, a second build needs no network). SPEECH=0 leaves it
# out: both services then say that there is no speech output. Not in a TREE_ONLY tree: it is built for this computer's processor.
if [ "${SPEECH:-1}" != 0 ] && [ -z "$TREE_ONLY" ]; then
  bash tools/sprachausgabe/baue-espeak.sh out/sprachausgabe || fail "speech output (SPEECH=0 leaves it out)"
  mkdir -p "$R/usr/lib/ultar/pkg/espeak-ng" "$R/usr/share/ultar/lizenzen"
  cp -r out/sprachausgabe/bin "$R/usr/lib/ultar/pkg/espeak-ng/"
  cp -r out/sprachausgabe/lizenzen/espeak-ng "$R/usr/share/ultar/lizenzen/"
fi
if [ -n "${LLM_AVX2_DIR:-}" ]; then
  [ -x "$LLM_AVX2_DIR/ultar-llm" ] || fail "LLM_AVX2_DIR: no ultar-llm in $LLM_AVX2_DIR"
  mkdir -p "$R/usr/lib/ultar/llm-avx2" && cp "$LLM_AVX2_DIR/ultar-llm" "$R/usr/lib/ultar/llm-avx2/"
fi
# WEB_BUNDLE=<ultar-web-bundle-x86_64.tar.zst> (tools/release/web-pc.sh): the browser's full engine, WPE WebKit, under
# /usr/lib/ultar/web with the two links WebKit looks its processes up by (docs/archiv/integration/wpe-engine.md, "PC"); the
# browser starts it as soon as libexec/ultar-web-engine is there, else it shows pages with its reader engine
if [ -n "${WEB_BUNDLE:-}" ]; then
  [ -f "$WEB_BUNDLE" ] || fail "WEB_BUNDLE: no file $WEB_BUNDLE"
  tar --zstd -xpf "$WEB_BUNDLE" -C "$R" || fail "WEB_BUNDLE: unpacking"
  [ -x "$R/usr/lib/ultar/web/libexec/ultar-web-engine" ] || fail "WEB_BUNDLE: no libexec/ultar-web-engine"
fi
if [ -n "${NPU_DIR:-}" ]; then
  [ -x "$NPU_DIR/ultar-voiced" ] && [ -x "$NPU_DIR/ultar-ocrd" ] || fail "NPU_DIR: ultar-voiced and ultar-ocrd missing in $NPU_DIR"
  mkdir -p "$R/usr/lib/ultar/npu" && cp "$NPU_DIR"/* "$R/usr/lib/ultar/npu/"
fi
cp "$BIN/ultar-init" "$R/sbin/"
for p in $PROGRAMS; do [ "$p" = ultar-init ] || cp "$BIN/$p" "$R/usr/bin/"; done
# The Wayland bridge of apps from other systems: alone in its directory, which the launcher binds read-only
# into each foreign app's cell at /.ultar ([paths] foreign_bridge in launcher.toml). The Linux area itself is
# not part of the image: the person installs the component "Linux programs" (Store or USB), ultar-foreign
# checks its signature and unpacks it to /data/ultar/foreign/linux (docs/archiv/integration/ultar-foreign.md).
mkdir -p "$R/usr/lib/ultar/foreign"
cp "$BIN/ultar-wayland" "$R/usr/lib/ultar/foreign/ultar-wayland"
# the sound of these apps (the Linux area's ALSA device starts it in the cell)
[ -x "$BIN/ultar-sound" ] && cp "$BIN/ultar-sound" "$R/usr/lib/ultar/foreign/ultar-sound"
# firewall: the kernel reads it at boot (firewall.rs `laden`): the mesh port only for its user, the cloud
# metadata address blocked outgoing. Missing until 11.12.2026 (device report HW-3 G5: no `sperre ziel
# 169.254.169.254` in /proc/ultar/firewall)
for f in init.toml ids.toml bus-policy.toml compositor-rights.toml devd-seat.toml firewall; do cp "rootfs/etc/ultar/$f" "$R/etc/ultar/"; done
grep -qx 'sperre ziel 169.254.169.254' "$R/etc/ultar/firewall" || fail "etc/ultar/firewall: no block of the metadata address"
cp -r rootfs/etc/ultar/trusted-keys "$R/etc/ultar/"
# the models of the text recognition, the shipped theme packs and the handbook (de/en/ar; the
# helper has it built in, docs/archiv/integration/ultar-agentd.md "Handbuch")
mkdir -p "$R/usr/lib/ultar/ocr" "$R/usr/share/ultar"
cp ocr/*.onnx ocr/*.txt "$R/usr/lib/ultar/ocr/"
# the same models translated for the NPU (tools/npu/blobs.py, built where a NPU compiler is; not in git):
# OCR_NPU=<folder with find.blob, read-*.blob, manifest.txt>; without them ultar-ocrd reads on the processor
if [ -n "${OCR_NPU:-}" ]; then mkdir -p "$R/usr/lib/ultar/ocr/npu"; cp "$OCR_NPU"/find.blob "$OCR_NPU"/read-*.blob "$OCR_NPU"/manifest.txt "$R/usr/lib/ultar/ocr/npu/" || fail "OCR_NPU"; fi
cp -r rootfs/usr/share/ultar/themes rootfs/usr/share/ultar/handbuch "$R/usr/share/ultar/"
# the dictionaries of the spelling check (editor F7, apps/ultar-office/src/spell.rs): pinned per commit
# and SHA-256, not in git; a failed download leaves the check off ("no dictionaries"), not the image
bash tools/rechtschreibung/hole-woerterbuecher.sh "$R/usr/share/ultar/rechtschreibung" || echo "MAKE-VMWARE: WARNUNG: keine Wörterbücher"
# the shipped language packs (German …): lang.toml + one <part>.ftl per program part, read at run time
sh scripts/locale-packs.sh "$R/usr/share/ultar/locales" || fail "locale packs"
# the font packs (symbols, Hebrew, Thai, Han and Kana, Hangul) for what the embedded faces lack
sh scripts/font-packs.sh "$R/usr/share/ultar/fonts" || fail "font packs"
# the browser's engine knows only the fonts below its own folder: the emoji of the system are there through a link
if [ -d "$R/usr/lib/ultar/web/share/fonts" ] && [ -f "$R/usr/share/ultar/fonts/Zsye/NotoColorEmoji.ttf" ]; then
  ln -sfn ../../../../../share/ultar/fonts/Zsye "$R/usr/lib/ultar/web/share/fonts/emoji"
fi
# names of hardware for the device list (ultar-devd reads usr/share/misc/pci.ids and usb.ids)
mkdir -p "$R/usr/share/misc"; cp rootfs/usr/share/misc/pci.ids rootfs/usr/share/misc/usb.ids "$R/usr/share/misc/"
# the licence texts of the parts of others, of the C library and of Ultar OS; a missing one stops the build (LICENCE_TEXTS)
bash tools/vm/lizenztexte.sh "$R/usr/share/ultar/lizenzen" || fail "licence texts"
for s in $SERVICES_UP; do cp "rootfs/etc/ultar/services/$s.toml" "$R/etc/ultar/services/"; done
# The launcher as shipped, but accepting a missing network namespace. The Ultar kernel has them now
# (docs/archiv/integration/zell-netz.md) – the probe finds them and apps without `network` get their own
# loopback only; the acceptance only keeps an image bootable with an older kernel.
sed 's/^accept_missing = \[\]$/accept_missing = ["net"]/' rootfs/etc/ultar/launcher.toml >"$R/etc/ultar/launcher.toml"
grep -q '^accept_missing = \["net"\]$' "$R/etc/ultar/launcher.toml" || fail "launcher.toml: accept_missing"
# The system apps: each a package signed with the system key (profile app.system), installed
# over the bus by the administrator's tool (ulaunch, socket system.admin) at every start
# (same signer and version: the launcher keeps the app's user id and data). The private key
# is SYSTEM_KEY (a file with the hex key) or made for this build only and never leaves $W.
if [ -n "${SYSTEM_KEY:-}" ]; then
  KEY=$SYSTEM_KEY
  PUB=${SYSTEM_KEY_PUB:?SYSTEM_KEY_PUB: the public half of SYSTEM_KEY}
  cp "$PUB" "$W/system.pub"
else
  KEY=$W/system.key
  (umask 077; "$TOOL_BIN/upkg-keygen" >"$KEY" 2>"$W/keygen.err") || fail "upkg-keygen"
  tail -1 "$W/keygen.err" >"$W/system.pub"
fi
mkdir -p "$R/etc/ultar/trusted-keys/system" "$R/usr/lib/ultar/image-keys" "$W/apps/payload"
if [ -n "${SYSTEM_KEY:-}" ]; then
  cp "$W/system.pub" "$R/etc/ultar/trusted-keys/system/km-code-craft.ed25519"
else
  # A key made for this build only: it signs the image's own apps and is trusted only for packages lying in
  # /usr/lib/ultar/apps (launcher.toml image_keys/image_apps). The device's anchor for system apps from the
  # store stays the real system key of rootfs/etc/ultar/trusted-keys/system – before, this build key replaced it
  # and every system app of the store was refused as "signature invalid" (DEMO-1, G1 20.12.2026).
  cp rootfs/etc/ultar/trusted-keys/system/km-code-craft.ed25519 "$R/etc/ultar/trusted-keys/system/km-code-craft.ed25519"
  cp "$W/system.pub" "$R/usr/lib/ultar/image-keys/build.ed25519"
fi
printf 'Ultar OS system app (program in /usr/bin)\n' >"$W/apps/payload/README"
# the apps carry the workspace version (one version for the whole system)
APP_VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ -n "$APP_VERSION" ] || fail "workspace version"
IFS='|' read -r -a app_list <<<"$APPS"
for entry in "${app_list[@]}"; do
  id=${entry%%:*}; rest=${entry#*:}; prog=${rest%%:*}; args=${rest#*:}
  # its manifest: what it declares and opens, from its own apps/<crate>/ultar-app.toml (system-apps.sh)
  system_app_manifest "$id" "$prog" "$args" "$APP_VERSION" >"$W/apps/$id.toml"
  "$TOOL_BIN/upkg-sign" "$W/apps/$id.toml" "$W/apps/payload" "$R/usr/lib/ultar/apps/$id.uap" "$KEY" >/dev/null \
    || fail "package $id"
  cat >"$R/etc/ultar/services/app-$id.toml" <<SERVICE
# Installs (or confirms) the system app $id with the launcher at every start: a registration step
# that ends at once (not the app itself; the app starts when the user opens it).
description = "registers the system app $id with the launcher (signed package; the app starts when opened)"
exec = "/usr/bin/ulaunch"
args = ["--bus", "/run/ultar/bus/system.sock", "install", "/usr/lib/ultar/apps/$id.uap"]
oneshot = true
restart = "on-failure"
after = ["launcher"]
# root with file_admin: the administrator's bus socket is root-only (0600, owner busd)
rights = ["file_admin"]

[cgroup]
"memory.max" = "32M"
"pids.max" = "8"
SERVICE
done
# staged_app <id> <staging of tools/release/build-apps.sh> <name> <program that must be in it>...: the package <id> of the
# staging, signed with the system key like the apps above and installed the same way at every start.
staged_app() {
  local id=$1 staging=$2 name=$3 stem p; shift 3
  stem=$(awk -F'\t' -v id="$id" '$1 == id { print $4 }' "$staging/apps.tsv" 2>/dev/null)
  [ -n "$stem" ] && [ -f "$staging/$stem.payload.tar.gz" ] || fail "no package $id in $staging"
  rm -rf "$W/staged"; mkdir -p "$W/staged"
  tar -xzf "$staging/$stem.payload.tar.gz" -C "$W/staged" || fail "$id: unpacking"
  for p in "$@"; do [ -x "$W/staged/$p" ] || fail "$id: not its package ($p is missing in $staging)"; done
  "$TOOL_BIN/upkg-sign" "$staging/$stem.manifest.toml" "$W/staged" "$R/usr/lib/ultar/apps/$id.uap" "$KEY" >/dev/null \
    || fail "package $id"
  sed -e "s/@ID@/$id/g" -e "s/@NAME@/$name/g" >"$R/etc/ultar/services/app-$id.toml" <<'SERVICE'
# Installs (or confirms) @NAME@ (@ID@) with the launcher at every start: a registration step that ends at once
# (not the app itself; it starts when it is needed).
description = "registers @NAME@ (@ID@) with the launcher (signed package; the app starts when it is needed)"
exec = "/usr/bin/ulaunch"
args = ["--bus", "/run/ultar/bus/system.sock", "install", "/usr/lib/ultar/apps/@ID@.uap"]
oneshot = true
restart = "on-failure"
after = ["launcher"]
rights = ["file_admin"]

[cgroup]
"memory.max" = "32M"
"pids.max" = "8"
SERVICE
  rm -rf "$W/staged"
  echo "   $name: $stem ($(stat -c %s "$R/usr/lib/ultar/apps/$id.uap") bytes)"
}
# Ultar Office, the desktop's office suite (external/ibis-office: ibisOffice with its own runtime, in a cell without
# network): OFFICE_STAGING=<a staging of tools/release/build-apps.sh holding the package office-suite>
# (tools/release/office-teile.sh builds what it needs). Signed with the system key like the apps above and installed
# the same way at every start; it opens .docx/.xlsx/.pptx (and the OpenDocument formats) before the small apps
# (launcher: office_suite_of_uri). Without it the desktop image has no app for documents and workbooks: a release
# (tools/release/build-release.sh) does not go on without it.
if [ "$EDITION" = desktop ] && [ -n "${OFFICE_STAGING:-}" ]; then
  staged_app office-suite "$OFFICE_STAGING" "Ultar Office" ultar-office-suite assets/libexec/ibisOffice
fi
# The Code-Werkstatt, the helper's tools for programming apps (docs/technik/helfer.md), only when asked for: WERKSTATT_STAGING=
# <a staging of tools/release/build-apps.sh holding the package codewerk>. It carries a Rust toolchain of its own (hundreds of
# megabytes), so a release leaves it to the store; an image for a test takes it along – the build key of the image is the only
# system key such a build has.
if [ "$EDITION" = desktop ] && [ -n "${WERKSTATT_STAGING:-}" ]; then
  staged_app codewerk "$WERKSTATT_STAGING" "Code-Werkstatt" ultar-codewerk-agent ultar-codewerk-zelle rust/bin/cargo
fi
# The shipped session services are not started by the ordinary system (`manual = true`, or
# `[profiles] system = "manual"`) because the legacy ultar-shell would drive the same display; this image
# has no ultar-shell, so they start with the system. Nothing else of the files changes.
for s in $SESSION_SERVICES; do
  f="rootfs/etc/ultar/services/$s.toml"
  if grep -q '^manual = true$' "$f"; then
    grep -v '^manual = true$' "$f" >"$R/etc/ultar/services/$s.toml"
  elif grep -q '^system = "manual"$' "$f"; then
    sed 's/^system = "manual"$/system = "start"/' "$f" >"$R/etc/ultar/services/$s.toml"
  else
    fail "$s.toml: neither 'manual = true' nor 'system = \"manual\"'"
  fi
done
if [ -n "$INSTALLER_IMG" ]; then
  # the installer (profile installer only) and the first start (profile system); the authentication
  # and the settings service start after the first start has written the account and the settings
  # the installer was given
  for s in installer firstboot; do cp "rootfs/etc/ultar/services/$s.toml" "$R/etc/ultar/services/"; done
  for s in authd settingsd; do
    sed -i 's/^after = \["bus"\]$/after = ["bus", "firstboot"]/' "$R/etc/ultar/services/$s.toml"
    grep -q '^after = \["bus", "firstboot"\]$' "$R/etc/ultar/services/$s.toml" || fail "$s.toml: after"
  done
fi
if [ "${OHNE_VERBUND:-0}" = 1 ]; then
  ohne_verbund_baum "$R"
  ohne_verbund_pruefen "$R" || fail "OHNE_VERBUND"
fi
printf '%s\n' "$EDITION" >"$R/etc/ultar/edition"
printf 'init\n' >"$R/etc/ultar/session"
printf '%s\n' "$LANG_CODE" >"$R/etc/ultar/sprache"
printf 'ultar\n' >"$R/etc/hostname"
ULTAR_VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# The updater's configuration: what this image is (version, rollback index from the version, so every
# release has a higher one), the A/B partitions, the release server and the keys an update must be signed
# with (rootfs/etc/ultar/update-keys; the private key is held by the signing service). The settings app may
# download and install (admin=app.settings); a release must answer from settingsd and devd before it is kept.
if [ -z "$TREE_ONLY" ]; then
  IFS=. read -r V_MAJ V_MIN V_PAT <<<"$ULTAR_VERSION"
  [ -n "$V_PAT" ] || fail "version $ULTAR_VERSION"
  ROLLBACK_INDEX=$((V_MAJ * 1000000 + V_MIN * 1000 + V_PAT))
  if [ -n "${LAB_ROLLBACK_INDEX:-}" ]; then
    { [ -n "${INSTALLER_IMG:-}" ] && [ "${LABOR:-0}" = 1 ]; } || fail "LAB_ROLLBACK_INDEX only with INSTALLER_IMG=1 LABOR=1"
    case "$LAB_ROLLBACK_INDEX" in '' | *[!0-9]*) fail "LAB_ROLLBACK_INDEX: a number" ;; esac
    [ "$LAB_ROLLBACK_INDEX" -ge "$ROLLBACK_INDEX" ] || fail "LAB_ROLLBACK_INDEX $LAB_ROLLBACK_INDEX below $ROLLBACK_INDEX"
    ROLLBACK_INDEX=$LAB_ROLLBACK_INDEX
    echo "laboratory rollback index $ROLLBACK_INDEX (version $ULTAR_VERSION)"
  fi
  ls rootfs/etc/ultar/update-keys/*.ed25519 >/dev/null 2>&1 || fail "no update key in rootfs/etc/ultar/update-keys"
  cp -r rootfs/etc/ultar/update-keys "$R/etc/ultar/"
  mkdir -p "$R/media"
  cat >"$R/etc/ultar/update.conf" <<CONF
# written by tools/vm/make-vmware.sh (docs/archiv/SYSTEM-UPDATE.md)
device=pc-uefi
arch=x86_64
edition=$EDITION
version=$ULTAR_VERSION
rollback_index=$ROLLBACK_INDEX
image_time=$SOURCE_DATE_EPOCH
roles=kernel,system
partition_dir=/dev/ultar/part
running_slot_file=/proc/ultar/boot_slot
state_dir=/data/ultar/update
keys_dir=/etc/ultar/update-keys
server=https://ultar.code-craft.tech
admin=app.settings
admin=system.admin
offline_root=/media
health_service=settings
health_service=devices
CONF
fi
# BUILD_ID: the build the About page shows (Settings › About read "—" without it, UI-UMBAU N12). A fixed length of
# the commit id: `--short` alone grows with the number of objects in the clone (a shallow CI checkout and a full
# clone gave different images)
ULTAR_BUILD_ID="$(git rev-parse --short=12 HEAD 2>/dev/null || echo unknown)"
printf 'NAME="Ultar OS"\nPRETTY_NAME="Ultar OS %s"\nID=ultar\nVERSION_ID="%s"\nBUILD_ID=%s\nHOME_URL="https://code-craft.tech"\n' "$ULTAR_VERSION" "$ULTAR_VERSION" "$ULTAR_BUILD_ID" >"$R/etc/os-release"
mkdir -p "$R/usr/lib" && cp "$R/etc/os-release" "$R/usr/lib/os-release"
# the system's one version (workspace, tools/release/VERSION) – not the kernel crate's, which stayed 0.9.8 in
# release 0.9.9 and made G1 show 0.9.8 (DEMO-1, 20.12.2026)
printf '%s %s\n' "$APP_VERSION" "$ULTAR_BUILD_ID" >"$R/etc/ultar/release"
# users and groups from the fixed ids (rootfs/etc/ultar/ids.toml)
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
programs_there() { # [--ohne <program>]…: what this tree leaves out on purpose
  [ "${OHNE_VERBUND:-0}" != 1 ] || set -- "$@" --ohne ultar-mesh
  [ -z "${SYSTEM_KEY:-}" ] || set -- "$@" --schluessel "$W/system.pub"
  python3 -I tools/vm/programme-pruefen.py "$R" "$@" || fail "a program is missing in the image, or it trusts another's key"
}
if [ -n "$TREE_ONLY" ]; then
  programs_there --ohne ultar-updated --ohne uupdate
  mv "$R" "$OUT/$NAME-tree"
  echo "MAKE-VMWARE: ALLES OK ($OUT/$NAME-tree)"
  exit 0
fi
BB=$(bash scripts/static-busybox.sh)
if [ -n "$BB" ]; then
  cp "$BB" "$R/bin/busybox"; "$BB" --list >"$R/bin/.applets"
  bash tools/vm/lizenztexte.sh "$R/usr/share/ultar/lizenzen" busybox busybox-static GPL-2 || fail "licence text of busybox"
fi
# Intel Bluetooth firmware (tools/vm/bt-firmware.sh): ultar-btd and the kernel's loader read
# /lib/firmware/intel/ibt-<cnvi>-<cnvr>.sfi and .ddc uncompressed. Not in a TREE_ONLY tree (the Galaxy A30 has
# no Intel controller). A missing source is said aloud and the image is built without (Bluetooth of an Intel
# controller then stays in its loader); BT_FIRMWARE=1 makes it a failure, any other error always is one.
case "${BT_FIRMWARE:-auto}" in
  0) echo "bt-firmware: left out (BT_FIRMWARE=0)" ;;
  *) btrc=0; bash tools/vm/bt-firmware.sh "${FIRMWARE_DIR:-/lib/firmware}" "$R" || btrc=$?
     if [ "$btrc" = 3 ] && [ "${BT_FIRMWARE:-auto}" != 1 ]; then
       echo "MAKE-VMWARE: WARNUNG (no Intel Bluetooth firmware in the image: install linux-firmware or set FIRMWARE_DIR)"
     elif [ "$btrc" != 0 ]; then
       fail "Intel Bluetooth firmware (tools/vm/bt-firmware.sh, code $btrc)"
     fi ;;
esac
# Intel graphics (GuC), NPU and WLAN firmware (tools/vm/intel-firmware.sh): the kernel loads them from
# /lib/firmware. Missing, the GPU, NPU and WLAN of the reference machine stay off (hardware test 0.9.5,
# OFFEN-PLAN 4.21). INTEL_FIRMWARE=1 (release builds) makes a missing file a failure, 0 leaves them out; by
# default it is said aloud and the image is built without.
case "${INTEL_FIRMWARE:-auto}" in
  0) echo "intel-firmware: left out (INTEL_FIRMWARE=0)" ;;
  *) ifrc=0; bash tools/vm/intel-firmware.sh "${FIRMWARE_DIR:-/lib/firmware}" "$R" || ifrc=$?
     if [ "$ifrc" = 3 ] && [ "${INTEL_FIRMWARE:-auto}" != 1 ]; then
       echo "MAKE-VMWARE: WARNUNG (Intel GuC/NPU/WLAN firmware missing in the image: install linux-firmware or set FIRMWARE_DIR)"
     elif [ "$ifrc" != 0 ]; then
       fail "Intel firmware (tools/vm/intel-firmware.sh, code $ifrc)"
     fi ;;
esac
# `mke2fs -d` keeps the owners and the times of the source files (the ctime and the nanoseconds cannot be set in
# the source tree): the images must not depend on who builds them, nor when
root_owned() { # image source-dir
  local cmds t; cmds=$(mktemp)
  { printf 'sif / uid 0\nsif / gid 0\n'
    (cd "$2" && find . -mindepth 1 | LC_ALL=C sort | sed 's|^\.||') | while read -r p; do
      printf 'sif %s uid 0\nsif %s gid 0\n' "$p" "$p"
      for t in atime mtime ctime crtime; do printf 'sif %s %s @%s\nsif %s %s_extra 0\n' "$p" "$t" "$SOURCE_DATE_EPOCH" "$p" "$t"; done
    done
  } >"$cmds"
  debugfs -w -f "$cmds" "$1" >/dev/null 2>&1
  rm -f "$cmds"
  [ "$(debugfs -R 'stat /' "$1" 2>/dev/null | sed -n 's/.*User: *\([0-9]*\).*/\1/p')" = 0 ] || fail "owners of $1"
}
# modes as in the repository whatever the umask of the checkout: directories and programs 0755, the rest 0644
normalise_tree() { # the system tree only
  find "$1" -type d -exec chmod 0755 {} +
  find "$1" -type f -perm /111 -exec chmod 0755 {} +
  find "$1" -type f ! -perm /111 -exec chmod 0644 {} +
  find "$1" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
}
# mke2fs with the file system id and the directory hash seed from SOURCE_DATE_EPOCH (image name), its own
# configuration instead of the build computer's /etc/mke2fs.conf (the features and sizes of e2fsprogs 1.47.0 as Ubuntu
# 24.04 ships them; another distribution's defaults gave another image) and without the extended attributes of the
# source files (SELinux labels, ACLs of the build computer's file system went into the image; the tree has none)
cat >"$W/mke2fs.conf" <<'CONF'
[defaults]
	base_features = sparse_super,large_file,filetype,resize_inode,dir_index,ext_attr
	default_mntopts = acl,user_xattr
	enable_periodic_fsck = 0
	blocksize = 4096
	inode_size = 256
	inode_ratio = 16384

[fs_types]
	ext4 = {
		features = has_journal,extent,huge_file,flex_bg,metadata_csum,64bit,dir_nlink,extra_isize
	}
	small = {
		inode_ratio = 4096
	}
	floppy = {
		inode_ratio = 8192
	}
	big = {
		inode_ratio = 32768
	}
	huge = {
		inode_ratio = 65536
	}
CONF
mkext4() { # label source-dir image size [more -E options]
  MKE2FS_CONFIG=$W/mke2fs.conf mke2fs -q -t ext4 -L "$1" -U "$(fixed_uuid "$1")" \
    -E "hash_seed=$(fixed_uuid "$1-hash"),no_copy_xattrs${5:+,$5}" -d "$2" "$3" "$4"
}
# every service of rootfs whose program is in the tree is in the tree too: a program without its service never runs
# (14.12.2026 on G1: ultar-netztreiber without netztreiber-e610 – no LAN; ultar-sshd without sshd – the SSH switch in
# Settings did nothing). Left out on purpose: netztreiber (virtio-net) and zufallsquelle (virtio-rng) only take a device
# the owner's switch \ultar\treiberprozess hands over; heartbeat is a test service.
for f in rootfs/etc/ultar/services/*.toml; do
  n=$(basename "$f" .toml); e=$(sed -n 's/^exec = "\(.*\)"$/\1/p' "$f")
  case " netztreiber zufallsquelle heartbeat " in *" $n "*) continue ;; esac
  if [ -n "$e" ] && [ -e "$R$e" ] && [ ! -f "$R/etc/ultar/services/$n.toml" ]; then
    fail "service missing in the image: $n ($e is there)"
  fi
done
# and the other way round: every program that a service, a manifest or another program names is in the tree
programs_there
# name resolution for every program: /etc/resolv.conf is the network service's file (netd.toml; the kernel's own DHCP
# writes the file itself when it drives the card). Missing until 14.12.2026: no name resolution outside netd on G1
ln -sfn ../run/ultar/net/resolv.conf "$R/etc/resolv.conf"
normalise_tree "$R"
# the size from the content (files in 4 KiB blocks, 4 KiB for every other entry), not from `du`, which counts what
# the build computer's file system allocates (another file system, or another fragmentation, gave another size)
TREE_MIB=$(find "$R" -printf '%y %s\n' | awk '{ b += ($1 == "f") ? int(($2 + 4095) / 4096) * 4096 : 4096 } END { printf "%d\n", (b + 1048575) / 1048576 }')
SYS_MIB=$((TREE_MIB * 13 / 10 + 16))
mkext4 ultar-compat "$R" "$W/system.ext4" "${SYS_MIB}M"
root_owned "$W/system.ext4" "$R"
# verity area (hash tree + verity.conf, OFFEN-PLAN 7.3c): the installer copies it into slot A, the update carries
# it. Release: unsigned here, signed on the release server (tools/release/vps/sign-verity.sh image); private image:
# signed with the open development key for its laboratory kernel.
bash tools/release/mkverity.sh "$W/system.ext4" "$ROLLBACK_INDEX" \
  $({ [ -z "$INSTALLER_IMG" ] || [ "${LABOR:-0}" = 1 ]; } && echo --sign-lab) >"$W/mkverity.log" 2>&1 || { cat "$W/mkverity.log"; fail "verity area"; }
mkdir -p "$W/data-root/ultar/auth"
# the user's file areas (ultar-launcher areas.rs makes the rest; it sets group and mode at start) with a
# first file in the home folder, so the Files app has something to list
mkdir -p "$W/data-root/ultar/areas/home"
printf 'Ultar OS\n' >"$W/data-root/ultar/areas/home/README.txt"
# the account of the lock screen and the system dialogs (ultar-authd passwd reads the password on stdin)
VM_USER=${VM_USER:-ultar}
PWFILE=${VM_PASSWORD_FILE:-}
if [ -n "$INSTALLER_IMG" ]; then
  : # no account: the installer asks for it
elif [ -z "$PWFILE" ]; then
  PWFILE=$OUT/$NAME.password; (umask 077; head -c 12 /dev/urandom | base64 | tr -d '/+=' >"$PWFILE")
elif [ "$(realpath "$PWFILE")" != "$(realpath -m "$OUT/$NAME.password")" ]; then
  # the image's password always lies beside the image (0600, never in the zip, kept on rebuilds)
  (umask 077; cp "$PWFILE" "$OUT/$NAME.password")
fi
if [ -z "$INSTALLER_IMG" ]; then
  pw=$(head -1 "$PWFILE")
  printf '%s\n%s\n' "$pw" "$pw" | "$BIN/ultar-authd" --dir "$W/data-root/ultar/auth" passwd "$VM_USER" --lang "$LANG_CODE" \
    >/dev/null 2>&1 || fail "account $VM_USER"
  unset pw
fi
# times only: ultar-authd chose the modes of its files
find "$W/data-root" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
# resize: descriptor blocks kept free for 8 TiB. mke2fs keeps them for 1024 times the size, 512 GiB: of the 930 GiB of
# G1 more than 400 stayed out of the file system (23.12.2026)
mkext4 ultar-data "$W/data-root" "$W/data.ext4" 512M resize=2147483648
root_owned "$W/data.ext4" "$W/data-root"
# the authentication service (813) owns its directory and files
auth_cmds=$(mktemp)
(cd "$W/data-root" && find ultar/auth | sed 's|^|/|') | while read -r p; do printf 'sif %s uid 813\nsif %s gid 813\n' "$p" "$p"; done >"$auth_cmds"
debugfs -w -f "$auth_cmds" "$W/data.ext4" >/dev/null 2>&1; rm -f "$auth_cmds"
# installation medium (GPT): installer, start partition with the loader, kernel, system, data
truncate -s 16M "$W/install.fat"; mkfs.vfat --invariant -n ULTAR-INST "$W/install.fat" >/dev/null
# the medium starts its kernel directly (no loader in front: nothing on the medium for the loader to choose or to
# hold back, docs/archiv/integration/secure-boot.md); the release server gives it Authenticode (sign-verity.sh installer)
mmd -i "$W/install.fat" ::/EFI ::/EFI/BOOT; mcopy -i "$W/install.fat" "$KERNEL" ::/EFI/BOOT/BOOTX64.EFI
# the marker asks for the installer session (the kernel has no installer of its own); without INSTALLER_IMG the
# medium is never started, it is only what step 3 installs from
printf 'Ultar OS installation medium\nsession=init\n' >"$W/marker"
mcopy -i "$W/install.fat" "$W/marker" ::/ultar-installer
# the slot kernel and the rescue image (the same kernel, signed as RESCUE.EFI; the loader starts it with
# ultar.rescue=1 when no slot can be started): private image signed here with the open development key; the
# installation image and the update carry a 256-byte place for the signature (UKS2) the release server writes
# (sign-verity.sh installer / kernel) – after Authenticode, which makes the image longer: ultar-kernel keeps 64 KiB
# more room for the certificate table
cp "$KERNEL" "$W/kernel-slot.efi"; cp "$KERNEL" "$W/rescue.efi"
if [ -z "$INSTALLER_IMG" ] || [ "${LABOR:-0}" = 1 ]; then
  VMK=${UVERITY_MK:-${CARGO_TARGET_DIR:-target}/release/uverity-mk}
  "$VMK" kern-sign --image "$W/kernel-slot.efi" --role kernel --version "$ROLLBACK_INDEX" --key system/core/ultar-secure/keys/verity-dev.secret >/dev/null || fail "kernel signature (laboratory)"
  "$VMK" kern-sign --image "$W/rescue.efi" --role rescue --version "$ROLLBACK_INDEX" --key system/core/ultar-secure/keys/verity-dev.secret >/dev/null || fail "RESCUE.EFI signature (laboratory)"
else
  head -c $((256 + 65536)) /dev/zero >>"$W/kernel-slot.efi"; head -c 256 /dev/zero >>"$W/rescue.efi"
fi
truncate -s 64M "$W/esp.fat"; mkfs.vfat --invariant -F 32 -n ULTAR-EFI "$W/esp.fat" >/dev/null
mmd -i "$W/esp.fat" ::/EFI ::/EFI/BOOT ::/EFI/ULTAR ::/ultar; mcopy -i "$W/esp.fat" "$LOADER" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$W/esp.fat" "$W/rescue.efi" ::/EFI/ULTAR/RESCUE.EFI
printf 'Ultar OS\n' >"$W/inst"; mcopy -i "$W/esp.fat" "$W/inst" ::/ultar/installiert
printf '%s\n' "$LANG_CODE" >"$W/lang"; mcopy -i "$W/esp.fat" "$W/lang" ::/ultar/sprache
python3 tools/kern-test/gptimg.py "$W/medium.img" "ULTAR-INSTALL:esp:$W/install.fat" "ULTAR-EFI:linux:$W/esp.fat" \
  "ultar-kernel:raw:$W/kernel-slot.efi" "ultar-compat:linux:$W/system.ext4" "ultar-data:linux:$W/data.ext4" >/dev/null
# the payload start partition parked and typed as data, not as EFI system partition: the firmware boot menu offers only
# the installer (tools/release/esp-park.py; the Beelink's AMI firmware listed "Partition 2" by its type even when its
# FAT was parked, G1 14.12.2026); the installer writes the copy on the target with the EFI system type
python3 tools/release/esp-park.py "$W/medium.img" hide >/dev/null
# UPDATE_OUT=<dir>: the payloads of a system update with exactly this image's kernel and system tree
# (tools/release/build-release.sh makes the update manifest from them)
if [ -n "${UPDATE_OUT:-}" ]; then
  mkdir -p "$UPDATE_OUT"
  cp "$KERNEL" "$UPDATE_OUT/kernel.efi"
  cp "$W/system.ext4" "$UPDATE_OUT/system.ext4"
  printf '%s\n' "$ULTAR_VERSION" >"$UPDATE_OUT/version"
fi
rm -rf "$R" "$W/data-root" "$W"/*.fat "$W"/*.ext4
if [ -n "$INSTALLER_IMG" ]; then
  echo "== installer image: start in QEMU with an empty NVMe disk"
  mv "$W/medium.img" "$OUT/$NAME-installer.img"
  if [ "${CHECK:-1}" != 0 ]; then
    python3 tools/vm/vmware-vm.py installer "$OUT/$NAME-installer.img" "$OUT/$NAME-installer" || fail "the installer image does not reach the installer"
  fi
  (cd "$OUT" && sha256sum "$NAME-installer.img" | tee "$NAME-installer.img.sha256")
  # VMware machine to try the installation: the medium as SATA disk (VMware's AHCI, disks only), an empty
  # NVMe disk as the target (TARGET_GIB, sparse), no account; started from the medium because the target has
  # nothing bootable yet. After "Restart" at the end of the installation remove the SATA disk (README).
  IVM=$OUT/$NAME-installer
  rm -f "$OUT/$NAME-installer-target.raw"
  rm -rf "$IVM" "$OUT/$NAME-installer.zip"; mkdir -p "$IVM"
  qemu-img convert -f raw -O vmdk -o subformat=monolithicSparse,adapter_type=lsilogic \
    "$OUT/$NAME-installer.img" "$IVM/$NAME-medium.vmdk"
  qemu-img create -q -f vmdk -o subformat=monolithicSparse,adapter_type=lsilogic "$IVM/$NAME-target.vmdk" "${TARGET_GIB:-32}G"
  sed -e "s/@NAME@/$NAME-installer/g" \
      -e "s/^nvme0:0.fileName = .*/nvme0:0.fileName = \"$NAME-target.vmdk\"/" \
      -e 's/^sata0.present = "FALSE"/sata0.present = "TRUE"/' \
      -e 's/^displayName = .*/displayName = "Ultar OS v2 Installation – KM Code Craft"/' \
      tools/vm/UltarOS-v2.vmx.in >"$IVM/$NAME-installer.vmx"
  printf 'sata0:0.present = "TRUE"\nsata0:0.fileName = "%s"\n' "$NAME-medium.vmdk" >>"$IVM/$NAME-installer.vmx"
  grep -q "^nvme0:0.fileName = \"$NAME-target.vmdk\"$" "$IVM/$NAME-installer.vmx" || fail "installer .vmx: target disk"
  grep -q '^sata0.present = "TRUE"$' "$IVM/$NAME-installer.vmx" || fail "installer .vmx: medium disk"
  cat >"$IVM/README.txt" <<'TXT'
Ultar OS v2 - installation in VMware Workstation (KM Code Craft, https://code-craft.tech)

1. Open the .vmx (File > Open) or run tools/vm/install-vmware.ps1 -Installer -Zip <this zip>.
2. The machine starts the graphical installer from the medium (SATA disk). The target is the empty
   NVMe disk. Go through the steps; the account is created in the installer.
3. On the last step press "Restart". Then power the machine off, remove the SATA disk
   ("...-medium.vmdk") under VM > Settings and start it again: Ultar OS starts from the NVMe disk.
   The kernel log of every start is in serial.log beside the .vmx.
TXT
  python3 tools/vm/vmware-vm.py zip "$IVM" "$OUT/$NAME-installer.zip"
  (cd "$OUT" && sha256sum "$NAME-installer.zip" | tee "$NAME-installer.zip.sha256")
  echo "MAKE-VMWARE: ALLES OK ($OUT/$NAME-installer.img, $OUT/$NAME-installer.zip)"
  exit 0
fi

# 3) Installation: the wizard and the writing engine of ultar-installer-ui, without a screen, into the disk file.
# The spec repeats the account of step 2 only because the wizard's account step asks for one; the target is
# named twice (disk, erase) as the erase box of the summary.
echo "== 3/5 installation (the installer's engine, A/B layout)"
truncate -s "${DISK_MIB}M" "$W/disk.raw"
(umask 077; printf 'disk = target\nerase = target\nlang = %s\nuser = %s\npassword = %s\n' "$LANG_CODE" "$VM_USER" "$(head -1 "$PWFILE")" >"$W/install.conf")
irc=0; "$TOOL_BIN/ultar-install-headless" --source "$W/medium.img" --disk "$W/disk.raw=target" --spec "$W/install.conf" >"$W/install.log" 2>&1 || irc=$?
rm -f "$W/install.conf" "$W/medium.img"
if [ "$irc" != 0 ] || ! grep -q '^\[install-headless\] installed: A/B layout, [0-9]* partitions, slot A active$' "$W/install.log"; then
  tail -30 "$W/install.log"; fail "installation"
fi
# The engine left the answers for a first start in ULTAR-BOOTCTL (account name, password hash, settings). This
# image has its account and no ultar-firstboot service, so the record must not stay: the first start's own
# program applies it to a directory that is thrown away, which wipes it.
read -r BC_START BC_SECTORS < <(python3 tools/vm/vmware-vm.py part "$W/disk.raw" ULTAR-BOOTCTL) || fail "ULTAR-BOOTCTL not found on the installed disk"
dd if="$W/disk.raw" of="$W/bootctl.bin" bs=512 skip="$BC_START" count="$BC_SECTORS" status=none
mkdir -p "$W/first-start"
"$TOOL_BIN/ultar-firstboot" --bootctl "$W/bootctl.bin" --auth-dir "$W/first-start" >"$W/firstboot.log" 2>&1 || { cat "$W/firstboot.log"; fail "answers record"; }
grep -q 'answers record wiped$' "$W/firstboot.log" || { cat "$W/firstboot.log"; fail "answers record not wiped"; }
dd if="$W/bootctl.bin" of="$W/disk.raw" bs=512 seek="$BC_START" conv=notrunc status=none
rm -rf "$W/bootctl.bin" "$W/first-start"

# 4) First start of the installed disk
echo "== 4/5 start of the installed disk"
python3 tools/vm/vmware-vm.py check "$W/disk.raw" raw nvme "$OUT/$NAME-raw" || fail "the installed disk does not come up (log: $OUT/$NAME-raw.log)"

# 5) VMware files
echo "== 5/5 vmdk, vmx, zip"
qemu-img convert -f raw -O vmdk -o subformat=monolithicSparse,adapter_type=lsilogic "$W/disk.raw" "$VM/$NAME.vmdk"
rm -f "$W/disk.raw"
sed -e "s/@NAME@/$NAME/g" tools/vm/UltarOS-v2.vmx.in >"$VM/$NAME.vmx"
if [ "${CHECK:-1}" != 0 ]; then
  # the checks run on a copy-on-write layer: the delivered .vmdk stays as the installer left it.
  # NVMe as in the .vmx, with the VMware SVGA II adapter (GOP frame buffer only); AHCI = install-vmware.ps1 -Disk sata
  for run in nvme:vmware ahci:std; do
    controller=${run%%:*}
    VGA=${run#*:} python3 tools/vm/vmware-vm.py check "$VM/$NAME.vmdk" vmdk "$controller" "$OUT/$NAME-vmdk-$controller" || fail "the .vmdk does not come up on $controller (log: $OUT/$NAME-vmdk-$controller.log)"
  done
fi
python3 tools/vm/vmware-vm.py zip "$VM" "$OUT/$NAME.zip"
ls -la "$VM" "$OUT/$NAME.zip"
echo "account $VM_USER: password in $OUT/$NAME.password (keep it; it is not in the zip)"
(cd "$OUT" && sha256sum "$NAME.zip" | tee "$NAME.zip.sha256")
echo "MAKE-VMWARE: ALLES OK ($OUT/$NAME.zip)"
