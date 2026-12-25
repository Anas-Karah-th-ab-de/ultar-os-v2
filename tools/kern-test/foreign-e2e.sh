#!/usr/bin/env bash
# Apps from other systems on the Ultar kernel (docs/archiv/integration/ultar-foreign.md): boots the kernel with a
# second disk holding an ext4 named ultar-data (/data) with the Linux area of
# tools/foreign/make-linux-runtime.sh at /data/foreign/linux and a .deb, and runs foreigntest: every kernel
# feature the foreign cells need, one by one, then ultar-foreign's own inspection and installation cells with
# the area's Ubuntu programs (dpkg-deb, dpkg, apt-get). Verdict line: "FOREIGN: ALLES OK"; otherwise the list
# "FOREIGN: FEHLENDE KERN-FUNKTIONEN: …".
# AREA=<out dir of make-linux-runtime.sh with TEST_PACKAGE=mousepad> (default out/foreign-linux, built when
# missing), or AREA_TAR=<dir> with it as linux.tar (vorbau.sh fremdwindows, fremdbereich); IMG=<esp image> (else scripts/build-kern.sh builds one); FOREIGN_BIN=<dir> with static
# ultar-foreign and examples/foreigntest (else built here). Without KVM QEMU emulates: WAIT defaults to 1500 s.
# DEB=<package> (default AREA/mousepad.deb; DEB= without one). An area with the component "windows"
# (make-linux-runtime.sh COMPONENTS=windows) also runs Wine; the kernel's "noch nicht umgesetzt" lines
# while it ran are listed as "FOREIGN-WINDOWS: syscall N". FOREIGN_PRE=<shell command> runs before foreigntest
# (e.g. "spur fehler wine": the kernel logs Wine's failing calls); WIN_MSI=<file>: a Windows program (7-Zip's
# MSI) that foreigntest installs and starts with Wine; WIN_EXE=<file>: an NSIS installer (Notepad++ x64, a
# 32-bit installer of a 64-bit program) run silently, its program checked afterwards.
# With the component "Android apps" (AREA = out dir of tools/foreign/make-android-runtime.sh, with its
# hello.dex; DEB= e.g. the Linux area's mousepad.deb) foreigntest also lets ART run hello.dex (check android-art).
# SOUND_BIN=<static ultar-sound> and an area with aplay/arecord (TEST_EXTRA=alsa-utils): the check area-sound –
# the area's ALSA devices play and record through a socket on the kernel (foreigntest is the sound server).
# The area's files belong to root: building and copying it runs through `sudo -n` when this script is not root (CI).
# QUELLEN=0 leaves out the area's sources (checks sources-*): else a small archive made here (foreign-quelle.sh) is
# served to the machine under a public address of its emulated network, the only kind the barrier lets through.
set -euo pipefail
cd "$(dirname "$0")/../.."
AS_ROOT=()
[ "$(id -u)" = 0 ] || AS_ROOT=(sudo -n)
AREA="${AREA:-out/foreign-linux}"
DEB="${DEB-${AREA_TAR:-$AREA}/mousepad.deb}"
if [ -z "${AREA_TAR:-}" ] && { [ ! -f "$AREA/linux/etc/ultar-runtime" ] || { [ -n "$DEB" ] && [ ! -f "$DEB" ]; }; }; then
  "${AS_ROOT[@]}" env COMPONENTS="${COMPONENTS:-}" TEST_PACKAGE=mousepad tools/foreign/make-linux-runtime.sh "$AREA"
fi
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${FOREIGN_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --target x86_64-unknown-linux-gnu \
    -p ultar-foreign --bin ultar-foreign --example foreigntest
  FOREIGN_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap '"${AS_ROOT[@]}" rm -rf "$WORK"' EXIT
truncate -s 256M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
for b in ultar-foreign examples/foreigntest; do
  cp "$FOREIGN_BIN/$b" "$WORK/$(basename "$b")"; strip "$WORK/$(basename "$b")" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/$(basename "$b")" ::/bin/
done
# the data disk: the area (owners and modes kept) and the package
mkdir -p "$WORK/data/foreign"
if [ -n "${AREA_TAR:-}" ]; then "${AS_ROOT[@]}" tar -C "$WORK/data/foreign" --numeric-owner -xpf "$AREA_TAR/linux.tar"
else "${AS_ROOT[@]}" cp -a "$AREA/linux" "$WORK/data/foreign/linux"; fi
WINDOWS=0; if grep -q '^components=.*windows' "$WORK/data/foreign/linux/etc/ultar-runtime"; then WINDOWS=1; fi
into() { "${AS_ROOT[@]}" install -D -m 0644 "$1" "$WORK/data/foreign/linux/opt/ultar-test/$2"; }
# WIN_MSI=<file>: a Windows program (7-Zip's MSI) that foreigntest installs and starts with Wine
if [ -n "${WIN_MSI:-}" ]; then into "$WIN_MSI" program.msi; fi
# WIN_EXE=<file>: an NSIS installer (Notepad++ x64: the installer itself is 32-bit code, run through
# Wine's WoW64) that foreigntest runs silently (/S); the installed program must exist afterwards
# WINEDEBUG_EXTRA=<channels> (e.g. "+explorer,+seh"): more of Wine's debug channels for every Windows step;
# foreigntest prints Wine's output line by line as "FOREIGN-WINE-OUT:" (also of a step that hangs)
if [ -n "${WINEDEBUG_EXTRA:-}" ]; then printf '%s\n' "$WINEDEBUG_EXTRA" >"$WORK/winedebug"; into "$WORK/winedebug" winedebug; fi
if [ -n "${WIN_EXE:-}" ]; then into "$WIN_EXE" setup.exe; fi
DEB_ARG=""
if [ -n "$DEB" ]; then cp "$DEB" "$WORK/data/foreign/mousepad.deb"; DEB_ARG="--deb /data/foreign/mousepad.deb"; fi
SOUNDARG=""
if [ -n "${SOUND_BIN:-}" ]; then
  cp "$SOUND_BIN" "$WORK/ultar-sound"; strip "$WORK/ultar-sound" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/ultar-sound" ::/bin/; SOUNDARG="--sound-bin /bin/ultar-sound"
fi
DEXARG=""
if [ -f "$AREA/hello.dex" ]; then cp "$AREA/hello.dex" "$WORK/data/foreign/hello.dex"; DEXARG="--dex /data/foreign/hello.dex"; fi
# the archive of the checks sources-*; 11.7.7.2 is this computer in the emulated network. The machine takes itself for one
# of 11.7.7.96/29, so the archive is behind its router: what is around it would be its local network, closed to a cell
NETDEV="user,id=n"; SOURCEARG=""; NETPRE=""
if [ "${QUELLEN:-1}" != 0 ]; then
  bash tools/kern-test/foreign-quelle.sh "$WORK/quelle"
  python3 -m http.server --bind 127.0.0.1 --directory "$WORK/quelle" 0 >"$WORK/quelle.log" 2>&1 &
  trap 'kill %1 2>/dev/null; "${AS_ROOT[@]}" rm -rf "$WORK"' EXIT
  for _ in $(seq 50); do PORT=$(ss -Hltnp 2>/dev/null | sed -n "s/.*127\.0\.0\.1:\([0-9]*\) .*pid=$!,.*/\1/p"); [ -n "$PORT" ] && break; sleep 0.1; done
  [ -n "$PORT" ] || { echo "FAIL  no server for the archive"; exit 1; }
  cp "$WORK/quelle/probe-datei.deb" "$WORK/data/foreign/"
  NETDEV="user,id=n,net=11.7.7.0/24,host=11.7.7.2,dns=11.7.7.99,dhcpstart=11.7.7.100"
  NETPRE="ipfest 11.7.7.100/29 11.7.7.99"
  SOURCEARG="--sources http://11.7.7.2:$PORT"
fi
"${AS_ROOT[@]}" chown -R 0:0 "$WORK/data/foreign" --from="$(id -u):$(id -g)"
size=$(( $("${AS_ROOT[@]}" du -sm "$WORK/data" | cut -f1) * 3 / 2 + 128 ))
"${AS_ROOT[@]}" mke2fs -q -t ext4 -m 0 -E root_owner=0:0 -d "$WORK/data" "$WORK/data.ext4" "${size}M"
"${AS_ROOT[@]}" rm -rf "$WORK/data"
python3 tools/kern-test/gptimg.py "$WORK/disk.img" "ultar-data:linux:$WORK/data.ext4"
rm -f "$WORK/data.ext4"
LOG="${LOG:-$WORK/foreign-e2e.log}"
# Emulated (TCG), QEMU reads the stack of a far return as a kernel access (wine-kern.sh): with SMAP every Windows
# program dies at its first `iretq`. Real processors and KVM do not. Without KVM the guest of a run with Wine has
# no SMAP; which way it ran is said, because a verdict on Wine is worth more with KVM.
if [ "${ULTAR_KVM:-1}" != 0 ] && [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
  export PATH="$PWD/tools/kern-test/kvm-shim:$PATH"
  echo "foreign-e2e: KVM"
elif [ "$WINDOWS" = 1 ] && [ -z "${CPU:-}" ]; then
  export CPU="max,+smep,-smap"
  echo "foreign-e2e: TCG, the guest without SMAP (QEMU's far return)"
else
  echo "foreign-e2e: TCG"
fi
QARGS="-drive file=$WORK/disk.img,if=none,id=c,format=raw,cache=unsafe -device virtio-blk-pci,drive=c" \
  NETDEV="$NETDEV" SMP="${SMP:-2}" MEM="${MEM:-2048}" WAIT="${WAIT:-1500}" timeout 2400 python3 tools/kern-test/qtest.py "$WORK/esp.img" \
  ${NETPRE:+"$NETPRE"} ${FOREIGN_PRE:+"$FOREIGN_PRE"} "/bin/foreigntest --helper /bin/ultar-foreign --area /data/foreign/linux $DEB_ARG $DEXARG $SOUNDARG $SOURCEARG" \
  "cat /proc/ultar/kpti" > "$LOG" 2>&1 || true
# (with Wine also: how many of its programs insisted on an address above 4 GiB and got a view of their own, OFFEN-PLAN 2.22)
grep -aE "^FOREIGN|^eigene-sichten" "$LOG" | tr -d '\r' || true
tr -d '\r' <"$LOG" | awk '/FOREIGN-WINDOWS: start/{on=1} /FOREIGN-WINDOWS: end/{on=0}
  on && /noch nicht umgesetzt:/ {print "FOREIGN-WINDOWS: syscall " $NF}' || true
if grep -aiqE "kernel panic|PANIK" "$LOG"; then echo "FAIL  kernel panic"; grep -aiE -A5 "kernel panic|PANIK" "$LOG" | head -20; exit 1; fi
# an area with Windows programs: they must have run, and well
if [ "$WINDOWS" = 1 ] && ! grep -aq "^FOREIGN-WINDOWS: ALLES OK" "$LOG"; then
  echo "FAIL  Windows programs"; exit 1
fi
if grep -aq "FOREIGN: ALLES OK" "$LOG"; then
  echo "ok    FOREIGN: ALLES OK"
else
  grep -aq "FOREIGN: FEHLENDE" "$LOG" || { echo "FAIL  foreigntest did not finish"; tail -30 "$LOG"; }
  exit 1
fi
