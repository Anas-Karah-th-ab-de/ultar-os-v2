#!/usr/bin/env bash
# Kernel gate: build the Ultar kernel, boot it in QEMU and prove that
#   1. every device has a driver, 2. the ring-3 test program passes,
#   3. the system bus (ultar-bus) runs on the Ultar kernel,
#   4. the escape tests of the process isolation pass (zelltest: mount/pid namespaces, rights),
#   5. the same for symbolic links on an ext4 disk (zell-ext4.sh; skipped without mke2fs),
#   5a. vfork release at exec and flock (spawntest); durable ext4 writes of large, fragmented files
#       through a hard stop, honest ENOSPC/EIO from fsync and close (ext4-durable.sh), the encrypted
#       data partition: LUKS2 like cryptsetup, decryption like dm-crypt, unlock at start on the console and
#       on the graphical screen (crypt-data.sh), a grown data file system (ext4-grow.sh),
#   5b. identities, file modes and owners, Unix socket nodes and peer credentials, fsync (rechtetest), and the
#       rights of PID 1: those of ultar-init, every right but LOAD_DRIVER (init /bin/rechtetest, RECHTETEST-INIT),
#       links only in an own tmpfs, the host's /tmp keeps EPERM (eigentmp --pruefen, EIGENTMP, OFFEN-PLAN 3.13),
#       and modes/owners/data that reach a writable ext4 disk (rechte-ext4.sh; skipped without e2fsprogs),
#   5c. the device interfaces for ultar-devd (geraetetest: device list, driver register, bind/unbind/rebind of
#       an e1000, driver ABI, uevents, health, rights) and USB hot-plug events (geraete-hotplug.py:
#       a keyboard added and removed through the QEMU monitor), and ultar-devd binding a driver
#       package through them (devd-qemu.sh; DEVD=/UDRV= for prebuilt binaries),
#   5d. wake-ups (weckertest): posix_spawn/vfork release the parent at execve, shutdown/close wake blocked
#       Unix-socket readers, writers and accept, signalfd in threaded processes,
#   5d1. waiting per object (weckziel): an event wakes the threads waiting for exactly this object - 48 threads
#       in read/poll/epoll_wait/select on pipes, eventfds and Unix sockets, about one wake-up per message,
#       epoll_ctl and timerfd_settime from another thread end a wait (more threads: weckziel.sh); the same
#       with 48 TCP/UDP sockets on the loopback (weckziel netz): a segment wakes only its socket's waiter,
#   5d2. the AVX state (avxtest): CPUID OSXSAVE and XCR0 x87|SSE|AVX, YMM registers kept across preemption,
#       sched_yield, signal handlers and fork (the kernel saves programs with xsave64),
#   5e. what a compositor needs (fenstertest): memfd + seals, shared mappings across fork and processes,
#       SCM_RIGHTS, MSG_DONTWAIT, POLLOUT wake-ups, poll timeouts below a second, mremap, fb0 mmap + vblank,
#       owner/group/mode of device nodes, evdev capability ioctls, /sys/class/input; a USB keyboard that
#       comes and goes gets its own event node (geraete-hotplug.py),
#   5e2. power off and restart from a process end the machine (ausschalten.sh, AUSSCHALTEN: ALLES OK),
#   5e3. the shipped kernel has no console, the test kernel's takes commands on an installed system only with
#       developer access; a session whose PID 1 dies starts again (konsole-zu.sh, KONSOLE-ZU: ALLES OK),
#   5f. the same programs on VMware-like hardware without virtio (vmware-like.sh),
#   5f2. virtio-gpu, the kernel's own display driver in VMs: bound, picture, mode change, display-changed event
#       (virtio-gpu.sh, VIRTIO-GPU: ALLES OK; VIRTIO_GPU=0 skips it),
#   5g. the wired network with e1000, virtio-net, e1000e and vmxnet3: /sys/class/net, DHCP lease, DNS, TCP
#       to the host, renew, static address, cable out and in (netz-e2e.sh, NETZ: ALLES OK), and the VMware machine's
#       disk driven only through emulated USB/PS/2 input: locked at start, unlock, start menu, five apps open
#       (tools/vm/vmware-input-e2e.sh, VMWARE-INPUT-E2E: ALLES OK; VMWARE_INPUT=0 skips it),
#   5h. SSH into the Ultar kernel end to end (ssh-e2e.sh, SSH: ALLES OK): ultar-sshd on the Ultar kernel,
#       key only – command + uname, exit code, scp 1 MiB up/down (sha256 equal), sftp ls, a foreign key and
#       password auth rejected, sequential and parallel sessions,
#   5i. network isolation of cells (zell-netz-e2e.sh, ZELL-NETZ: ALLES OK): own loopback per network namespace,
#       the "internet only" barrier, PR_SET_PDEATHSIG,
#   5i2. attacks over the network on the firewall (angriff-test.sh, ANGRIFF: ALLES OK; ANGRIFF=0 skips it): port scan,
#       broken frames, ARP/SYN/RST floods from a Linux network namespace; closed stays invisible, opened stays reachable,
#   5j. single files in a cell's view and chown inside a cell (zell-bind-e2e.sh, ZELL-BIND: ALLES OK): binds
#       of device nodes, files and socket nodes onto files, mount points stay (EBUSY), the right CELL_CHOWN,
#   5k. what programs of other systems need (fremd-kern.sh, FREMD-KERN: ALLES OK): execve resets caught
#       signals, rmdir/unlink each only their own kind, close_range, sync_file_range, msync, fchdir, /dev/ptmx,
#   5l. what Wine needs (wine-kern.sh, WINE-KERN: ALLES OK; with KVM also Wine itself, foreign-e2e.sh): mmap address wishes, waitid, GS base,
#       sigaltstack, fault siginfo, MAP_SHARED on files,
#   5m. a program from another system as a person gets it (foreign-app-kern.sh, FOREIGN-APP-KERN: ALLES OK):
#       mousepad.deb through foreign.install (dialog authorized), started by the launcher in its cell behind
#       ultar-wayland with its own user, screenshot, stop ends the cell, removal leaves nothing,
#   5n. descriptors and paths as on Linux (fdtest, FDTEST: ALLES OK): a file opened write-only cannot be read,
#       *at calls against a descriptor that is no directory are ENOTDIR, a network namespace lists only lo,
#   5o. the system call filter per process (filtertest, FILTERTEST: ALLES OK): the profile "app" refuses mount,
#       ptrace, reboot, modules, unshare and unassigned numbers with EPERM, children/threads/execve inherit it,
#       it only narrows, and random calls with random arguments under it do not stop the kernel; the service
#       profiles "time" (app + clock_settime) and "mount" (app + mount/umount2) add only their call,
#   5o2. address-space layout randomisation (aslrtest, ASLRTEST: ALLES OK, SECURITY-AUDIT V-01): eight starts
#       put program, stack, mmap area and heap at eight different places, fork keeps the parent's layout,
#       and the kernel itself runs at a random place (kaslr.rs, "kaslr an (" in `sicherheit`),
#   5o3. drivers in user mode (pci-griff.sh, PCI-GRIFF: ALLES OK, SECURITY-AUDIT V-07): the device handle
#       /dev/ultar/pci only with the right device_handle and the device in the window, never a device of a
#       kernel driver, no BAR/MSI-X/configuration write beyond the command bits, DMA only in the device's
#       domain; ultar-zufallsquelle drives virtio-rng from a process; a killed driver frees the device
#       and the restarted one takes it over,
#   5o3b. AMD-Vi (amd-vi.sh, AMD-VI: ALLES OK, plan 4.3): QEMU's AMD IOMMU takes over, a domain and an interrupt
#       table per device, the IOMMU checks of iommu-fehler.sh that QEMU 8.2's AMD IOMMU allows, an AMD machine is
#       no longer locked; with AMD_GRIFF=1 (main, nightly) pci-griff.sh once more behind AMD-Vi,
#   5o4. a network card driven by a process (netz-treiber.sh, NETZ-TREIBER: ALLES OK): ultar-netztreiber with
#       the one right device_handle drives virtio-net, the frames cross the handle's frame bridge to the kernel's
#       network stack – the wired-network check of 5n over it, cable out and in, SIGKILL and restart,
#   5o5. the same over an Intel 82574L (KARTE=e1000e, `ultar-netztreiber --e1000`, the card's MSI): handed over
#       because the kernel isolates it; without VT-d, and with the switch word `kern`, the kernel driver keeps it,
#   5o5b. the same over cards without MSI, woken by their line interrupt the kernel watches (svcdev/pci/leitung.rs):
#       an Intel 82540EM (KARTE=e1000, only where the switch names 8086:100e; without it the kernel driver keeps it)
#       and a Realtek RTL8139 (KARTE=rtl8139, 256-byte register BAR in a page of its own; handed over because the
#       kernel isolates it, without VT-d and with `kern` gen-rtl8139 keeps it),
#   5o5c. the same over VMware's vmxnet3 (KARTE=vmxnet3, `ultar-netztreiber --vmxnet3`, MSI-X entry 0 for the
#       queues and the link events): handed over because the kernel isolates it; without VT-d and with `kern`
#       the kernel driver vmxnet3 keeps it,
#   5o5d. the same over an Intel 82576 (KARTE=igb, `ultar-netztreiber --igb`, MSI, queue 0 enabled in RXDCTL/TXDCTL):
#       handed over because the kernel isolates it; without VT-d nobody takes it (the kernel has no driver for it),
#   5o6. the USB host controller driven by a process (usb-treiber.sh, USB-TREIBER: ALLES OK): ultar-usbtreiber
#       drives the xHCI controller behind VT-d, its keyboard and mouse are virtual input devices – key, pointer,
#       unplug and plug, SIGKILL and restart; without VT-d the kernel driver keeps the controller,
#   5o7. the HDA sound card driven by a process (ton-treiber.sh, TON-TREIBER: ALLES OK): ultar-tontreiber drives
#       intel-hda behind VT-d, /dev/ultar/pcm plays and records over the sound bridge (440 Hz in QEMU's WAV),
#       SIGKILL and restart; without VT-d the kernel driver gen-hda keeps the card,
#   5o7b. the virtio-gpu screen driven by a process (anzeige-treiber.sh, ANZEIGE-TREIBER: ALLES OK):
#       ultar-anzeigetreiber shows the console's picture memory (display bridge), a mode change, SIGKILL and
#       restart with the console kept, virtio-gpu-pci and virtio-vga; without VT-d the kernel's virtio-gpu,
#   5o8. a disk driven by a process (platten-treiber.sh, PLATTEN-TREIBER: ALLES OK): ultar-blocktreiber drives a
#       second virtio disk behind VT-d over the block bridge; the kernel path waits in place and lends its
#       processor to the driver (proc::lend) – probe from the console, ext4 mounted and read by a program,
#       SIGKILL and restart, with one processor and with two; without VT-d the kernel driver keeps the disk,
#   5o8b. recovery of every driver class that runs as a process (treiber-recovery.sh, TREIBER-RECOVERY: ALLES OK): one
#       fault injector in a test kernel - killed, hanging, garbage in the DMA buffers, DMA faults, crash loop, leaks,
#   5o8c. kernel drivers unbound and bound again 40 times: disks, sound, network, virtio-gpu (treiber-abbau.sh,
#       TREIBER-ABBAU: ALLES OK): quiet, healthy, no memory left behind, no DMA fault; a disk in use is refused,
#   5o9. the boot disk driven by a process (start-platte.sh, START-PLATTE: ALLES OK): a second kernel image built
#       with KERN_FEATURES=startplatte carries ultar-blocktreiber; the system starts from virtio-blk, NVMe and
#       AHCI behind VT-d through the block bridge, the driver is killed while a program writes and the process
#       that stands by takes over, the ext4 is clean on the host; fallback to the kernel driver; without VT-d
#       the kernel keeps the disk,
#   5p. allocation failure injection (zuteilfehler.sh, ZUTEILFEHLER: ALLES OK): the console command zuteilfehler
#       refuses memory to one program's system calls – every failure ENOMEM, data right, no leak, no bad free,
#       ext4 directories changed under refusal stay consistent (e2fsck clean),
#   5p2. disks of other systems (fremd-platten.sh, FREMD-PLATTEN: ALLES OK; OFFEN 9.10e): an NTFS and an exFAT
#       partition mounted read-only below /media, an Arabic folder name and a 5 MiB file read back byte for byte;
#       needs root (loop mounts), mkntfs, ntfs-3g and mkfs.exfat, otherwise skipped,
#   5p3. removable drives written (stick-schreiben.sh, STICK-SCHREIBEN: ALLES OK; OFFEN 9.10c, 9.9d): three USB
#       sticks (FAT32, exFAT, ext4) mounted writable, files, folders, renames and removal checked on the host by
#       fsck.fat, fsck.exfat and e2fsck and read back; a hard stop in the middle of writing, repaired at the next
#       mount; needs root (loop mounts), mkfs.fat, mkfs.exfat and fsck.exfat, otherwise skipped,
#   5q. fuzzing of the whole system call entry (sysfuzz.sh, SYSFUZZ: ALLES OK): random numbers and edge-case
#       arguments as nobody in a pid namespace, unfiltered and under the filter, fixed and new seed, and once
#       as root with every right but MOUNT, LOAD_DRIVER, RAW_DEVICE, REBOOT and DEVICE_NODES (on a copy of the image),
#   5r. fork without a copy at once (fork-kopie.sh, FORK-KOPIE: ALLES OK; OFFEN-PLAN 3.16): forktest with and without
#       KPTI, the time of a fork of 500 MiB,
#   6. resource groups and memory shortage (grenztest: limits, dynamic protection, the attacks of the
#      security review – nothing may stop the machine), once with 512 MiB and once with 2 GiB.
#   7. the service manager starts the system services as their own users (init-e2e.sh, INIT: ALLES OK); in
#      /proc/ultar/rechte no root process but the test and init (plan 5.6),
#   7d. the desktop session starts locked and unlocks with a typed password (desktop-e2e.sh,
#       DESKTOP: ALLES OK; the same on VMware-like hardware in vmware-like.sh),
#   7d2. every system app of the image starts through the launcher and shows a window with content that stays
#       (apps-e2e.sh, APPS: ALLES OK; APPS_E2E=0 skips it – the CI runs it in its own job apps-kern),
#   7d3. the everyday apps used through the emulated keyboard and pointer: files, crashes, a full partition,
#       a restart, memory, sound, the camera and the rights of each cell (apps-funktion.sh, APPS-FUNKTION: ALLES OK; APPS_E2E=0 too),
#   7a. the app launcher runs apps as their own users in their cells, a malicious app stays in its cell
#       (launcher-e2e.sh, LAUNCHER: ALLES OK),
#   7a2. the helper reads and changes documents through the apps' services in their cells, changes only after a
#       yes (helfer-e2e.sh, HELFER: ALLES OK),
#   7b. the display and account services under the service manager (svc-e2e.sh, SVC: ALLES OK),
#   7b2. every page of the Settings app on the real settings service (settings-e2e.sh, SETTINGS: ALLES OK),
#   7c. the system services behind the desktop shell (dienste-e2e.sh, DIENSTE: ALLES OK); in /proc/ultar/rechte
#       no root process but the test and init, every service with the user, rights and filter of its file,
#   7e. the phone: ultar-calld with the test-double modem and the phone app (telefon-e2e.sh, TELEFON: ALLES OK),
#       and the sound card's call streams /dev/ultar/pcm (pcm-e2e.sh, PCM-E2E: ALLES OK) and the camera
#       node /dev/ultar/kamera (kamera-e2e.sh, KAMERA-E2E: ALLES OK),
#   7f. installer mode: whole-disk nodes for the installer only (installer-disk.sh, INSTALLER-DISK: ALLES OK) and
#       the graphical installation from A to Z, the restart from its last step and the first start of the
#       installed disk (installer-e2e.sh, INSTALLER: ALLES OK; INSTALLER_E2E=0 skips it, about 15 minutes
#       under TCG),
#   7g. Bluetooth: a USB controller (usb-redir + bt-usb.py) through /dev/ultar/hci0, ultar-btd sets it up as its own
#       user, its keyboards through /dev/ultar/uinput (bt-e2e.sh, BT: ALLES OK; virtual input devices alone:
#       bttest uinput in the first boot, BTTEST-UINPUT: ALLES OK),
#   8. the A/B start chain with the real updater, as its own user 841 under its filter (ab-test.sh; AB_TEST=0 skips it).
#   8a. right after the kernel build: the loader's start-image signature – signed kernel starts, changed/unsigned/
#       foreign-key kernel refused, fallback to the confirmed slot and to RESCUE.EFI (kernel in rescue mode), the
#       release loader refuses the development key (startbild-signatur.sh, STARTBILD: ALLES OK; STARTBILD=0 skips it).
#   8b. then Secure Boot with own PK/KEK/db, the loader's rollback floor (UEFI variable + TPM anchor), the rescue
#       floor and its TPM measurement, the release chain's Authenticode (release loader and installation medium,
#       test-authenticode.sh first) (secureboot.sh, SECUREBOOT: ALLES OK; SECUREBOOT=0 skips it; needs openssl
#       sbsigntool python3-virt-firmware, swtpm for the TPM part, softhsm2 + opensc for the token check).
#   8c. at the end: the kernel stop and its protections (panik-test.sh, PANIK-TEST: ALLES OK; K-08/K-09): a panic halts
#       the other cores, keeps its record in a firmware variable and restarts, the next start shows it; a series of
#       stops stays down; kernel stack overrun caught by the guard page; user stacks caught (stapeltest); a hanging
#       kernel restarted by the TCO watchdog (with counter-check); a test kernel (ULTAR_TEST_FEHLER) refused by the gate.
#   0. before the boots: regressions of the owner's VMware reports – Files' list view and the quick settings by
#      real clicks through the compositor, the launcher's page argument (ui-regress.sh, UI-REGRESS: ALLES OK).
# Needs: rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools gcc e2fsprogs, and for
# FOREIGN-APP-KERN mmdebstrap and root or `sudo -n` (the Linux area is built as root by make-linux-runtime.sh)
# BUSCK=<file>: use this prebuilt ultar-bus selfcheck instead of building it from the workspace.
set -euo pipefail
cd "$(dirname "$0")/../.."
# With a usable /dev/kvm every test VM runs with KVM (tools/kern-test/kvm-shim) and gets more processors;
# without it (or ULTAR_KVM=0) it stays pure emulation with two. Never fewer than two: WECKZIEL (a writer that
# computes while its reader must run on another core) and the SMP tests need a second core – a hosted runner
# with 2 or 3 processors gave SMP=1 from 12.12.2026 on, and WECKZIEL hung for 46 s on every run. The tests run one after another.
export PATH="$PWD/tools/kern-test/kvm-shim:$PATH"
if [ "${ULTAR_KVM:-1}" != 0 ] && [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
  export SMP="${SMP:-$(( $(nproc) / 2 > 8 ? 8 : $(nproc) / 2 < 2 ? 2 : $(nproc) / 2 ))}"
  echo "ci: KVM, SMP=$SMP"
  # the shim notes here each time it had to set the runner's KVM ACL again or could not (summary at the end)
  export ULTAR_KVM_NOTE="${ULTAR_KVM_NOTE:-$(mktemp)}"
else
  echo "ci: TCG (no usable /dev/kvm), SMP=${SMP:-2}"
fi
# the build changes no checked-in file (device report 11.12., B4: three test programs were checked in, every kernel
# build wrote them again and tools/release/build-release.sh then refused the checkout as not clean)
CHECKOUT_BEFORE=$(git status --porcelain --untracked-files=no 2>/dev/null || true)
IMG=1 bash scripts/build-kern.sh >/dev/null
CHECKOUT_AFTER=$(git status --porcelain --untracked-files=no 2>/dev/null || true)
if [ "$CHECKOUT_BEFORE" != "$CHECKOUT_AFTER" ]; then
  echo "FAIL  the kernel build changed checked-in files:"
  diff <(echo "$CHECKOUT_BEFORE") <(echo "$CHECKOUT_AFTER") | grep '^[<>]' | head -10
  exit 1
fi
echo "ok    the kernel build leaves the checkout as it was"
# the kernel under test is the shipped one: built without the laboratory feature ferntest (OFFEN-PLAN 7.1b)
FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi \
  || { echo "FAIL  kernel built with ferntest"; exit 1; }
echo "ok    kernel without ferntest (mark FERNTEST=AUS)"
# ... and without the GPL-2.0 DisplayLink driver (cargo feature displaylink)
DISPLAYLINK_LABOR=0 bash tools/release/check-kern-gpl.sh kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi \
  || { echo "FAIL  kernel built with displaylink (GPL)"; exit 1; }
echo "ok    kernel without GPL code (mark DISPLAYLINK=AUS)"
# ... and without the kernel console, which the test image's kernel has for the gates (cargo feature konsole)
bash tools/release/check-kern-konsole.sh kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi \
  || { echo "FAIL  kernel built with the console"; exit 1; }
echo "ok    kernel without console (mark KONSOLE=AUS)"
# SA-1 V-09: a red gate does not end the run – the gates after it still run, so one failure never hides another
# (before, everything behind the first red gate simply did not run). The run is red at its end; only the build and
# the four checks of the built kernel above stop at once, for nothing after them would mean anything.
GATES_FAILED=0
gate_failed() { GATES_FAILED=$((GATES_FAILED + 1)); echo "ci:   gate failed ($GATES_FAILED so far), the run goes on"; }
# the last line of a gate that passed, everything of one that did not (before: only its last line, 24.12.2026)
brief() { local t; t=$(cat); if grep -aq '^FAIL' <<<"$t"; then printf '%s\n' "$t"; else tail -n 1 <<<"$t"; fi; }
# KERN_TEIL=1..5 runs only that share of the gates (the CI runs the five side by side, about 20 minutes each instead of
# 95 in a row, 23.12.2026); empty: all of them. Every gate below stands in exactly one share.
KERN_TEIL="${KERN_TEIL:-}"
case "$KERN_TEIL" in "" | [1-5]) ;; *) echo "FAIL  ci.sh: KERN_TEIL=$KERN_TEIL (1 to 5 or empty)"; exit 1 ;; esac
teil() { [ -z "$KERN_TEIL" ] || [ "$KERN_TEIL" = "$1" ]; }
if teil 1; then # start chain, sealing, unit tests, the base boots, IOMMU, driver handle, network drivers
# start-image signature (P3.2/P3.5/P3.7): the loader starts only signed kernels and a signed RESCUE.EFI, falls back
# to the other slot and to the rescue image (startbild-signatur.sh, STARTBILD: ALLES OK; 6 starts, about 2 minutes
# under TCG; the kernel just built is used). STARTBILD=0 skips it.
if [ "${STARTBILD:-1}" = 0 ]; then
  echo "skip  STARTBILD (STARTBILD=0)"
else
  SBLOG=$(mktemp)
  KERN=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi timeout 1200 bash tools/kern-test/startbild-signatur.sh >"$SBLOG" 2>&1 || true
  if grep -q "^STARTBILD: ALLES OK" "$SBLOG"; then
    echo "ok    $(grep '^STARTBILD:' "$SBLOG") $(grep -o 'StartImage incl.*' "$SBLOG" || true)"
  else
    echo "FAIL  STARTBILD"; { grep -E "^(FAIL|STARTBILD)" "$SBLOG" | tail -20; } || true; tail -15 "$SBLOG" || true; gate_failed
  fi
fi
# Secure Boot with own keys, the loader's rollback floor and its TPM measurement (P3.1/P3.3): db-signed loader
# starts, unsigned/changed loader refused by the firmware, kernel needs Authenticode + start-image signature, older
# signed kernel refused once a newer one was confirmed (UEFI variable, NV|BS), PCR 9 event of the started image,
# the floor anchored in TPM NV indices (variable store or TPM indices cleared alone → still refused, restored), an
# older signed RESCUE.EFI refused, the loader's floor bounds the system floor (B-04), start options, slot entry and
# verity root in PCR 9 (B-09), with a TPM no image whose measurement failed starts (B-09 fail-closed, tpm-fault), the
# release loader and the installation medium as the release chain signs them (B-07)
# (secureboot.sh, SECUREBOOT: ALLES OK; 36 starts, about 4 minutes under TCG + a laboratory kernel build).
# SECUREBOOT=0 skips it.
if [ "${SECUREBOOT:-1}" = 0 ]; then
  echo "skip  SECUREBOOT (SECUREBOOT=0)"
else
  SECLOG=$(mktemp)
  KERN=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi timeout 2700 bash tools/kern-test/secureboot.sh >"$SECLOG" 2>&1 || { [ $? != 124 ] || echo "FAIL  secureboot.sh: 45 minutes were not enough" >>"$SECLOG"; }
  if grep -q "^SECUREBOOT: ALLES OK" "$SECLOG"; then
    echo "ok    $(grep '^SECUREBOOT:' "$SECLOG")$(grep -q '^skip' "$SECLOG" && echo ' (TPM part skipped: no swtpm)')"
  else
    echo "FAIL  SECUREBOOT"; { grep -E "^(FAIL|SECUREBOOT)" "$SECLOG" | tail -20; } || true; tail -15 "$SECLOG" || true; gate_failed
  fi
fi
# the data key sealed in the TPM (VS-1, V-05): enrolment, PIN (wrong refused, right opens /data), a foreign boot
# program first → start chain changed, no PIN asked; tpm2-tools as another OS refused; Escape keeps /data locked
# (seal-e2e.sh, SEAL-E2E: ALLES OK; about 5 starts under TCG; needs swtpm and cryptsetup). SEAL=0 skips it.
if [ "${SEAL:-1}" = 0 ]; then
  echo "skip  SEAL-E2E (SEAL=0)"
elif ! command -v swtpm >/dev/null || ! command -v cryptsetup >/dev/null; then
  echo "skip  SEAL-E2E (no swtpm or cryptsetup)"
else
  SEALLOG=$(mktemp)
  KERN=kernel/ultar-kern/target/konsole/ultar-kern.efi timeout 1500 bash tools/kern-test/seal-e2e.sh >"$SEALLOG" 2>&1 || true
  if grep -q "^SEAL-E2E: ALLES OK" "$SEALLOG"; then
    echo "ok    $(grep '^SEAL-E2E:' "$SEALLOG")"
  else
    echo "FAIL  SEAL-E2E"; { grep -E "^(FAIL|SEAL-E2E)" "$SEALLOG" | tail -20; } || true; tail -15 "$SEALLOG" || true; gate_failed
  fi
  # the same with a CRB TPM (start method 7, as most firmware TPMs): TPM2_Shutdown at power-off over the
  # command buffer interface (OFFEN-PLAN 7.25/7.26 c). SEAL_CRB=0 skips it.
  if [ "${SEAL_CRB:-1}" = 1 ]; then
    SEAL_TPM_DEVICE=tpm-crb KERN=kernel/ultar-kern/target/konsole/ultar-kern.efi timeout 1500 \
      bash tools/kern-test/seal-e2e.sh >"$SEALLOG" 2>&1 || true
    if grep -q "^SEAL-E2E: ALLES OK" "$SEALLOG"; then
      echo "ok    $(grep '^SEAL-E2E:' "$SEALLOG") (tpm-crb)"
    else
      echo "FAIL  SEAL-E2E (tpm-crb)"; { grep -E "^(FAIL|SEAL-E2E)" "$SEALLOG" | tail -20; } || true; gate_failed
    fi
  fi
fi
# pure display-driver logic (Intel: register layout, takeover, DP/AUX/EDID, link training, C20 PLL, mode set)
if ! idout=$(cargo test -q --manifest-path drivers/kernel/intel-display/Cargo.toml 2>&1); then
  echo "FAIL  intel-display unit tests"; echo "$idout" | tail -30; gate_failed
fi
echo "ok    intel-display unit tests ($(echo "$idout" | grep -oE '[0-9]+ passed' | head -1))"
# the system call filter's bitmap and profiles (system/core/ultar-sysfilter, used by the kernel)
if ! sfout=$(cargo test -q --manifest-path system/core/ultar-sysfilter/Cargo.toml 2>&1); then
  echo "FAIL  ultar-sysfilter unit tests"; echo "$sfout" | tail -30; gate_failed
fi
echo "ok    ultar-sysfilter unit tests ($(echo "$sfout" | grep -oE '[0-9]+ passed' | head -1))"
# pure GT logic (Intel render/compute side: identification, forcewake, GuC container, WOPCM, upload) and
# pure NPU logic (Intel AI Boost: work point, power sequences, firmware container) and
# pure USB4 logic (control packets, NHI rings, connection manager against a simulated fabric)
# and the block runs of ext4 files read and written piece by piece (drivers/kernel/ext4)
# and the VT-d arithmetic: identity pages without reaching past a region, context entries, domain ids (drivers/kernel/iommu)
# and which processor mitigations a CPU needs (drivers/kernel/cpu-schutz)
# and the button changes of a polled mouse between two polls (drivers/kernel/zeiger)
# and the firewall rules: rule file, inbound default deny, ports for one user, outgoing blocks (drivers/kernel/firewall)
# and the WLAN data path: firmware commands, block-ack sessions, reorder buffer, freeing the send queue (drivers/kernel/iwl)
# and TCP window scaling and congestion control (drivers/kernel/tcp)
# and IPv6: neighbour discovery, autoconfiguration, the barrier (drivers/kernel/ip6)
# and USB networking: CDC-NCM blocks (NTB16/NTB32, gathering of sent frames), AX88179 and RTL8153 (drivers/kernel/usbnetz)
# and writing FAT16/FAT32 and exFAT, with a hard stop after every sector, against fsck.fat/fsck.exfat (drivers/kernel/fatw)
# and AES-256-XTS and SHA-256 with the processor's instructions against the RustCrypto crates (drivers/kernel/krypto-ni)
for crate in intel-gt intel-npu usb4 uac dl3 lvm ext4 iommu cpu-schutz zeiger ringe iwl tcp ip6 firewall usbnetz fatw krypto-ni; do
  if ! cout=$(cargo test -q --manifest-path "drivers/kernel/$crate/Cargo.toml" 2>&1); then
    echo "FAIL  $crate unit tests"; echo "$cout" | tail -30; gate_failed
  fi
  echo "ok    $crate unit tests ($(echo "$cout" | grep -oE '[0-9]+ passed' | head -1))"
done
# what devices report through DMA rings (virtio, NVMe, xHCI, e1000): the checks fed with random input, longer than in
# the unit tests above (random, not coverage-guided; PRE-PRODUCTION-REMEDIATION-PLAN 4.4, coverage-guided is 6.1)
FSEED="${FUZZ_SEED:-$(date +%s)}"; FITERS="${FUZZ_ITERS:-20000000}"
if ! fout=$(FUZZ_ITERS="$FITERS" FUZZ_SEED="$FSEED" cargo test -q --release --manifest-path drivers/kernel/ringe/Cargo.toml fuzz_ 2>&1); then
  echo "FAIL  ringe fuzz (again with FUZZ_SEED=$FSEED)"; echo "$fout" | tail -30; gate_failed
fi
echo "ok    ringe fuzz ($(echo "$fout" | grep -oE '[0-9]+ passed' | head -1), $FITERS inputs each, FUZZ_SEED=$FSEED)"
# the loader's pure part (kernel floor, signature roles, slot fallback): release and laboratory build. From /tmp,
# so that kernel/ultar-loader/.cargo/config.toml (UEFI target, build-std) does not apply (SECURITY-AUDIT B-10)
REPO=$PWD
for feat in "" labor; do
  if ! lout=$(cd /tmp && cargo test -q --manifest-path "$REPO/kernel/ultar-loader/Cargo.toml" --lib ${feat:+--features "$feat"} 2>&1); then
    echo "FAIL  ultar-loader unit tests ${feat:-release}"; echo "$lout" | tail -30; gate_failed
  fi
  echo "ok    ultar-loader unit tests ${feat:-release} ($(echo "$lout" | grep -oE '[0-9]+ passed' | head -1))"
done
# regressions of the owner's VMware reports: Files list view, quick settings by real clicks, launcher pages
bash tools/kern-test/ui-regress.sh || gate_failed
if [ -z "${BUSCK:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build --release -p ultar-bus --example selfcheck --target x86_64-unknown-linux-gnu
  BUSCK="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/examples/selfcheck"
fi
mcopy -o -i out/ultar-kern-esp.img "$BUSCK" ::/bin/busck
LOG="${LOG:-$(mktemp)}"
# a second network card (e1000) is the device the bind/unbind cycle of geraetetest works on; first of all the
# console starts rechtetest as PID 1 (`init <program>`): PID 1 gets the rights of ultar-init, not every right (K-11)
# SMEP and SMAP are required (remediation plan 3.4, K-06): TCG emulates both; schutztest demands them "an" and
# provokes a violation of each (the kernel catches the fault, reports it and runs on)
KCPU="${KCPU:-max,+smep,+smap}"
QARGS="${QARGS:-} -netdev user,id=n2 -device e1000,netdev=n2" CPU="$KCPU" SMP="${SMP:-2}" timeout 360 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img "geraete" "sicherheit" "init /bin/rechtetest" "/bin/kerntest" "/bin/busck" "/bin/zelltest" "/bin/rechtetest" "/bin/geraetetest" "/bin/weckertest" "/bin/spawntest" "/bin/fenstertest" "/bin/bttest uinput" "/bin/avxtest" "/bin/schutztest" "/bin/fdtest" "/bin/filtertest" "/bin/aslrtest" "/bin/eigentmp --pruefen" "/bin/weckziel 48 300" "/bin/weckziel netz 48 300" > "$LOG" 2>&1 || true
fail=0
for expect in "alle Geräte haben einen Treiber" "pruefung ok)" "w+x-seiten 0 (ausfuehrbar ausserhalb des kernabbilds 0;" "smap-verstoss gefangen" "smep-verstoss gefangen" "Ergebnis: ALLES OK" "BUS SELFCHECK OK" "ZELLTEST: ALLES OK" "RECHTETEST: ALLES OK" "RECHTETEST-INIT: ALLES OK" "GERAETETEST: ALLES OK" "WECKERTEST: ALLES OK" "SPAWNTEST: ALLES OK" "FENSTERTEST: ALLES OK" "BTTEST-UINPUT: ALLES OK" "AVXTEST: ALLES OK" "SCHUTZTEST: ALLES OK" "FDTEST: ALLES OK" "FILTERTEST: ALLES OK" "ASLRTEST: ALLES OK" "EIGENTMP: ALLES OK" "kaslr an (" "WECKZIEL: ALLES OK" "WECKZIEL-NETZ: ALLES OK"; do
  if grep -q "$expect" "$LOG"; then echo "ok    $expect"; else echo "FAIL  $expect"; fail=1; fi
done
if grep -qiE "kernel panic|PANIK" "$LOG"; then echo "FAIL  kernel panic"; fail=1; fi
grep -o "\[kern\] bereit nach [0-9]* ms" "$LOG" || true
[ "$fail" = 0 ] || { tail -40 "$LOG"; gate_failed; }
# The same with KPTI forced (\ultar\kpti = an): W^X count over both views, the SMAP/SMEP probes and the KPTI
# self-check of the user view (remediation plan 3.4)
KIMG=$(mktemp "${TMPDIR:-/tmp}/kpti-XXXXXX.img"); KFILE=$(mktemp)
cp out/ultar-kern-esp.img "$KIMG"; echo an > "$KFILE"
mmd -i "$KIMG" ::/ultar 2>/dev/null || true
mcopy -o -i "$KIMG" "$KFILE" ::/ultar/kpti
KLOG="${KLOG:-$(mktemp)}"
CPU="$KCPU" SMP="${SMP:-2}" timeout 300 python3 tools/kern-test/qtest.py "$KIMG" "sicherheit" "/bin/kerntest" "/bin/schutztest" > "$KLOG" 2>&1 || true
rm -f "$KIMG" "$KFILE"
for expect in "fremde-kernseiten 0" "selbstpruefung ok" "w+x-seiten 0 (ausfuehrbar ausserhalb des kernabbilds 0;" "smap-verstoss gefangen" "smep-verstoss gefangen" "Ergebnis: ALLES OK" "SCHUTZTEST: ALLES OK"; do
  if grep -aq "$expect" "$KLOG"; then echo "ok    kpti an: $expect"; else echo "FAIL  kpti an: $expect"; fail=1; fi
done
if grep -aqiE "kernel panic|PANIK" "$KLOG"; then echo "FAIL  kpti an: kernel panic"; fail=1; fi
[ "$fail" = 0 ] || { tail -40 "$KLOG"; gate_failed; }
bash tools/kern-test/cpu-schutz-kvm.sh || gate_failed # this computer's CPU under KVM: PCID, INVPCID, speculation registers (7.14, 7.16)
# Many devices: 57 extra PCI functions (seven multifunction slots, one behind a PCIe root port) and four USB
# devices make the generated tables larger than a page; geraetetest reads them in pieces. With this device set
# QEMU 8.2 with one host thread per vCPU (MTTCG) itself crashed (SIGSEGV, exit 139) in about one boot of three at
# SMP=4 while the guest was in its PCI scan, so this boot runs the vCPUs on one host thread (the guest still
# has $SMP processors).
MANY="-device pcie-root-port,id=rp1,chassis=1,slot=1 -device virtio-rng-pci,bus=rp1 -device qemu-xhci,id=xh -netdev user,id=n2 -device e1000,netdev=n2"
for slot in 10 11 12 13 14 15 16; do for fn in 0 1 2 3 4 5 6 7; do
  mf=""; [ "$fn" != 0 ] || mf=",multifunction=on"
  MANY="$MANY -device virtio-rng-pci,addr=0x$slot.$fn$mf"; done; done
for d in usb-kbd usb-mouse usb-tablet usb-kbd; do MANY="$MANY -device $d,bus=xh.0"; done
MLOG="${MLOG:-$(mktemp)}"
QARGS="$MANY -accel tcg,thread=single" SMP="${SMP:-2}" timeout 400 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img "geraete" "/bin/geraetetest" > "$MLOG" 2>&1 || true
big=$(grep -aoE "Tabellen: devices [0-9]+ Bytes" "$MLOG" | grep -oE "[0-9]+" | head -1 || true)
if grep -aq "GERAETETEST: ALLES OK" "$MLOG" && grep -aq "alle Geräte haben einen Treiber" "$MLOG" && [ "${big:-0}" -gt 4096 ]; then
  echo "ok    GERAETETEST: ALLES OK with many devices (device table $big bytes, read in pieces)"
else
  echo "FAIL  GERAETETEST with many devices (device table ${big:-0} bytes)"; { grep -aE "FEHLER|GERAETETEST" "$MLOG" | tail -20; } || true; gate_failed
fi
# IOMMU fault injection (emulated VT-d): blocked DMA reported by the fault event, unconfirmed invalidations
# hold memory back or stop the device (tools/kern-test/iommu-fehler.sh, log out/iommu-fehler.log).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/iommu-fehler.sh > "${IOMMU_SUMMARY:-"${TMPDIR:-/tmp}/iommu-fehler.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${IOMMU_SUMMARY:-"${TMPDIR:-/tmp}/iommu-fehler.txt"}")"
else
  echo "FAIL  IOMMU-FEHLER"; tail -30 "${IOMMU_SUMMARY:-"${TMPDIR:-/tmp}/iommu-fehler.txt"}" || true; gate_failed
fi
# Drivers in user mode (SECURITY-AUDIT V-07): the device handle /dev/ultar/pci and the first driver in user
# mode (ultar-zufallsquelle) behind VT-d and interrupt remapping, crash and restart (tools/kern-test/pci-griff.sh).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/pci-griff.sh > "${PCI_SUMMARY:-"${TMPDIR:-/tmp}/pci-griff.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${PCI_SUMMARY:-"${TMPDIR:-/tmp}/pci-griff.txt"}")"
else
  echo "FAIL  PCI-GRIFF"; tail -40 "${PCI_SUMMARY:-"${TMPDIR:-/tmp}/pci-griff.txt"}" || true; gate_failed
fi
# A DMA fault storm with the device behind a root port: the reset gives the device back to the next driver
# (OFFEN-PLAN 7.27; on the root bus above it stays stopped). FLR_GRIFF=0 skips it.
if [ "${FLR_GRIFF:-1}" = 1 ]; then
  if FLR=1 PCI_LOG=out/pci-griff-flr.log IMG=out/ultar-kern-esp.img bash tools/kern-test/pci-griff.sh \
    > "${TMPDIR:-/tmp}/pci-griff-flr.txt" 2>&1; then
    echo "ok    $(tail -1 "${TMPDIR:-/tmp}/pci-griff-flr.txt") (flr)"
  else
    echo "FAIL  PCI-GRIFF (flr)"; tail -40 "${TMPDIR:-/tmp}/pci-griff-flr.txt" || true; gate_failed
  fi
fi
# AMD-Vi (plan 4.3): QEMU's AMD IOMMU instead of VT-d (tools/kern-test/amd-vi.sh, log out/amd-vi.log), and on
# main/nightly the driver in user mode behind it (pci-griff.sh with IOMMU=amd, log out/pci-griff-amd.log).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/amd-vi.sh > "${TMPDIR:-/tmp}/amd-vi.txt" 2>&1; then
  echo "ok    $(tail -1 "${TMPDIR:-/tmp}/amd-vi.txt")"
else
  echo "FAIL  AMD-VI"; tail -40 "${TMPDIR:-/tmp}/amd-vi.txt" || true; gate_failed
fi
if [ "${AMD_GRIFF:-1}" = 1 ]; then
  if IOMMU=amd PCI_LOG=out/pci-griff-amd.log IMG=out/ultar-kern-esp.img bash tools/kern-test/pci-griff.sh \
    > "${TMPDIR:-/tmp}/pci-griff-amd.txt" 2>&1; then
    echo "ok    $(tail -1 "${TMPDIR:-/tmp}/pci-griff-amd.txt") (amd-vi)"
  else
    echo "FAIL  PCI-GRIFF (amd-vi)"; tail -40 "${TMPDIR:-/tmp}/pci-griff-amd.txt" || true; gate_failed
  fi
fi
# A network card driven by a process (ultar-netztreiber, virtio-net) over the handle's frame bridge: the whole
# wired-network check, cable out and in, crash and restart of the driver (tools/kern-test/netz-treiber.sh).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/netz-treiber.sh > "${NETZ_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/netz-treiber.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${NETZ_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/netz-treiber.txt"}")"
else
  echo "FAIL  NETZ-TREIBER"; tail -40 "${NETZ_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/netz-treiber.txt"}" || true; gate_failed
fi
# The same over an Intel 82574L driven by `ultar-netztreiber --e1000`, with the counter-checks (no VT-d, word `kern`).
if IMG=out/ultar-kern-esp.img KARTE=e1000e NETZ_TREIBER_LOG=out/netz-treiber-e1000e.log bash tools/kern-test/netz-treiber.sh > "${NETZ_E1000_SUMMARY:-"${TMPDIR:-/tmp}/netz-treiber-e1000e.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${NETZ_E1000_SUMMARY:-"${TMPDIR:-/tmp}/netz-treiber-e1000e.txt"}") (e1000e)"
else
  echo "FAIL  NETZ-TREIBER (e1000e)"; tail -40 "${NETZ_E1000_SUMMARY:-"${TMPDIR:-/tmp}/netz-treiber-e1000e.txt"}" || true; gate_failed
fi
# Cards without MSI (line interrupt): an Intel 82540EM by the switch, a Realtek RTL8139 by isolation;
# VMware's vmxnet3 (MSI-X) and an Intel 82576 (igb, MSI) by isolation.
for KARTE_LINE in e1000 rtl8139 vmxnet3 igb; do
  SUM="${TMPDIR:-/tmp}/netz-treiber-$KARTE_LINE.txt"
  if IMG=out/ultar-kern-esp.img KARTE=$KARTE_LINE NETZ_TREIBER_LOG=out/netz-treiber-$KARTE_LINE.log bash tools/kern-test/netz-treiber.sh > "$SUM" 2>&1; then
    echo "ok    $(tail -1 "$SUM") ($KARTE_LINE)"
  else
    echo "FAIL  NETZ-TREIBER ($KARTE_LINE)"; tail -40 "$SUM" || true; gate_failed
  fi
done
fi # teil 1
if teil 2; then # drivers as processes, console, VMware-like hardware, network, SSH
# The USB host controller driven by a process (ultar-usbtreiber): keyboard and mouse as virtual input devices,
# unplug and plug, crash and restart, and the counter-check without VT-d (tools/kern-test/usb-treiber.sh).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/usb-treiber.sh > "${USB_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/usb-treiber.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${USB_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/usb-treiber.txt"}")"
else
  echo "FAIL  USB-TREIBER"; tail -40 "${USB_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/usb-treiber.txt"}" || true; gate_failed
fi
# The HDA sound card driven by a process (ultar-tontreiber): sound both ways over the sound bridge, the tone in
# what the card played, crash and restart, and the counter-check without VT-d (tools/kern-test/ton-treiber.sh).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/ton-treiber.sh > "${TON_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/ton-treiber.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${TON_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/ton-treiber.txt"}")"
else
  echo "FAIL  TON-TREIBER"; tail -40 "${TON_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/ton-treiber.txt"}" || true; gate_failed
fi
# The virtio-gpu screen driven by a process (ultar-anzeigetreiber): the console on the kernel's picture memory
# over the display bridge, a mode change, crash and restart, virtio-gpu-pci and virtio-vga, and the
# counter-check without VT-d (tools/kern-test/anzeige-treiber.sh).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/anzeige-treiber.sh > "${ANZEIGE_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/anzeige-treiber.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${ANZEIGE_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/anzeige-treiber.txt"}")"
else
  echo "FAIL  ANZEIGE-TREIBER"; grep -aE "^FAIL|FEHLER" "${ANZEIGE_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/anzeige-treiber.txt"}" | head -40 || true; gate_failed
fi
# A disk driven by a process (ultar-blocktreiber): the block bridge and the processor on loan, with one
# processor and with two, crash and restart, counter-check without VT-d; virtio-blk, NVMe and AHCI
# (tools/kern-test/platten-treiber.sh).
if IMG=out/ultar-kern-esp.img bash tools/kern-test/platten-treiber.sh > "${PLATTEN_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/platten-treiber.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${PLATTEN_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/platten-treiber.txt"}")"
else
  echo "FAIL  PLATTEN-TREIBER"; grep -aE "^FAIL|FEHLER" "${PLATTEN_TREIBER_SUMMARY:-"${TMPDIR:-/tmp}/platten-treiber.txt"}" | head -80 || true; gate_failed
fi
# Faults of every driver class that runs as a process, from one injector at the device handle of a test kernel:
# killed, hanging, garbage in its DMA buffers, real DMA faults, a crash loop - the device works again after each,
# nothing leaks (treiber-recovery.sh, OFFEN-PLAN 7.27; table in out/treiber-recovery/tabelle.md). TREIBER_RECOVERY=0 skips it.
if [ "${TREIBER_RECOVERY:-1}" = 0 ]; then echo "skip  TREIBER-RECOVERY (TREIBER_RECOVERY=0)"
elif IMG=out/ultar-kern-esp.img bash tools/kern-test/treiber-recovery.sh > "${TMPDIR:-/tmp}/treiber-recovery.txt" 2>&1; then
  echo "ok    $(tail -1 "${TMPDIR:-/tmp}/treiber-recovery.txt")"
else
  echo "FAIL  TREIBER-RECOVERY"; grep -aE "^FAIL|FEHLER" "${TMPDIR:-/tmp}/treiber-recovery.txt" | head -40 || true; gate_failed
fi
# Drivers of the kernel taken off their devices and given back 40 times through sysfs (treiber-abbau.sh, OFFEN-PLAN 3.20).
if bash tools/kern-test/treiber-abbau.sh > "${TMPDIR:-/tmp}/treiber-abbau.txt" 2>&1; then echo "ok    $(tail -1 "${TMPDIR:-/tmp}/treiber-abbau.txt")"; else echo "FAIL  TREIBER-ABBAU"; tail -30 "${TMPDIR:-/tmp}/treiber-abbau.txt"; gate_failed; fi
# The start log on the screen on request (1.2a), a driver that crashes at every start under ultar-init (7.27), the kernel's xHCI driver with its interrupt and with a controller that gives up (4.7b, 7.18), NVMe and SATA drives that fail or do not answer (7.18).
for t in lauter-start init-schleife xhci-kern platten-fehler; do if bash "tools/kern-test/$t.sh" > "${TMPDIR:-/tmp}/$t.txt" 2>&1; then echo "ok    $(tail -1 "${TMPDIR:-/tmp}/$t.txt")"; else echo "FAIL  $t"; tail -30 "${TMPDIR:-/tmp}/$t.txt"; gate_failed; fi; done
# The boot disk driven by a process: the kernel image of this gate is a second one (feature startplatte, the
# block driver inside the image); the script builds it under its own name, the image of the other gates stays
# as it is (tools/kern-test/start-platte.sh).
if bash tools/kern-test/start-platte.sh > "${START_PLATTE_SUMMARY:-"${TMPDIR:-/tmp}/start-platte.txt"}" 2>&1; then
  echo "ok    $(tail -1 "${START_PLATTE_SUMMARY:-"${TMPDIR:-/tmp}/start-platte.txt"}")"
else
  echo "FAIL  START-PLATTE"; grep -aE "^FAIL|FEHLER" "${START_PLATTE_SUMMARY:-"${TMPDIR:-/tmp}/start-platte.txt"}" | head -80 || true; gate_failed
fi
# an Ultar stick beside the disk: the start guards write to the start partition (waechter-stick.sh)
IMG=out/ultar-kern-esp.img bash tools/kern-test/waechter-stick.sh | brief || gate_failed
# Power off and restart from a process end the machine (ACPI first, UEFI ResetSystem as fallback), no exception.
if bash tools/kern-test/ausschalten.sh > "${AUS_LOG:-"${TMPDIR:-/tmp}/ausschalten.log"}" 2>&1; then
  echo "ok    AUSSCHALTEN: ALLES OK"
else
  echo "FAIL  AUSSCHALTEN"; tail -30 "${AUS_LOG:-"${TMPDIR:-/tmp}/ausschalten.log"}" || true; gate_failed
fi
# The kernel console runs every command with the kernel's rights and without a login: an installed system
# offers it only with developer access, and the shipped kernel does not contain it; a session that ends starts again
# (konsole-zu.sh).
if bash tools/kern-test/konsole-zu.sh > "${KONSOLE_ZU_LOG:-"${TMPDIR:-/tmp}/konsole-zu.log"}" 2>&1; then
  echo "ok    $(tail -1 "${KONSOLE_ZU_LOG:-"${TMPDIR:-/tmp}/konsole-zu.log"}")"
else
  echo "FAIL  KONSOLE-ZU"; tail -30 "${KONSOLE_ZU_LOG:-"${TMPDIR:-/tmp}/konsole-zu.log"}" || true; gate_failed
fi
# The same image on VMware-like hardware without any virtio device (AHCI/NVMe, e1000/e1000e, xHCI or PS/2,
# VMware SVGA II): tools/kern-test/vmware-like.sh. VMWARE_LIKE=0 skips it.
if [ "${VMWARE_LIKE:-1}" = 0 ]; then
  echo "skip  VMWARE-LIKE (VMWARE_LIKE=0)"
else
  IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/vmware-like.sh
fi
# The kernel's own display driver in VMs (virtio-gpu.sh): virtio-gpu-pci and virtio-vga, a mode change and the
# host's display-changed event, each judged by a screenshot. VIRTIO_GPU=0 skips it.
if [ "${VIRTIO_GPU:-1}" = 0 ]; then
  echo "skip  VIRTIO-GPU (VIRTIO_GPU=0)"
else
  IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/virtio-gpu.sh
fi
# The wired network on every card the kernel drives in VMs (netz-e2e.sh). NETZ=0 skips it.
if [ "${NETZ:-1}" = 0 ]; then
  echo "skip  NETZ (NETZ=0)"
else
  NLOG="${NETZ_E2E_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/netz-e2e.sh > "$NLOG" 2>&1 && grep -q "^NETZ: ALLES OK" "$NLOG"; then
    grep -E "^(ok|skip)" "$NLOG"; echo "ok    NETZ: ALLES OK"
  else
    echo "FAIL  NETZ"; tail -40 "$NLOG" || true; gate_failed
  fi
fi
# Two cards in two networks (netz-zwei.sh): both reached at once, the metric and a pulled cable move the
# default route (route.rs). Skipped with the wired network (NETZ=0).
if [ "${NETZ:-1}" != 0 ]; then
  ZLOG=$(mktemp)
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/netz-zwei.sh > "$ZLOG" 2>&1 && grep -q "^NETZ-ZWEI: ALLES OK" "$ZLOG"; then
    grep -E "^ok" "$ZLOG"; echo "ok    NETZ-ZWEI: ALLES OK"
  else
    echo "FAIL  NETZ-ZWEI"; tail -40 "$ZLOG" || true; gate_failed
  fi
fi
# SSH into the Ultar kernel end to end (ssh-e2e.sh): the pure-Rust ultar-sshd on the Ultar kernel with a
# fresh test key only – command + uname, exit code, scp 1 MiB up/down (sha256 equal), sftp ls, a foreign key
# and password auth rejected, sequential and parallel sessions; it builds its own static server and disk.
if [ "${SSH:-1}" = 0 ]; then
  echo "skip  SSH (SSH=0)"
else
  SLOG="${SSH_E2E_LOG:-$(mktemp)}"
  if SMP="${SMP:-2}" bash tools/kern-test/ssh-e2e.sh > "$SLOG" 2>&1 && grep -q "^SSH: ALLES OK" "$SLOG"; then
    grep -E "^(ok|skip|info)" "$SLOG"; echo "ok    SSH: ALLES OK"
  else
    echo "FAIL  SSH"; tail -50 "$SLOG" || true; gate_failed
  fi
fi
fi # teil 2
if teil 3; then # cells, attacks, programs of other systems, USB devices (and the kernel stop at the end)
# Network isolation of cells (zell-netz-e2e.sh): network namespaces with their own loopback, the "internet
# only" barrier (no host loopback, device address, LAN, broadcast; DNS only to the leased server), PDEATHSIG.
if [ "${ZELL_NETZ:-1}" = 0 ]; then
  echo "skip  ZELL-NETZ (ZELL_NETZ=0)"
else
  ZLOG="${ZELL_NETZ_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" ZELL_NETZ_LOG="$ZLOG" bash tools/kern-test/zell-netz-e2e.sh > "$ZLOG.out" 2>&1 && grep -q "^ZELL-NETZ: ALLES OK" "$ZLOG.out"; then
    echo "ok    ZELL-NETZ: ALLES OK ($(grep -c '^ok ' "$ZLOG.out") checks)"
  else
    echo "FAIL  ZELL-NETZ"; tail -40 "$ZLOG.out" || true; gate_failed
  fi
fi
# DHCP: an address another device has is declined, the next one taken (8.5)
IMG=out/ultar-kern-esp.img bash tools/kern-test/dhcp-konflikt.sh || gate_failed
IMG=out/ultar-kern-esp.img bash tools/kern-test/verbund-zwei.sh || gate_failed # two machines: found, paired, files (OFFEN-PLAN 6.2)
# IPv6: autoconfiguration, sockets, namespaces, barrier, firewall against a played network (3.18); the VPN lock (8.5)
IMG=out/ultar-kern-esp.img bash tools/kern-test/ipv6-e2e.sh || gate_failed
IMG=out/ultar-kern-esp.img bash tools/kern-test/vpn-sperre.sh || gate_failed
IMG=out/ultar-kern-esp.img bash tools/kern-test/vpn-e2e.sh || gate_failed
# Attacks over the network on the firewall (angriff-test.sh, ANGRIFF: ALLES OK; SECURITY-AUDIT S-10): an attacker in
# a Linux network namespace on a tap bridge scans all 65535 ports, sends 15 000 broken frames, ARP and SYN floods
# and blind RSTs - nothing is reachable while closed (also not a port open only for another user), the opened port
# stays reachable, memory stays stable. About 4 minutes; root or sudo without a password for the bridge (QEMU runs
# as the caller). ANGRIFF=0 skips it; without sudo it is skipped locally and fails in the CI.
if [ "${ANGRIFF:-1}" = 0 ]; then
  echo "skip  ANGRIFF (ANGRIFF=0)"
elif ! { [ "$(id -u)" = 0 ] || sudo -n true 2>/dev/null; } || ! command -v ip >/dev/null; then
  if [ -n "${CI:-}" ]; then echo "FAIL  ANGRIFF (needs root or sudo -n and iproute2)"; gate_failed; fi
  echo "skip  ANGRIFF (no root, sudo -n or ip)"
else
  ALOG="${ANGRIFF_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" timeout 900 bash tools/kern-test/angriff-test.sh > "$ALOG" 2>&1 && grep -q "^ANGRIFF: ALLES OK" "$ALOG"; then
    grep -E "^OK " "$ALOG"; echo "ok    ANGRIFF: ALLES OK"
  else
    # which of the checks failed: the tail below starts after them
    echo "FAIL  ANGRIFF"; grep -aE "^(OK|FEHLER) " "$ALOG" || true; tail -40 "$ALOG" || true; gate_failed
  fi
fi
# Single files in a cell's view and chown inside a cell (zell-bind-e2e.sh): device nodes, a file and a socket
# node bound onto files, mount points cannot be removed, CELL_CHOWN only on the cell's own writable mounts.
if [ "${ZELL_BIND:-1}" = 0 ]; then
  echo "skip  ZELL-BIND (ZELL_BIND=0)"
else
  BLOG="${ZELL_BIND_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" ZELL_BIND_LOG="$BLOG" bash tools/kern-test/zell-bind-e2e.sh > "$BLOG.out" 2>&1 && grep -q "^ZELL-BIND: ALLES OK" "$BLOG.out"; then
    echo "ok    ZELL-BIND: ALLES OK ($(grep -c '^ok ' "$BLOG.out") checks)"
  else
    echo "FAIL  ZELL-BIND"; tail -40 "$BLOG.out" || true; gate_failed
  fi
fi
# What programs of other systems need (fremd-kern.sh): exec signal reset, rmdir/unlink, close_range, fchdir, ptys.
if [ "${FREMD_KERN:-1}" = 0 ]; then
  echo "skip  FREMD-KERN (FREMD_KERN=0)"
else
  FLOG="${FREMD_KERN_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" FREMD_KERN_LOG="$FLOG" bash tools/kern-test/fremd-kern.sh > "$FLOG.out" 2>&1 && grep -q "^FREMD-KERN: ALLES OK" "$FLOG.out"; then
    echo "ok    FREMD-KERN: ALLES OK ($(grep -c '^ok ' "$FLOG.out") checks)"
  else
    echo "FAIL  FREMD-KERN"; tail -40 "$FLOG.out" || true; gate_failed
  fi
fi
# What Wine and other Linux programs need (wine-kern.sh): mmap address wishes and the second low window,
# fault siginfo, waitid, the GS base, sigaltstack, MAP_SHARED on files.
if [ "${WINE_KERN:-1}" = 0 ]; then
  echo "skip  WINE-KERN (WINE_KERN=0)"
else
  WLOG="${WINE_KERN_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" WINE_KERN_LOG="$WLOG" bash tools/kern-test/wine-kern.sh > "$WLOG.out" 2>&1 && grep -q "^WINE-KERN: ALLES OK" "$WLOG.out"; then
    echo "ok    WINE-KERN: ALLES OK ($(grep -c '^ok ' "$WLOG.out") checks)"
  else
    echo "FAIL  WINE-KERN"; tail -40 "$WLOG.out" || true; gate_failed
  fi
  # and Windows programs themselves, with the component's area (OFFEN-PLAN 3.16; WINE_E2E=0: not): with KVM, emulated it takes hours
  [ ! -w /dev/kvm ] || [ "${WINE_E2E:-1}" = 0 ] || IMG=out/ultar-kern-esp.img AREA=out/foreign-windows COMPONENTS=windows DEB="" MEM=2700 WAIT=1200 bash tools/kern-test/foreign-e2e.sh | brief || gate_failed
fi
# A program from another system the way a person gets it (foreign-app-kern.sh): install through the service,
# start through the launcher in its cell behind the bridge, screenshot, stop, removal.
if [ "${FOREIGN_APP:-1}" = 0 ]; then
  echo "skip  FOREIGN-APP-KERN (FOREIGN_APP=0)"
else
  ALOG="${FOREIGN_APP_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" LOG="$ALOG" bash tools/kern-test/foreign-app-kern.sh > "$ALOG.out" 2>&1 && grep -q "^ok    FOREIGN-APP-KERN: ALLES OK" "$ALOG.out"; then
    grep "^ok    FOREIGN-APP-KERN" "$ALOG.out"
  else
    echo "FAIL  FOREIGN-APP-KERN"; tail -40 "$ALOG.out" || true; gate_failed
  fi
  # and through the surfaces a person uses: Files, the system dialog, Settings (OFFEN-PLAN 2.20); with KVM, emulated it takes hours
  [ ! -w /dev/kvm ] || IMG=out/ultar-kern-esp.img AREA=out/foreign-linux PARTS=fremd MEM=4096 bash tools/kern-test/apps-funktion.sh | brief || gate_failed
fi
# USB network (usb-net-e2e.sh): bind, MAC, DHCP, ping, TCP, unplug and replug on RNDIS; CDC-ECM is
# skipped in QEMU (the driver, like Linux, picks the device's RNDIS configuration first).
if [ "${USBNET:-1}" = 0 ]; then
  echo "skip  USBNET (USBNET=0)"
else
  ULOG="${USBNET_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/usb-net-e2e.sh > "$ULOG" 2>&1 && grep -qE "^USBNET: (ALLES OK|TEILWEISE)" "$ULOG"; then
    echo "ok    $(grep -oE '^USBNET:.*' "$ULOG")"
  else
    echo "FAIL  USBNET"; tail -40 "$ULOG" || true; gate_failed
  fi
fi
HLOG="${HLOG:-$(mktemp)}"
SMP="${SMP:-2}" WAIT=180 timeout 360 python3 tools/kern-test/geraete-hotplug.py out/ultar-kern-esp.img > "$HLOG" 2>&1 || true
if grep -q "GERAETETEST-USB: ALLES OK" "$HLOG" && ! grep -qiE "kernel panic|PANIK" "$HLOG"; then
  echo "ok    GERAETETEST-USB: ALLES OK"
else
  echo "FAIL  GERAETETEST-USB"; tail -30 "$HLOG" || true; gate_failed
fi
# ultar-devd on the kernel: reads the device tree and binds a driver through it (DEVD=/UDRV= prebuilt)
bash tools/kern-test/devd-qemu.sh || gate_failed
fi # teil 3
if teil 4; then # file systems, encryption, limits, fuzzing, services and apps
if command -v mke2fs >/dev/null; then
  bash tools/kern-test/zell-ext4.sh || gate_failed
else
  echo "skip  ZELLTEST-EXT4 (mke2fs missing)"
fi
if command -v mke2fs >/dev/null && command -v debugfs >/dev/null; then
  bash tools/kern-test/rechte-ext4.sh || gate_failed
else
  echo "skip  RECHTETEST-EXT4 (e2fsprogs missing)"
fi
# durable ext4 writes (extent trees, honest fsync/close) through a hard stop, 1 KiB and 4 KiB blocks
if command -v mke2fs >/dev/null && command -v debugfs >/dev/null && command -v e2fsck >/dev/null; then
  EXT4_BLOCK=1024 bash tools/kern-test/ext4-durable.sh
  EXT4_BLOCK=4096 bash tools/kern-test/ext4-durable.sh
  # a file beyond the kernel's memory limit goes to the disk piece by piece
  bash tools/kern-test/ext4-gross.sh || gate_failed
  # threads of one program run on several cores at once
  bash tools/kern-test/mehrkern.sh || gate_failed
  # a data file system grown by ultar-ext4grow: inodes and blocks of the new groups
  bash tools/kern-test/ext4-grow.sh || gate_failed
else
  echo "skip  EXT4TEST (e2fsprogs missing)"
fi
# encrypted data partition (LUKS2): kernel decryption against dm-crypt and the unlock at start
# (crypt-data.sh); needs cryptsetup and sudo without a password for the host's dm-crypt
if command -v cryptsetup >/dev/null && command -v debugfs >/dev/null && sudo -n true 2>/dev/null; then
  bash tools/kern-test/luks-interop.sh | tail -1 || { echo "FAIL  LUKS2-Interop (luks-interop.sh)"; gate_failed; }
  bash tools/kern-test/crypt-data.sh || { echo "FAIL  CRYPTTEST (crypt-data.sh ended with rc $?)"; gate_failed; }
  bash tools/kern-test/stromausfall.sh || { echo "FAIL  STROMAUSFALL (stromausfall.sh ended with rc $?)"; gate_failed; } # power cut on /data, 7.34 c
else
  echo "skip  CRYPTTEST (cryptsetup or sudo missing)"
fi
# disks of other systems: NTFS and exFAT mounted read-only below /media (OFFEN 9.10e); the script makes the two
# file systems through loop mounts, so it needs root (or sudo -n, as on the runners) and the host's ntfs-3g/exfat tools;
# in the CI a missing one is a failure: until 24.12.2026 both gates below were skipped there in every run
als_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo -n env PATH="$PATH" TMPDIR="${TMPDIR:-/tmp}" "$@"; fi; }
ohne_tor() { if [ -n "${CI:-}" ]; then echo "FAIL  $1"; gate_failed; else echo "skip  $1"; fi; }
if als_root true 2>/dev/null && command -v mkntfs >/dev/null && command -v ntfs-3g >/dev/null && command -v mkfs.exfat >/dev/null; then
  if als_root env SMP="${SMP:-2}" bash tools/kern-test/fremd-platten.sh > "${FREMD_PLATTEN_LOG:-"${TMPDIR:-/tmp}/fremd-platten.txt"}" 2>&1; then
    echo "ok    FREMD-PLATTEN: NTFS and exFAT read-only below /media"
  else
    echo "FAIL  FREMD-PLATTEN"; tail -30 "${FREMD_PLATTEN_LOG:-"${TMPDIR:-/tmp}/fremd-platten.txt"}" || true; gate_failed
  fi
else
  ohne_tor "FREMD-PLATTEN (needs root or sudo -n, mkntfs, ntfs-3g and mkfs.exfat)"
fi
# removable drives written by the kernel (OFFEN 9.10c, 9.9d): FAT32, exFAT and ext4 sticks, fsck on the host,
# a hard stop in the middle of writing repaired at the next mount
if als_root true 2>/dev/null && command -v mkfs.fat >/dev/null && command -v mkfs.exfat >/dev/null && command -v fsck.exfat >/dev/null; then
  if als_root env SMP="${SMP:-2}" bash tools/kern-test/stick-schreiben.sh > "${STICK_LOG_TXT:-"${TMPDIR:-/tmp}/stick-schreiben.txt"}" 2>&1; then
    echo "ok    STICK-SCHREIBEN: FAT32, exFAT and ext4 sticks written, fsck clean, hard stop repaired"
  else
    echo "FAIL  STICK-SCHREIBEN"; tail -30 "${STICK_LOG_TXT:-"${TMPDIR:-/tmp}/stick-schreiben.txt"}" || true; gate_failed
  fi
else
  ohne_tor "STICK-SCHREIBEN (needs root or sudo -n, mkfs.fat, mkfs.exfat and fsck.exfat)"
fi
{ command -v fsck.fat && command -v debugfs; } >/dev/null && { bash tools/kern-test/stick-wechsel.sh && bash tools/kern-test/stick-formatieren.sh || gate_failed; } # put in, ejected, pulled out (9.10d), a new file system (9.9d)
# Allocation failure injection (OFFEN-PLAN P4.5): refused memory in one program's system calls is ENOMEM,
# never a stop, a leak, wrong data or an inconsistent ext4 (zuteilfehler.sh, about 20 s under TCG).
ZLOG="${ZUTEIL_LOG:-$(mktemp)}"
if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/zuteilfehler.sh > "$ZLOG" 2>&1 && grep -q "^ZUTEILFEHLER: ALLES OK" "$ZLOG"; then
  grep -E "^(ok|skip)" "$ZLOG"; echo "ok    ZUTEILFEHLER: ALLES OK"
else
  echo "FAIL  ZUTEILFEHLER"; tail -40 "$ZLOG" || true; gate_failed
fi
# Fuzzing of the whole system call entry (OFFEN-PLAN P4.7): a fixed and a new seed, unfiltered and under the
# filter, and the new seed as root with rights (sysfuzz.sh, about 2 minutes under TCG, ended after 350 s; the
# seed of a failure is in the log).
FLOG="${SYSFUZZ_LOG:-$(mktemp)}"
if IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/sysfuzz.sh > "$FLOG" 2>&1 && grep -q "^SYSFUZZ: ALLES OK" "$FLOG"; then
  grep -E "^(ok|info)" "$FLOG"; echo "ok    SYSFUZZ: ALLES OK"
else
  echo "FAIL  SYSFUZZ"; tail -40 "$FLOG" || true; gate_failed
fi
# fork shares its pages and copies them at the first write, with and without KPTI (forktest, OFFEN-PLAN 3.16)
IMG=out/ultar-kern-esp.img bash tools/kern-test/fork-kopie.sh | brief || gate_failed
# Resource groups: the test brings the machine to its memory limits on purpose, so it gets its own boots
# (GRENZ_MEM: sizes in MiB; GRENZ_LOG: keep the logs as <GRENZ_LOG>-<size>.log).
for mem in ${GRENZ_MEM:-512 2048}; do
  GLOG="${GRENZ_LOG:+$GRENZ_LOG-$mem.log}"; GLOG="${GLOG:-$(mktemp)}"
  SMP="${SMP:-2}" MEM=$mem WAIT=1500 timeout 1800 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img "/bin/grenztest" > "$GLOG" 2>&1 || true
  if grep -q "GRENZTEST: ALLES OK" "$GLOG" && ! grep -qiE "kernel panic|PANIK" "$GLOG"; then
    echo "ok    GRENZTEST: ALLES OK ($mem MiB, $(grep -c '^ok ' "$GLOG") checks)"
  else
    echo "FAIL  GRENZTEST ($mem MiB)"; { grep -E "FEHLER|PANIK|GRENZTEST" "$GLOG" | tail -40; } || true; tail -15 "$GLOG" || true; gate_failed
  fi
done
# The service manager with the shipped system services, each as its own user.
IMG=out/ultar-kern-esp.img bash tools/kern-test/init-e2e.sh || gate_failed
# The app launcher: apps in cells with their own users, groups and permissions; a malicious app.
IMG=out/ultar-kern-esp.img bash tools/kern-test/launcher-e2e.sh || gate_failed
IMG=out/ultar-kern-esp.img bash tools/kern-test/helfer-e2e.sh || gate_failed # the helper and the document apps in their cells
# The desktop session: compositor, authd, lock screen, system dialogs and the shell as their own users;
# locked with Super+L and unlocked with the test password through the virtual keyboard (DESKTOP: ALLES OK).
IMG=out/ultar-kern-esp.img bash tools/kern-test/desktop-e2e.sh || gate_failed
# a computer without a screen: the kernel's stand-in, a screen that comes later, the whole session (3.26)
SITZUNG=1 IMG=out/ultar-kern-esp.img bash tools/kern-test/ohne-bildschirm.sh || gate_failed
python3 tools/kern-test/eingabe-warten.py out/ultar-kern-esp.img || gate_failed # OFFEN-PLAN 3.10 (a waiting reader sleeps)
# Every system app of the image through the launcher onto the screen (APPS: ALLES OK); APPS_E2E=0 skips it.
if [ "${APPS_E2E:-1}" = 0 ]; then
  echo "skip  APPS (APPS_E2E=0)"
else
  IMG=out/ultar-kern-esp.img bash tools/kern-test/apps-e2e.sh || gate_failed
  # …and used with keyboard and pointer, crashed, with a full disk, restarted, measured (APPS-FUNKTION: ALLES OK)
  IMG=out/ultar-kern-esp.img bash tools/kern-test/apps-funktion.sh || gate_failed
fi
# The display and account services: keep-or-revert across service crashes, accounts as their own ids.
IMG=out/ultar-kern-esp.img bash tools/kern-test/svc-e2e.sh || gate_failed
# The Settings app on the real settings service: every page in three languages, none "not available".
IMG=out/ultar-kern-esp.img bash tools/kern-test/settings-e2e.sh || gate_failed
# The system services behind the shell: power, session, notifications, calendar, audio; power off via init.
IMG=out/ultar-kern-esp.img bash tools/kern-test/dienste-e2e.sh || gate_failed
# The phone: the real call daemon with the test-double modem and the phone app (TELEFON: ALLES OK).
IMG=out/ultar-kern-esp.img bash tools/kern-test/telefon-e2e.sh || gate_failed
# Sound for calls: /dev/ultar/pcm plays and records at the card's pace, the tone reaches the speaker
# (pcm-e2e.sh, PCM-E2E: ALLES OK).
IMG=out/ultar-kern-esp.img bash tools/kern-test/pcm-e2e.sh | brief || gate_failed
# USB sound card (audio class 1.0, QEMU usb-audio): the same tone through /dev/ultar/pcm-usb0, paced by the
# card, without gaps (usb-ton-e2e.sh, USB-TON-E2E: ALLES OK). Recording needs a real card.
IMG=out/ultar-kern-esp.img bash tools/kern-test/usb-ton-e2e.sh | brief || gate_failed
# Camera for video calls: without a camera in the machine /dev/ultar/kamera is absent and nothing breaks; the
# scripted USB camera (kamera-usb.py) over an isochronous and over a bulk endpoint delivers its pictures
# (kamera-e2e.sh; KAMERA_USB=<vid>:<pid> passes a real camera in, KAMERA-E2E: ALLES OK).
IMG=out/ultar-kern-esp.img bash tools/kern-test/kamera-e2e.sh | brief || gate_failed
# Installer mode: whole-disk nodes only on an installation medium, only for the installer's identity, the
# boot disk never a target (installer-disk.sh, INSTALLER-DISK: ALLES OK).
IMG=out/ultar-kern-esp.img SMP="${SMP:-2}" bash tools/kern-test/installer-disk.sh | tail -3
# The graphical installation from A to Z on VMware-like hardware: medium + empty disk, the installer driven
# by keys, Restart on the last step (the service manager ends every service, the machine restarts), then the
# installed disk alone with the account it was given (installer-e2e.sh). INSTALLER_E2E=0 skips it.
if [ "${INSTALLER_E2E:-1}" = 0 ]; then
  echo "skip  INSTALLER (INSTALLER_E2E=0)"
else
  ILOG="${INSTALLER_LOG:-$(mktemp)}"
  if SMP="${SMP:-2}" bash tools/kern-test/installer-e2e.sh > "$ILOG" 2>&1 && grep -q "^INSTALLER: ALLES OK" "$ILOG"; then
    echo "ok    INSTALLER: ALLES OK ($(grep -o 'installed through[^)]*' "$ILOG"))"
  else
    echo "FAIL  INSTALLER"; tail -30 "$ILOG" || true; gate_failed
  fi
fi
# Remote installation: the same medium with a spec ultar-fern.conf, no key pressed – the installer installs onto the
# disk with the old ultar-data, leaves the foreign disk alone and restarts (installer-e2e.sh FERN=1). INSTALLER_FERN=0 skips it.
if [ "${INSTALLER_E2E:-1}" = 0 ] || [ "${INSTALLER_FERN:-1}" = 0 ]; then
  echo "skip  INSTALLER-FERN"
else
  FLOG=$(mktemp)
  if FERN=1 SMP="${SMP:-2}" bash tools/kern-test/installer-e2e.sh > "$FLOG" 2>&1 && grep -q "^INSTALLER: ALLES OK" "$FLOG"; then
    echo "ok    INSTALLER-FERN: ALLES OK ($(grep -o 'installed remotely[^)]*' "$FLOG"))"
  else
    echo "FAIL  INSTALLER-FERN"; tail -30 "$FLOG" || true; gate_failed
  fi
fi
# Bluetooth: USB controller node, ultar-btd on it as its own user, virtual input devices.
IMG=out/ultar-kern-esp.img bash tools/kern-test/bt-e2e.sh || gate_failed
fi # teil 4
if teil 5; then # A/B updates
# A/B start chain (installer, loader, slot table, raw partitions, the real updater, fallback, power loss):
# its own installation and about 25 starts. AB_TEST=0 skips it.
if [ "${AB_TEST:-1}" = 0 ]; then
  echo "skip  AB-TEST (AB_TEST=0)"
elif command -v mke2fs >/dev/null && command -v mkfs.vfat >/dev/null && command -v mcopy >/dev/null; then
  ABLOG="${AB_LOG:-$(mktemp)}"
  SMP="${SMP:-2}" timeout 3600 bash tools/kern-test/ab-test.sh > "$ABLOG" 2>&1 || true
  if grep -q "^AB-TEST: ALLES OK" "$ABLOG"; then
    echo "ok    $(grep '^AB-TEST:' "$ABLOG")"
  else
    echo "FAIL  AB-TEST"; { grep -E "^(FAIL|AB-TEST)" "$ABLOG" | tail -20; } || true; tail -15 "$ABLOG" || true; gate_failed
  fi
else
  echo "FAIL  AB-TEST (e2fsprogs, dosfstools or mtools missing)"; gate_failed
fi
fi # teil 5
if teil 3; then # the kernel stop
# The kernel stop (K-08) and the stack/watchdog protections (K-09): panik-test.sh builds its own test kernel
# (ULTAR_TEST_FEHLER, faults on order) and puts the shipped kernel back afterwards; about 10 minutes under TCG.
# PANIK_TEST=0 skips it.
if [ "${PANIK_TEST:-1}" = 0 ]; then
  echo "skip  PANIK-TEST (PANIK_TEST=0)"
else
  PLOG="${PANIK_LOG:-$(mktemp)}"
  if IMG=out/ultar-kern-esp.img bash tools/kern-test/panik-test.sh > "$PLOG" 2>&1 && grep -q "^PANIK-TEST: ALLES OK" "$PLOG"; then
    grep -E "^ok" "$PLOG"; echo "ok    $(grep '^PANIK-TEST:' "$PLOG")"
  else
    echo "FAIL  PANIK-TEST"; { grep -E "^(FAIL|PANIK-TEST)" "$PLOG"; } || true; tail -40 "$PLOG" || true; gate_failed
  fi
fi
# the laboratory's remote test never needs a hand at the machine (ferntest.rs): builds its own laboratory kernel, puts
# the shipped one back. FERNTEST_ENDE=0 skips it.
if [ "${FERNTEST_ENDE:-1}" = 0 ]; then
  echo "skip  FERNTEST-ENDE (FERNTEST_ENDE=0)"
else
  FLOG=$(mktemp)
  if IMG=out/ultar-kern-esp.img bash tools/kern-test/ferntest-ende.sh > "$FLOG" 2>&1 && grep -q "^FERNTEST-ENDE: ALLES OK" "$FLOG"; then
    grep -E "^ok" "$FLOG"; echo "ok    $(grep '^FERNTEST-ENDE:' "$FLOG")"
  else
    echo "FAIL  FERNTEST-ENDE"; { grep -E "^(FAIL|FERNTEST-ENDE)" "$FLOG"; } || true; tail -40 "$FLOG" || true; gate_failed
  fi
  rm -f "$FLOG"
fi
fi # teil 3, the kernel stop
if [ -s "${ULTAR_KVM_NOTE:-/nonexistent}" ]; then
  echo "ci: KVM lost during the run – ACL set again $(grep -c restored "$ULTAR_KVM_NOTE" || true)x, VMs with TCG instead $(grep -c lost "$ULTAR_KVM_NOTE" || true)x (lasting: sudo usermod -aG kvm $(id -un), restart the runner)"
fi
if [ "$GATES_FAILED" != 0 ]; then echo "FAIL  ci.sh: $GATES_FAILED gate(s) failed (every FAIL line above)"; exit 1; fi
if [ -n "$KERN_TEIL" ]; then echo "CI-KERN-TEIL $KERN_TEIL: ALLES OK (every gate of this share ran)"; else echo "CI-KERN: ALLES OK (every gate ran)"; fi
