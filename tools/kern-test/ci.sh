#!/usr/bin/env bash
# Kernel gate: builds the Ultar kernel and proves on it, in QEMU, what the system promises. This file is the table of the
# gates, one `tor` line each; tools/kern-test/tore.py runs them several at a time, vorbau.sh builds what they need once.
#   ci.sh                    every gate (KERN_TEIL=1..5: that share of them, as the CI's five jobs; KERN_TEILE: how many)
#   ci.sh --lauf RUN         the gates of another job of the CI: installer, apps, eingabe, test
#   ci.sh --tor NAME…        only these; ci.sh --liste | --plan: the table, the shares with their expected minutes
#   ci.sh --deckung FILE…    the results of all shares together: every gate ran exactly once
# A new gate is one line here:   tor NAME SECONDS [option…] -- command…        (options and verdict: top of tore.py)
# e.g.                           tor PCM-E2E 44 allein braucht=kern,programme -- bash tools/kern-test/pcm-e2e.sh
# SECONDS as the summary of a run prints them: the shares are laid out by them. The gate gets its own copy of the test image
# in $IMG and an own $TMPDIR, prints "NAME: ALLES OK" when it passed, and must not write to fixed names a second gate uses.
# SA-1 V-09: a red gate does not end the run. The run is red at its end when one gate is, when one that must run did not
# (OFFEN-PLAN 7.28 d; before 24.12.2026 a missing tool only printed "skip"), or when one skipped a part of itself.
# Protocols: out/tore/<gate>/, for a red gate complete; times and states: out/tore/ergebnis.json.
# Needs: rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools gcc e2fsprogs and what runner-prep.sh lists,
# root or `sudo -n` for the gates with `root`. Environment: SMP, KERN_NEBEN (gates side by side), ULTAR_KVM=0 (emulation), CI,
# KERN_TIEFE=voll, the switches named by `aus=`, FUZZ_ITERS, FUZZ_SEED, GRENZ_MEM, ULTAR_VORBAU_LAGER.
set -euo pipefail
cd "$(dirname "$0")/../.."
# With a usable /dev/kvm every test VM runs with KVM (tools/kern-test/kvm-shim) and gets more processors;
# without it (or ULTAR_KVM=0) it stays pure emulation with two. Never fewer than two: WECKZIEL (a writer that
# computes while its reader must run on another core) and the SMP tests need a second core – a hosted runner
# with 2 or 3 processors gave SMP=1 from 12.12.2026 on, and WECKZIEL hung for 46 s on every run.
export PATH="$PWD/tools/kern-test/kvm-shim:$PATH"
if [ "${ULTAR_KVM:-1}" != 0 ] && [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
  export SMP="${SMP:-$(( $(nproc) / 2 > 8 ? 8 : $(nproc) / 2 < 2 ? 2 : $(nproc) / 2 ))}"
  # the shim notes here each time it had to set the runner's KVM ACL again or could not (summary at the end)
  export ULTAR_KVM_NOTE="${ULTAR_KVM_NOTE:-$(mktemp)}"
else
  export SMP="${SMP:-2}"
fi
V=${VORBAU:-out/vorbau}
# SMEP and SMAP are required (remediation plan 3.4, K-06): TCG emulates both; schutztest demands them "an" and provokes a
# violation of each (the kernel catches the fault, reports it and runs on)
KCPU="${KCPU:-max,+smep,+smap}"

# ---- the table: collected in a list for tore.py, or (--befehl NAME) the one command run here ----

BEFEHL="" LISTE=$(mktemp)
[ "${1:-}" != --befehl ] || BEFEHL=${2:?--befehl NAME}
trap 'rm -f "$LISTE"' EXIT
# what a piece of vorbau.sh gives the scripts of the gates; each builds the same itself when it is started by hand
stueck_umgebung() {
  local b=$V/programme/bin
  case "$1" in
    kern) export KERN=$V/kern/ultar-kern.efi ;;
    lader) export LADER=$V/lader LOADER_RELEASE=$V/lader/release.efi LOADER_LABOR=$V/lader/labor.efi UVERITY_MK=$PWD/$V/lader/uverity-mk ;;
    kern-verity) export KERN_LAB=$V/kern-verity/ultar-kern.efi ;;
    kern-ab) export AB_KERNE=$V/kern-ab ;;
    kern-panik | kern-recovery | kern-xhci) export TESTKERN=$V/$1/ultar-kern.efi ;;
    kern-ferntest) export LABOR=$V/$1/ultar-kern.efi ;;
    kern-start) export KERN_START=$V/$1/ultar-kern.efi ;;
    programme)
      export GATE_BIN=$b HOST_BIN=$V/programme/host INIT_BIN=$b LAUNCH_BIN=$b HELFER_BIN=$b SVC_BIN=$b ST_BIN=$b DIENSTE_BIN=$b TEL_BIN=$b
      export BT_BIN=$b KAMERA_BIN=$b PCM_BIN=$b MESH_BIN=$b APPS_BIN=$b APP_BIN=$b AB_BIN=$b FOREIGN_BIN=$b DESK_BIN=$V/programme/haken
      export FORMATIEREN=$b/examples/formatieren PLATTEN=$b/examples/platten DEVD=$b/ultar-devd SEAT=$b/ultar-devd-seat UDRV=$V/programme/host/udrv
      export IDENT=$b/ultar-ident FERTIGUNG=$V/programme/host/ultar-fertigung ;;
    fremdbereich | fremdwindows) export AREA_TAR=$V/$1 ;;
  esac
}
tor() { # <NAME> <seconds> [option…] -- <command…>
  local name=$1 sek=$2 opt=() o p s
  shift 2
  while [ "$1" != -- ]; do opt+=("$1"); shift; done
  shift
  if [ -z "$BEFEHL" ]; then
    printf '%s\t%s\t%s\n' "$name" "$sek" "$(IFS=$'\x1f'; echo "${opt[*]}")" >> "$LISTE"
  elif [ "$BEFEHL" = "$name" ]; then
    for o in "${opt[@]}"; do
      case "$o" in braucht=*) IFS=, read -r -a s <<<"${o#*=}"; for p in "${s[@]}"; do stueck_umgebung "$p"; done ;; esac
    done
    "$@"; exit
  fi
}
q() { python3 tools/kern-test/qtest.py "$@"; }
als_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo -n env PATH="$PATH" TMPDIR="${TMPDIR:-/tmp}" "$@"; fi; }
# erwartet <log> <what is tested> <text>…: one line per text that must be in the log, and no kernel stop
erwartet() {
  local log=$1 was=$2 t schlecht=0; shift 2
  for t in "$@"; do if grep -aqF -- "$t" "$log"; then echo "ok    $was$t"; else echo "FAIL  $was$t"; schlecht=1; fi; done
  if grep -aqiE "kernel panic|PANIK" "$log"; then echo "FAIL  ${was}kernel panic"; schlecht=1; fi
  [ "$schlecht" = 0 ] || { tail -60 "$log"; return 1; }
}

# ---- start chain, sealing, disks of the start ----

# start-image signature (P3.2/P3.5/P3.7): the loader starts only signed kernels and a signed RESCUE.EFI, falls back to the
# other slot and to the rescue image; the release loader refuses the development key
tor STARTBILD 8 aus=STARTBILD frist=1200 braucht=kern,lader -- bash tools/kern-test/startbild-signatur.sh
# Secure Boot with own keys, the loader's rollback floor and its TPM measurement (P3.1/P3.3): db-signed loader starts,
# unsigned/changed loader refused by the firmware, kernel needs Authenticode + start-image signature, older signed kernel
# refused once a newer one was confirmed, PCR 9 of the started image, the floor anchored in TPM NV indices, fail-closed
# measurement (B-09), the release loader and the installation medium as the release chain signs them (B-07); the db key
# on a token needs OpenSSL 3: where there is a newer one, the job "Signing chain" is the one that checks it
tor SECUREBOOT 500 aus=SECUREBOOT frist=2700 darf="PKCS#11 token .this openssl has no engines" \
  werkzeug=swtpm,openssl,sbsign,virt-fw-vars braucht=kern,lader,kern-verity \
  -- bash tools/kern-test/secureboot.sh
# the data key sealed in the TPM (VS-1, V-05): enrolment, PIN (wrong refused, right opens /data), a foreign boot program first
# → start chain changed, no PIN asked; tpm2-tools as another OS refused; Escape keeps /data locked. Then the same with a CRB
# TPM (start method 7, as most firmware TPMs): TPM2_Shutdown at power-off over the command buffer (OFFEN-PLAN 7.25/7.26 c)
tor SEAL-E2E 57 aus=SEAL werkzeug=swtpm,cryptsetup braucht=kern,lader -- env KERN="$V/kern/konsole.efi" bash tools/kern-test/seal-e2e.sh
tor "SEAL-E2E (tpm-crb)" 48 aus=SEAL werkzeug=swtpm,cryptsetup braucht=kern,lader \
  -- env SEAL_TPM_DEVICE=tpm-crb KERN="$V/kern/konsole.efi" bash tools/kern-test/seal-e2e.sh
# the device identity under a key of the TPM, over the starts of one disk in two machines; the manufacturer's certificate (7.17)
tor IDENT-TPM 60 werkzeug=swtpm,mke2fs,debugfs braucht=kern,programme -- bash tools/kern-test/ident-tpm.sh
# A/B start chain (installer, loader, slot table, raw partitions, the real updater as its own user 841 under its filter,
# fallback, power loss): its own installation and about 60 starts
tor AB-TEST 560 aus=AB_TEST frist=3600 werkzeug=mke2fs,mkfs.vfat,mcopy braucht=kern-ab,lader,programme -- bash tools/kern-test/ab-test.sh
# an Ultar stick beside the disk: the start guards write to the start partition
tor WAECHTER-STICK 15 braucht=kern -- bash tools/kern-test/waechter-stick.sh

# ---- logic without a machine: drivers, loader, filter ----

# pure logic of the drivers and services of the kernel, each a crate of its own workspace, all of drivers/kernel (a new one is
# in by itself): Intel display (register layout, takeover, DP/AUX/EDID, link training, C20 PLL, mode set), GT, NPU, USB4, the
# ext4 block runs, NTFS, exFAT, VT-d arithmetic, processor mitigations, a polled mouse, DMA rings, the WLAN data path, TCP, IPv6,
# firewall rules, USB networking, FAT/exFAT writing with a hard stop after every sector; the system call filter's profiles; the
# loader's pure part in both builds
kistentest() { # <name> <manifest> [cargo argument…]: from /tmp, so that kernel/ultar-loader/.cargo/config.toml (UEFI) does not apply
  local aus
  if aus=$(cd /tmp && cargo test -q --manifest-path "$REPO/$2" "${@:3}" 2>&1); then echo "ok    $1 unit tests ($(grep -oE '[0-9]+ passed' <<<"$aus" | head -1))"
  else echo "FAIL  $1 unit tests"; tail -30 <<<"$aus"; return 1; fi
}
kisten() {
  export REPO=$PWD; export -f kistentest
  local k alle; alle=$(printf '%s\n' drivers/kernel/*/Cargo.toml | cut -d/ -f3)
  { for k in $alle; do echo "$k drivers/kernel/$k/Cargo.toml"; done
    echo "ultar-sysfilter system/core/ultar-sysfilter/Cargo.toml"
    echo "ultar-loader kernel/ultar-loader/Cargo.toml --lib"; echo "ultar-loader-labor kernel/ultar-loader/Cargo.toml --lib --features labor"
  } | xargs -P 6 -I{} bash -c 'kistentest {}'
  echo "KISTEN: ALLES OK ($(wc -w <<<"$alle") drivers, filter, loader)"
}
tor KISTEN 40 -- kisten
# what devices report through DMA rings (virtio, NVMe, xHCI, e1000): the checks fed with random input, longer than in the
# unit tests (random, not coverage-guided; PRE-PRODUCTION-REMEDIATION-PLAN 4.4, coverage-guided is 6.1)
ringe_fuzz() {
  export FUZZ_SEED="${FUZZ_SEED:-$(date +%s)}" FUZZ_ITERS="${FUZZ_ITERS:-20000000}"
  echo "FUZZ_SEED=$FUZZ_SEED (repeats this run), $FUZZ_ITERS inputs each"
  cargo test -q --release --manifest-path drivers/kernel/ringe/Cargo.toml fuzz_
  echo "RINGE-FUZZ: ALLES OK ($FUZZ_ITERS inputs each, FUZZ_SEED=$FUZZ_SEED)"
}
tor RINGE-FUZZ 10 -- ringe_fuzz
# regressions of the owner's VMware reports (Files list view, quick settings by real clicks, launcher pages): ordinary cargo
# tests; in the CI in the job that has built the workspace's tests anyway
tor UI-REGRESS 60 lauf=test -- bash tools/kern-test/ui-regress.sh

# ---- the base boots ----

# every device has a driver, the ring-3 test programs pass, the system bus runs on the kernel, W^X, SMAP and SMEP caught:
#   init /bin/rechtetest  the rights of PID 1: those of ultar-init, every right but LOAD_DRIVER (K-11)
#   zelltest              escape tests of the isolation; rechtetest: identities, modes, Unix sockets, peer credentials, fsync
#   geraetetest           the device interfaces for ultar-devd (a second network card, e1000, is what it binds and unbinds)
#   weckertest            posix_spawn/vfork release the parent, shutdown/close wake blocked readers, signalfd in threads
#   spawntest, fenstertest, bttest uinput, avxtest, schutztest, fdtest   what programs, a compositor and Bluetooth need
#   filtertest            the system call filter per process narrows only; aslrtest: eight starts at eight places (V-01)
#   eigentmp, weckziel    links only in an own tmpfs (3.13); an event wakes the threads waiting for exactly this object
#   marktest              threads that want into the kernel while a sibling is at work there (3.32)
#   abbildtest            what a process writes into a file through a shared mapping is there when it has ended
#   halttest              a program is stopped and goes on: signals, wait, the terminal, busybox sh with ^Z, bg and fg (N-168)
#   spitzentest           how much memory a program uses and used at most: /proc/<pid>/status, getrusage, wait4 (9.19)
#   fifotest              named pipes: who opens an end waits for the other; a Unix socket that is bound and renamed
grundlauf() {
  local log=$TMPDIR/grundlauf.log
  QARGS="-netdev user,id=n2 -device e1000,netdev=n2" CPU="$KCPU" timeout 360 python3 tools/kern-test/qtest.py "$IMG" "geraete" "sicherheit" \
    "init /bin/rechtetest" "/bin/kerntest" "/bin/busck" "/bin/zelltest" "/bin/rechtetest" "/bin/geraetetest" "/bin/weckertest" "/bin/spawntest" "/bin/marktest" \
    "/bin/fenstertest" "/bin/bttest uinput" "/bin/avxtest" "/bin/schutztest" "/bin/fdtest" "/bin/filtertest" "/bin/aslrtest" \
    "/bin/eigentmp --pruefen" "/bin/weckziel 48 300" "/bin/weckziel netz 48 300" "/bin/abbildtest -r 20" \
    "/bin/halttest" "/bin/spitzentest" "/bin/fifotest" > "$log" 2>&1 || true
  erwartet "$log" "" "alle Geräte haben einen Treiber" "pruefung ok)" "w+x-seiten 0 (ausfuehrbar ausserhalb des kernabbilds 0;" \
    "smap-verstoss gefangen" "smep-verstoss gefangen" "Ergebnis: ALLES OK" "BUS SELFCHECK OK" "ZELLTEST: ALLES OK" "RECHTETEST: ALLES OK" \
    "RECHTETEST-INIT: ALLES OK" "GERAETETEST: ALLES OK" "WECKERTEST: ALLES OK" "SPAWNTEST: ALLES OK" "MARKTEST: ALLES OK" "FENSTERTEST: ALLES OK" \
    "BTTEST-UINPUT: ALLES OK" "AVXTEST: ALLES OK" "SCHUTZTEST: ALLES OK" "FDTEST: ALLES OK" "FILTERTEST: ALLES OK" "ASLRTEST: ALLES OK" \
    "EIGENTMP: ALLES OK" "kaslr an (" "WECKZIEL: ALLES OK" "WECKZIEL-NETZ: ALLES OK" "ABBILDTEST: ALLES OK" "HALTTEST: ALLES OK" \
    "SPITZENTEST: ALLES OK" "FIFOTEST: ALLES OK"
  grep -ao "\[kern\] bereit nach [0-9]* ms" "$log" || true
  echo "GRUNDLAUF: ALLES OK"
}
tor GRUNDLAUF 55 allein braucht=kern -- grundlauf
# The same with KPTI forced (\ultar\kpti = an): W^X count over both views, the SMAP/SMEP probes and the KPTI self-check of
# the user view (remediation plan 3.4)
kpti() {
  local log=$TMPDIR/kpti.log
  echo an > "$TMPDIR/kpti"; mmd -i "$IMG" ::/ultar 2>/dev/null || true; mcopy -o -i "$IMG" "$TMPDIR/kpti" ::/ultar/kpti
  CPU="$KCPU" timeout 300 python3 tools/kern-test/qtest.py "$IMG" "sicherheit" "/bin/kerntest" "/bin/schutztest" > "$log" 2>&1 || true
  erwartet "$log" "kpti an: " "fremde-kernseiten 0" "selbstpruefung ok" "w+x-seiten 0 (ausfuehrbar ausserhalb des kernabbilds 0;" \
    "smap-verstoss gefangen" "smep-verstoss gefangen" "Ergebnis: ALLES OK" "SCHUTZTEST: ALLES OK"
  echo "KPTI: ALLES OK"
}
tor KPTI 10 braucht=kern -- kpti
# this computer's CPU under KVM: PCID, INVPCID, speculation registers (7.14, 7.16)
tor CPU-SCHUTZ-KVM 125 kvm braucht=kern -- bash tools/kern-test/cpu-schutz-kvm.sh
# Many devices: 57 extra PCI functions (seven multifunction slots, one behind a PCIe root port) and four USB devices make the
# generated tables larger than a page; geraetetest reads them in pieces. With this device set QEMU 8.2 with one host thread
# per vCPU (MTTCG) itself crashed (SIGSEGV, exit 139) in about one boot of three at SMP=4 while the guest was in its PCI
# scan, so this boot runs the vCPUs on one host thread (the guest still has $SMP processors).
viele_geraete() {
  local many slot fn mf d log=$TMPDIR/viele.log big
  many="-device pcie-root-port,id=rp1,chassis=1,slot=1 -device virtio-rng-pci,bus=rp1 -device qemu-xhci,id=xh -netdev user,id=n2 -device e1000,netdev=n2"
  for slot in 10 11 12 13 14 15 16; do for fn in 0 1 2 3 4 5 6 7; do
    mf=""; [ "$fn" != 0 ] || mf=",multifunction=on"
    many="$many -device virtio-rng-pci,addr=0x$slot.$fn$mf"; done; done
  for d in usb-kbd usb-mouse usb-tablet usb-kbd; do many="$many -device $d,bus=xh.0"; done
  QARGS="$many -accel tcg,thread=single" timeout 400 python3 tools/kern-test/qtest.py "$IMG" "geraete" "/bin/geraetetest" > "$log" 2>&1 || true
  big=$(grep -aoE "Tabellen: devices [0-9]+ Bytes" "$log" | grep -oE "[0-9]+" | head -1 || true)
  erwartet "$log" "" "GERAETETEST: ALLES OK" "alle Geräte haben einen Treiber"
  [ "${big:-0}" -gt 4096 ] || { echo "FAIL  device table ${big:-0} bytes: not read in pieces"; return 1; }
  echo "VIELE-GERAETE: ALLES OK (device table $big bytes, read in pieces)"
}
tor VIELE-GERAETE 8 braucht=kern -- viele_geraete
# a waiting reader of an input device sleeps (OFFEN-PLAN 3.10); keys and the network while a program stores on a slow drive (3.30)
tor EINGABE-WARTEN 20 braucht=kern -- python3 tools/kern-test/eingabe-warten.py "${IMG:-}"
tor NEBENHER 130 werkzeug=mke2fs,mkfs.fat braucht=kern -- bash tools/kern-test/nebenher.sh
# Power off and restart from a process end the machine (ACPI first, UEFI ResetSystem as fallback), no exception
tor AUSSCHALTEN 26 braucht=kern -- bash tools/kern-test/ausschalten.sh
# The kernel console runs every command with the kernel's rights and without a login: an installed system offers it only with
# developer access, and the shipped kernel does not contain it; a session that ends starts again
tor KONSOLE-ZU 245 braucht=kern -- bash tools/kern-test/konsole-zu.sh
# The start log on the screen on request (1.2a), a driver that crashes at every start under ultar-init (7.27)
tor LAUTER-START 6 braucht=kern -- bash tools/kern-test/lauter-start.sh
tor INIT-SCHLEIFE 115 braucht=kern,programme -- bash tools/kern-test/init-schleife.sh
# The same image on VMware-like hardware without any virtio device (AHCI/NVMe, e1000/e1000e, xHCI or PS/2, VMware SVGA II)
tor VMWARE-LIKE 125 aus=VMWARE_LIKE darf="VMWARE-LIKE (desktop|input)" braucht=kern -- env VMWARE_INPUT=0 DESKTOP=0 bash tools/kern-test/vmware-like.sh
# … and the desktop session on it (KVM: hosted runners are too slow for it under TCG)
tor "DESKTOP (VMware-like pc-nvme-svga)" 104 aus=VMWARE_LIKE braucht=kern,programme -- env DESK_ACCEL="$([ -w /dev/kvm ] && echo kvm || echo tcg)" \
  DESK_MACHINE=pc DESK_DEV=nvme,serial=ultar DESK_NIC=e1000e DESK_VGA=vmware DESK_LABEL="VMware-like pc-nvme-svga" bash tools/kern-test/desktop-e2e.sh
# The kernel's own display driver in VMs: virtio-gpu-pci and virtio-vga, a mode change and the host's display-changed event,
# each judged by a screenshot; a computer without a screen: the kernel's stand-in, a screen that comes later, the session (3.26)
tor VIRTIO-GPU 19 aus=VIRTIO_GPU braucht=kern -- bash tools/kern-test/virtio-gpu.sh
tor OHNE-BILDSCHIRM 113 braucht=kern,programme -- env SITZUNG=1 bash tools/kern-test/ohne-bildschirm.sh
# The kernel stop (K-08) and the stack/watchdog protections (K-09): a panic halts the other cores, keeps its record and
# restarts; a series of stops stays down; stack overruns caught; a hanging kernel restarted by the TCO watchdog
tor PANIK-TEST 470 aus=PANIK_TEST werkzeug=mke2fs braucht=kern,kern-panik -- bash tools/kern-test/panik-test.sh
# the laboratory's remote test never needs a hand at the machine (ferntest.rs)
tor FERNTEST-ENDE 310 aus=FERNTEST_ENDE braucht=kern,kern-ferntest -- bash tools/kern-test/ferntest-ende.sh

# ---- drivers in user mode, IOMMU ----

# IOMMU fault injection (emulated VT-d): blocked DMA reported by the fault event, unconfirmed invalidations hold memory back or
# stop the device; AMD-Vi (plan 4.3): QEMU's AMD IOMMU instead of VT-d
tor IOMMU-FEHLER 21 braucht=kern -- bash tools/kern-test/iommu-fehler.sh
tor AMD-VI 9 braucht=kern -- bash tools/kern-test/amd-vi.sh
# Drivers in user mode (SECURITY-AUDIT V-07): the device handle /dev/ultar/pci and ultar-zufallsquelle behind VT-d and interrupt
# remapping, crash and restart. flr: a DMA fault storm with the device behind a root port, the reset gives it back to the next
# driver (7.27; on the root bus it stays stopped). amd: the same driver behind AMD-Vi
tor PCI-GRIFF 85 braucht=kern,programme -- bash tools/kern-test/pci-griff.sh
tor "PCI-GRIFF (flr)" 9 aus=FLR_GRIFF braucht=kern,programme -- env FLR=1 PCI_LOG=out/pci-griff-flr.log bash tools/kern-test/pci-griff.sh
tor "PCI-GRIFF (amd-vi)" 125 aus=AMD_GRIFF braucht=kern,programme -- env IOMMU=amd PCI_LOG=out/pci-griff-amd.log bash tools/kern-test/pci-griff.sh
# A network card driven by a process (ultar-netztreiber) over the handle's frame bridge: the whole wired-network check, cable out
# and in, crash and restart, and the counter-checks (no VT-d, word `kern`): virtio-net; Intel 82574L (MSI); an 82540EM by the
# switch and a Realtek RTL8139 by isolation, both woken by their line interrupt; VMware's vmxnet3 (MSI-X); an Intel 82576 (igb)
tor NETZ-TREIBER 22 braucht=kern,programme -- bash tools/kern-test/netz-treiber.sh
netz_karte() { KARTE=$1 NETZ_TREIBER_LOG=out/netz-treiber-$1.log bash tools/kern-test/netz-treiber.sh; }
tor "NETZ-TREIBER (e1000e)" 158 braucht=kern,programme -- netz_karte e1000e
tor "NETZ-TREIBER (e1000)" 30 braucht=kern,programme -- netz_karte e1000
tor "NETZ-TREIBER (rtl8139)" 34 braucht=kern,programme -- netz_karte rtl8139
tor "NETZ-TREIBER (vmxnet3)" 34 braucht=kern,programme -- netz_karte vmxnet3
tor "NETZ-TREIBER (igb)" 22 braucht=kern,programme -- netz_karte igb
# The USB host controller driven by a process: keyboard and mouse as virtual input devices, unplug and plug, crash and restart;
# the HDA sound card (sound both ways over the sound bridge, 440 Hz in what the card played); the virtio-gpu screen (the
# console on the kernel's picture memory, a mode change); a disk (the block bridge and the processor on loan, with one
# processor and with two; virtio-blk, NVMe, AHCI). Each with the counter-check without VT-d
tor USB-TREIBER 130 braucht=kern,programme -- env TEILE=rest bash tools/kern-test/usb-treiber.sh
tor "USB-TREIBER (ton)" 25 allein braucht=kern,programme -- env TEILE=ton USB_TREIBER_LOG=out/usb-treiber-ton.log bash tools/kern-test/usb-treiber.sh
tor TON-TREIBER 27 allein braucht=kern,programme -- bash tools/kern-test/ton-treiber.sh
tor ANZEIGE-TREIBER 34 braucht=kern,programme -- bash tools/kern-test/anzeige-treiber.sh
tor PLATTEN-TREIBER 160 braucht=kern,programme -- bash tools/kern-test/platten-treiber.sh
# Faults of every driver class that runs as a process, from one injector at the device handle of a test kernel: killed, hanging,
# garbage in its DMA buffers, real DMA faults, a crash loop - the device works again after each, nothing leaks (7.27)
tor TREIBER-RECOVERY 220 aus=TREIBER_RECOVERY braucht=kern,kern-recovery,programme -- bash tools/kern-test/treiber-recovery.sh
# Drivers of the kernel taken off their devices and given back 40 times through sysfs (OFFEN-PLAN 3.20); the kernel's xHCI driver
# with its interrupt and with a controller that gives up (4.7b, 7.18); NVMe and SATA drives that fail or do not answer (7.18),
# a data disk whose journal cannot be written
tor TREIBER-ABBAU 47 braucht=kern -- bash tools/kern-test/treiber-abbau.sh
# PCI Express while the system runs: hot-plug slots, a port to the outside (nothing behind it before a yes, 4.10), errors of the
# link (AER), devices that forget what they were told (3.20, 7.18). Driver processes class by class under the service manager:
# one that is killed for good, one that dies at every start, one without a service; the kernel's driver as the way back (7.24)
tor PCI-HOTPLUG 520 frist=1800 braucht=kern,kern-recovery,programme -- bash tools/kern-test/pci-hotplug.sh
tor TREIBER-PROZESS 180 braucht=kern,kern-recovery,programme -- bash tools/kern-test/treiber-prozess.sh
tor HELLIGKEIT-VM 30 braucht=kern,kern-recovery,programme -- bash tools/kern-test/helligkeit.sh
tor XHCI-KERN 190 braucht=kern,kern-xhci -- bash tools/kern-test/xhci-kern.sh
tor PLATTEN-FEHLER 45 darf="a drive that does not answer" werkzeug=mke2fs,debugfs,e2fsck braucht=kern -- bash tools/kern-test/platten-fehler.sh
# The boot disk driven by a process: a kernel that carries the block driver starts from virtio-blk, NVMe and AHCI through the
# block bridge, the driver is killed while a program writes; fallback to the kernel driver
tor START-PLATTE 230 braucht=kern,kern-start -- env -u IMG ESP="${IMG:-}" bash tools/kern-test/start-platte.sh
# USB hot-plug events (a keyboard added and removed through the QEMU monitor gets its own event node); ultar-devd reads the
# device tree and binds a driver package through it
usb_hotplug() {
  WAIT=180 timeout 360 python3 tools/kern-test/geraete-hotplug.py "$IMG" > "$TMPDIR/hotplug.log" 2>&1 || true
  erwartet "$TMPDIR/hotplug.log" "" "GERAETETEST-USB: ALLES OK"; echo "GERAETETEST-USB: ALLES OK"
}
tor GERAETETEST-USB 46 braucht=kern -- usb_hotplug
tor DEVD-QEMU 12 braucht=kern,programme -- bash tools/kern-test/devd-qemu.sh

# ---- network, cells, attacks ----

# The wired network on every card the kernel drives in VMs (e1000, virtio-net, e1000e, vmxnet3): DHCP lease, DNS, TCP to the
# host, renew, static address, cable out and in; two cards in two networks: the metric and a pulled cable move the default route
tor NETZ 49 aus=NETZ braucht=kern -- bash tools/kern-test/netz-e2e.sh
tor NETZ-ZWEI 6 aus=NETZ braucht=kern -- bash tools/kern-test/netz-zwei.sh
# DHCP: an address another device has is declined, the next one taken (8.5), and a router that was replaced is noticed; two machines: found, paired, files, one loses its power (6.2)
tor DHCP-KONFLIKT 60 braucht=kern -- bash tools/kern-test/dhcp-konflikt.sh
tor VERBUND-ZWEI 130 'urteil=^ok +VERBUND-ZWEI' braucht=kern,programme -- bash tools/kern-test/verbund-zwei.sh
# IPv6: autoconfiguration, sockets, namespaces, barrier, firewall against a played network (3.18); the VPN and its lock (8.5)
tor IPV6-E2E 39 braucht=kern -- bash tools/kern-test/ipv6-e2e.sh
tor VPN-SPERRE 48 braucht=kern -- bash tools/kern-test/vpn-sperre.sh
tor VPN-E2E 34 braucht=kern,programme -- bash tools/kern-test/vpn-e2e.sh
# TCP over a way that loses segments, against Linux' TCP: SACK, timestamps, what is sent again (8.3). As root: the network
# namespace of an ordinary user has no rights where AppArmor restricts them (Ubuntu 24.04 and later, the runners)
tor TCP-VERLUST 150 root werkzeug=unshare,ip braucht=kern -- als_root env IMG="${IMG:-}" bash tools/kern-test/tcp-verlust.sh
# the person's rules for networks and apps with two played networks: the kernel's part, then through the network service (8.2b)
tor KARTEN-E2E 45 braucht=kern -- bash tools/kern-test/karten-e2e.sh
tor REGELN-E2E 60 braucht=kern,programme -- bash tools/kern-test/regeln-e2e.sh
# this device's internet for the devices behind one of its cards: the kernel's part, then through the network service (8.1)
tor HOTSPOT-E2E 90 braucht=kern,programme -- bash tools/kern-test/hotspot-e2e.sh
# signing in at a cable (802.1X): the tests' own server against wpa_supplicant, then the system's services against it (8.5)
tor EAP-PARTNER 60 root werkzeug=wpa_supplicant,unshare,openssl braucht=programme \
  -- als_root env GATE_BIN="${GATE_BIN:-}" bash tools/kern-test/eap-partner.sh
tor EAP-E2E 200 braucht=kern,programme -- bash tools/kern-test/eap-e2e.sh
# SSH into the Ultar kernel end to end: ultar-sshd with a fresh test key only – command + uname, exit code, scp 1 MiB up/down
# (sha256 equal), sftp ls, a foreign key and password auth rejected, sequential and parallel sessions, a shell with a terminal
tor SSH 100 aus=SSH braucht=kern,programme -- bash tools/kern-test/ssh-e2e.sh
# Network isolation of cells: network namespaces with their own loopback, the "internet only" barrier (no host loopback, device
# address, LAN, broadcast; DNS only to the leased server), PDEATHSIG; single files in a cell's view and chown inside a cell
tor ZELL-NETZ 10 aus=ZELL_NETZ braucht=kern -- bash tools/kern-test/zell-netz-e2e.sh
tor ZELL-BIND 3 aus=ZELL_BIND braucht=kern -- bash tools/kern-test/zell-bind-e2e.sh
# Attacks over the network on the firewall (S-10): an attacker in a Linux network namespace scans all 65535 ports, sends
# 15 000 broken frames, ARP and SYN floods and blind RSTs - nothing is reachable while closed, the opened port stays reachable
tor ANGRIFF 263 aus=ANGRIFF root werkzeug=ip braucht=kern -- bash tools/kern-test/angriff-test.sh
# Fuzzing of the whole system call entry (P4.7): a fixed and a new seed, unfiltered and under the filter, and the new seed as
# root with rights (the seed of a failure is in the protocol); allocation failure injection (P4.5): refused memory is ENOMEM,
# never a stop, a leak, wrong data or an inconsistent ext4
tor SYSFUZZ 40 frist=900 braucht=kern -- bash tools/kern-test/sysfuzz.sh
# fork shares its pages and copies them at the first write, with and without KPTI: forktest, and the time of a fork of
# 500 MiB (OFFEN-PLAN 3.16)
tor FORK-KOPIE 60 braucht=kern -- bash tools/kern-test/fork-kopie.sh
tor ZUTEILFEHLER 20 braucht=kern -- bash tools/kern-test/zuteilfehler.sh
# Resource groups: the test brings the machine to its memory limits on purpose, once with 512 MiB and once with 2 GiB; the
# shares of the groups (part `anteile`) also with one processor, where their order alone decides who runs (OFFEN-PLAN 7.7)
grenztest() { # MiB [part]
  # a small program in a file longer than the memory limit it starts under (grenztest-grenzen.c)
  mcopy -n -o -i "$IMG" ::/bin/hallo "$TMPDIR/lang"; truncate -s 12M "$TMPDIR/lang"; mcopy -o -i "$IMG" "$TMPDIR/lang" ::/bin/lang
  MEM=$1 WAIT=1500 timeout 1800 python3 tools/kern-test/qtest.py "$IMG" "/bin/grenztest${2:+ $2}" > "$TMPDIR/grenz.log" 2>&1 || true
  grep -aE "FEHLER|GRENZTEST" "$TMPDIR/grenz.log" | tail -40 || true
  erwartet "$TMPDIR/grenz.log" "$1 MiB: " "GRENZTEST: ALLES OK" ${2:-"ein Programm startet, dessen Datei"}; echo "GRENZTEST: ALLES OK ($(grep -ac '^ok ' "$TMPDIR/grenz.log") checks)"
}
tor "GRENZTEST (512 MiB)" 37 braucht=kern -- grenztest 512
[ "${GRENZ_MEM:-512 2048}" = 512 ] || tor "GRENZTEST (2 GiB)" 41 braucht=kern -- grenztest 2048
grenztest_allein() { SMP=1 grenztest 1024 anteile; }
tor "GRENZTEST (ein Prozessor)" 40 braucht=kern -- grenztest_allein

# ---- programs of other systems ----

# What programs of other systems need (exec signal reset, rmdir/unlink, close_range, fchdir, ptys) and what Wine needs (mmap
# address wishes and the second low window, fault siginfo, waitid, the GS base, sigaltstack, MAP_SHARED on files)
tor FREMD-KERN 4 aus=FREMD_KERN braucht=kern -- bash tools/kern-test/fremd-kern.sh
tor WINE-KERN 4 aus=WINE_KERN darf="no memory for another program" braucht=kern -- bash tools/kern-test/wine-kern.sh
# A program from another system the way a person gets it: install through the service, start through the launcher in its cell
# behind the bridge, screenshot, stop, removal
tor FOREIGN-APP-KERN 215 aus=FOREIGN_APP root werkzeug=mmdebstrap braucht=kern,programme,fremdbereich -- bash tools/kern-test/foreign-app-kern.sh
# … and through the surfaces a person uses (2.19, 2.20): the package opened in Files, the system dialog, its window used, closed and
# started from the grid, Settings and the removal there, read from the screen; the check for a device (geraet-fremd.sh); a GTK 4
# program asks for a file and gets the system's window (9.6d)
tor "APPS-FUNKTION (fremd)" 340 aus=FOREIGN_APP kvm root werkzeug=tesseract,mmdebstrap braucht=kern,programme,fremdbereich \
  -- env PARTS=fremd MEM=4096 SHOTS=out/apps-funktion-fremd/bild bash tools/kern-test/apps-funktion.sh
# Windows programs with the area their component has (OFFEN-PLAN 3.16): Wine's prefix, its server, a program; emulated it takes hours
tor "FOREIGN (Windows)" 600 aus=WINE_E2E frist=2700 kvm root werkzeug=mmdebstrap braucht=kern,programme,fremdwindows \
  -- env DEB= MEM=2700 WAIT=1200 bash tools/kern-test/foreign-e2e.sh
# … and the window of one, used as a person uses it: typed into, a menu, pulled larger and smaller, closed (OFFEN-PLAN 2.19)
tor "FOREIGN-FENSTER (Windows)" 180 aus=WINE_E2E frist=2700 kvm root werkzeug=tesseract,mmdebstrap braucht=kern,programme,fremdwindows \
  -- env HAND=1 WINDOWS=1 SHOT=out/foreign-fenster/windows bash tools/kern-test/foreign-app-kern.sh
# … and one that asks for a file: the system's file window comes instead of Wine's own (OFFEN-PLAN 9.6d)
tor "APPS-FUNKTION (fremd, Windows)" 240 aus=WINE_E2E frist=2700 kvm root werkzeug=tesseract,mmdebstrap braucht=kern,programme,fremdwindows \
  -- env PARTS=fremd APPS_ONLY=dialog-windows WINDOWS=1 MEM=4096 SHOTS=out/apps-funktion-windows/bild bash tools/kern-test/apps-funktion.sh
# USB network: bind, MAC, DHCP, ping, TCP, unplug and replug on RNDIS; CDC-ECM cannot be driven in QEMU (the driver, like Linux,
# picks the device's RNDIS configuration first): "TEILWEISE cdc-ecm"
tor USBNET 16 aus=USBNET 'urteil=^USBNET: (ALLES OK|TEILWEISE cdc-ecm)' braucht=kern -- bash tools/kern-test/usb-net-e2e.sh

# ---- file systems, encryption, removable drives ----

tor ZELLTEST-EXT4 2 werkzeug=mke2fs braucht=kern -- bash tools/kern-test/zell-ext4.sh
tor RECHTETEST-EXT4 63 werkzeug=mke2fs,debugfs braucht=kern -- bash tools/kern-test/rechte-ext4.sh
# durable ext4 writes (extent trees, honest fsync/close) through a hard stop, 1 KiB and 4 KiB blocks; a file beyond the kernel's
# memory limit goes to the disk piece by piece; a data file system grown by ultar-ext4grow
tor "EXT4TEST (1 KiB)" 13 'urteil=^ok +EXT4TEST: ALLES OK' werkzeug=mke2fs,debugfs,e2fsck braucht=kern -- env EXT4_BLOCK=1024 bash tools/kern-test/ext4-durable.sh
tor "EXT4TEST (4 KiB)" 13 'urteil=^ok +EXT4TEST: ALLES OK' werkzeug=mke2fs,debugfs,e2fsck braucht=kern -- env EXT4_BLOCK=4096 bash tools/kern-test/ext4-durable.sh
tor GROSSDATEI 150 werkzeug=mke2fs,debugfs,e2fsck braucht=kern -- bash tools/kern-test/ext4-gross.sh
tor GROWTEST 13 werkzeug=mke2fs,debugfs,e2fsck braucht=kern,programme -- bash tools/kern-test/ext4-grow.sh
# … and grown on a disk that was used before, behind the checksums per block: what nobody wrote cannot be read there
tor GEBRAUCHT 90 werkzeug=mke2fs,e2fsck braucht=kern,programme -- bash tools/kern-test/gebraucht.sh
# threads of one program run on several cores at once (measures the gain)
tor MEHRKERN 130 allein 'urteil=^ok +MEHRKERN' braucht=kern -- bash tools/kern-test/mehrkern.sh
# encrypted data partition (LUKS2): the format against cryptsetup, kernel decryption against dm-crypt, the unlock at start on the
# console and on the graphical screen, the checksums of its blocks; a power cut on /data (7.34 c)
tor LUKS2-Interop 9 root 'urteil=^LUKS2-Interop: bestanden' werkzeug=cryptsetup,mke2fs braucht=programme -- sh tools/kern-test/luks-interop.sh
tor CRYPTTEST 330 root 'urteil=^ok +PRUEFSUMME: damaged marks' werkzeug=cryptsetup,debugfs braucht=kern,programme -- bash tools/kern-test/crypt-data.sh
tor STROMAUSFALL 64 'urteil=^ok +STROMAUSFALL: every sector' werkzeug=mke2fs,debugfs braucht=kern,programme -- bash tools/kern-test/stromausfall.sh
# … and while a Linux area is unpacked, whose files are not waited for one by one; and onto a disk without room (3.34)
tor AUSPACKEN 150 werkzeug=mke2fs,debugfs,e2fsck braucht=kern,programme -- bash tools/kern-test/auspacken.sh
# disks of other systems: NTFS and exFAT mounted read-only below /media (9.10e); sticks written by the kernel (9.10c, 9.9d):
# FAT32, exFAT and ext4, fsck on the host, a hard stop in the middle of writing repaired at the next mount. Both make their
# file systems through loop mounts (until 24.12.2026 they were skipped in every run of the CI)
tor FREMD-PLATTEN 85 root werkzeug=mkntfs,ntfs-3g,mkfs.exfat braucht=kern -- als_root env SMP="$SMP" IMG="${IMG:-}" bash tools/kern-test/fremd-platten.sh
tor STICK-SCHREIBEN 53 root werkzeug=mkfs.fat,mkfs.exfat,fsck.exfat braucht=kern -- als_root env SMP="$SMP" IMG="${IMG:-}" bash tools/kern-test/stick-schreiben.sh
# put in, ejected, pulled out (9.10d); a new file system (9.9d)
tor STICK-WECHSEL 60 werkzeug=fsck.fat,debugfs braucht=kern -- bash tools/kern-test/stick-wechsel.sh
# the encrypted backup on FAT32 and exFAT: versions, the way back, damage, a hard stop in the middle of a run (11.23 b)
tor SICHERUNG 180 werkzeug=mkfs.exfat,fsck.exfat,fsck.fat braucht=kern,programme -- bash tools/kern-test/sicherung.sh
tor STICK-FORMATIEREN 42 werkzeug=fsck.fat,debugfs braucht=kern,programme -- bash tools/kern-test/stick-formatieren.sh
# the scripts somebody runs on a device: files, disk and a stick of their own (geraet-platte.sh, geraet-stick.sh)
tor GERAET-SKRIPTE 150 werkzeug=mke2fs,fsck.fat braucht=kern,programme -- bash tools/kern-test/geraet-skripte.sh
# and those of the mesh (geraet-verbund.sh, geraet-gegenstelle.sh); it builds their test programs itself: full depth only
[ "${KERN_TIEFE:-}" = voll ] || export GERAET_VERBUND="${GERAET_VERBUND:-0}"
tor GERAET-VERBUND 420 aus=GERAET_VERBUND frist=2700 werkzeug=mke2fs,e2fsck,debugfs braucht=kern,programme -- bash tools/kern-test/geraet-verbund-vm.sh
# whole disks and encrypted drives (9.9a-9.9c, 9.13): partitions made, enlarged, renamed and deleted with their files, the
# system's own disk refused, a stick with a password over a restart, a disk that erases itself
tor PLATTEN 35 werkzeug=sgdisk,cryptsetup,debugfs,e2fsck,fsck.exfat braucht=kern,programme -- bash tools/kern-test/platten.sh

# ---- services, session, apps ----

# The service manager starts the system services as their own users; the launcher runs apps in cells with their own users, groups
# and permissions, a malicious app stays in its cell; the helper changes documents only after a yes
tor INIT 10 braucht=kern,programme -- bash tools/kern-test/init-e2e.sh
tor LAUNCHER 50 braucht=kern,programme -- bash tools/kern-test/launcher-e2e.sh
# One person at a time: after a power cut in the middle of a change of persons exactly one person's things lie in place, whole
tor PERSONEN 150 werkzeug=mke2fs,debugfs,e2fsck braucht=kern,programme -- bash tools/kern-test/personen.sh
tor HELFER 130 braucht=kern,programme -- bash tools/kern-test/helfer-e2e.sh
# The desktop session: compositor, authd, lock screen, system dialogs and the shell as their own users; locked with Super+L and
# unlocked with the test password through the virtual keyboard
tor DESKTOP 105 braucht=kern,programme -- bash tools/kern-test/desktop-e2e.sh
# Every system app of the image through the launcher onto the screen, then used with keyboard and pointer, crashed, with a full
# disk, restarted, measured
tor APPS 390 lauf=apps aus=APPS_E2E frist=9000 braucht=kern,programme -- bash tools/kern-test/apps-e2e.sh
tor APPS-FUNKTION 600 lauf=apps aus=APPS_FUNKTION frist=9000 werkzeug=tesseract braucht=kern,programme -- bash tools/kern-test/apps-funktion.sh
# … and what the desktop shell adds to them: the clipboard's history, the window menu, a second display with picture and bar
tor "APPS-FUNKTION (huelle)" 150 lauf=apps aus=APPS_FUNKTION werkzeug=tesseract braucht=kern,programme \
  -- env PARTS=huelle SHOTS=out/apps-funktion-huelle/bild bash tools/kern-test/apps-funktion.sh
# … and “Remote view” with a second device: two machines on one cable, paired; asked, declined, allowed, seen, typed into
tor "APPS-FUNKTION (fern)" 200 lauf=apps aus=APPS_FUNKTION werkzeug=tesseract braucht=kern,programme \
  -- env PARTS=fern MEM=2048 SHOTS=out/apps-funktion-fern/bild bash tools/kern-test/apps-funktion.sh
# The display and account services (keep-or-revert across service crashes); every page of the Settings app on the real settings
# service in three languages; the services behind the shell (power, session, notifications, calendar, audio; power off via init)
tor SVC 14 braucht=kern,programme -- bash tools/kern-test/svc-e2e.sh
tor SETTINGS 26 braucht=kern,programme -- bash tools/kern-test/settings-e2e.sh
tor DIENSTE 32 braucht=kern,programme -- bash tools/kern-test/dienste-e2e.sh
# The phone with the test-double modem; sound for calls at the card's pace, the same through a USB sound card (recording needs a
# real one); the camera node with a scripted USB camera over an isochronous and a bulk endpoint; Bluetooth: USB controller
# node, ultar-btd on it as its own user, virtual input devices
tor TELEFON 10 braucht=kern,programme -- bash tools/kern-test/telefon-e2e.sh
tor PCM-E2E 44 allein braucht=kern,programme -- bash tools/kern-test/pcm-e2e.sh
tor USB-TON-E2E 6 allein braucht=kern,programme -- bash tools/kern-test/usb-ton-e2e.sh
tor KAMERA-E2E 60 braucht=kern,programme -- bash tools/kern-test/kamera-e2e.sh
tor BT 6 braucht=kern,programme -- bash tools/kern-test/bt-e2e.sh

# ---- installation (job "installer") and the VMware disk (job "eingabe") ----

# Installer mode: whole-disk nodes only on an installation medium, only for the installer's identity, the boot disk never a target
tor INSTALLER-DISK 8 braucht=kern -- bash tools/kern-test/installer-disk.sh
# The graphical installation from A to Z: medium + empty disk, driven by keys, Restart on the last step, then the installed disk
# alone with the account it was given. Then the ways it can go wrong and the remote installation (installer-e2e.sh):
#   FEHLT    a spec that cannot be carried out: reason on console, medium and step 1; Ctrl+Alt+Del and Cancel restart
#   ABSTURZ  the installer killed while it writes: init starts it again, Cancel says that the target is partly written
#   USED     a target full of old bytes: the block marks must not take them for their own (7.35 i)
#   UNTER    a medium below the rollback floor is refused before anything is erased (7.35 l)
installation() { mkdir -p "$ULTAR_TOR_LOGS"; env "$@" BIN="$GATE_BIN" KEEP_LOG="$ULTAR_TOR_LOGS" bash tools/kern-test/installer-e2e.sh; }
I="lauf=installer aus=INSTALLER_E2E frist=3600 werkzeug=openssl braucht=kern-verity,lader,programme"
# shellcheck disable=SC2086 # the options are words
{
  tor INSTALLER 570 $I -- installation
  tor "INSTALLER (FEHLT)" 77 $I -- installation FEHLT=1 FERN=1 G1=1
  tor "INSTALLER (ABSTURZ)" 61 $I -- installation ABSTURZ=1 FERN=1 G1=1
  tor "INSTALLER (USED)" 40 $I -- installation USED=1 DISK_MIB=4096 FERN=1 G1=1
  tor "INSTALLER (UNTER)" 121 $I werkzeug=openssl,swtpm -- installation UNTER=1 FERN=1
}
# The VMware machine's own disk (make-vmware.sh, once for all of them), driven only through emulated USB and PS/2 input devices:
# locked at start, unlock, start menu, the apps; screens of 1280x800, 1920x1080 and 1024x768, and a Bluetooth controller
eingabe() { INPUT_RUNS=$1 VMDK=$V/abbild/UltarOS-v2.vmdk VM_PASSWORD_FILE=$V/abbild/test.password ULOG_BIN=$GATE_BIN/ulog bash tools/vm/vmware-input-e2e.sh; }
for lauf in usb ps2 usb-hd usb-xga bt; do
  tor "VMWARE-INPUT-E2E ($lauf)" "$([ "$lauf" = bt ] && echo 100 || echo 610)" lauf=eingabe aus=VMWARE_INPUT frist=3600 werkzeug=tesseract \
    braucht=abbild,programme -- eingabe "$lauf"
done
# … and the same disk when nothing can be stored on its data partition: an ext4 feature nobody here knows, a damaged journal.
# The person signs in as before and is told, no service falls, not a byte is written
daten_nur_lesen() { VMDK=$V/abbild/UltarOS-v2.vmdk VM_PASSWORD_FILE=$V/abbild/test.password OUT=$ULTAR_TOR_LOGS bash tools/kern-test/daten-nur-lesen.sh; }
tor DATEN-NUR-LESEN 230 lauf=eingabe aus=VMWARE_INPUT werkzeug=tesseract,debugfs braucht=abbild -- daten_nur_lesen
# The image without the device mesh (OFFEN-PLAN 6.6), made of the same programs, looked into, started and driven once. It needs
# the ordinary image only so that both are not built at once: make-vmware.sh works in one folder
ohne_verbund() { BIN=$GATE_BIN bash tools/vm/abbild-ohne-verbund.sh; }
tor ABBILD-OHNE-VERBUND 900 lauf=eingabe aus=VMWARE_INPUT frist=4500 werkzeug=tesseract,debugfs \
  braucht=abbild,kern-verity,lader,programme -- ohne_verbund

# ---- the run ----

[ -z "$BEFEHL" ] || { echo "ci.sh: no gate $BEFEHL"; exit 2; }
case "${1:-}" in
  --liste) if [ "${2:-}" = --roh ]; then cat "$LISTE"; else sed 's/\x1f/ /g' "$LISTE"; fi; exit 0 ;;
  --plan) python3 -I tools/kern-test/tore.py "$LISTE" --plan --teile "${KERN_TEILE:-5}" "${@:2}"; exit ;;
  --deckung) python3 -I tools/kern-test/tore.py "$LISTE" "$@"; exit ;;
  --tor) shift; set -- --nur "$@" ;;
  --lauf) set -- --lauf "${2:?--lauf RUN}" ;;
  "") [ -z "${KERN_TEIL:-}" ] || set -- --lauf kern --teile "${KERN_TEILE:-5}" --teil "$KERN_TEIL" ;;
  *) echo "ci.sh: $1?"; exit 2 ;;
esac
echo "ci: $([ -n "${ULTAR_KVM_NOTE:-}" ] && echo KVM || echo "TCG (no usable /dev/kvm)"), SMP=$SMP"
rc=0; python3 -I tools/kern-test/tore.py "$LISTE" "$@" || rc=$?
if [ -s "${ULTAR_KVM_NOTE:-/nonexistent}" ]; then
  echo "ci: KVM lost during the run – ACL set again $(grep -c restored "$ULTAR_KVM_NOTE" || true)x, VMs with TCG instead $(grep -c lost "$ULTAR_KVM_NOTE" || true)x (lasting: sudo usermod -aG kvm $(id -un), restart the runner)"
fi
[ "$rc" = 0 ] || { echo "FAIL  ci.sh: not every gate is green (every FAIL line above)"; exit 1; }
if [ -n "${KERN_TEIL:-}" ]; then echo "CI-KERN-TEIL $KERN_TEIL: ALLES OK (every gate of this share ran)"; else echo "CI-KERN: ALLES OK (every gate ran)"; fi
