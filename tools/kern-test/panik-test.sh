#!/usr/bin/env bash
# Kernel stop and its protections in QEMU (SECURITY-AUDIT K-08/K-09, PRE-PRODUCTION-REMEDIATION-PLAN 3.5/3.6,
# kernel/ultar-kern/src/panik.rs, testfehler.rs, docs/archiv/integration/kernel-stopp.md):
#   1. the shipped kernel: no fault on order (`testfehler` unknown), no record (`absturz` = -), user stacks that run
#      over their end are caught and write nothing beside them (stapeltest, with its own counter-checks), the gate
#      refuses a test kernel (check-kern-ferntest.sh),
#   2. a test kernel (ULTAR_TEST_FEHLER=1, restart after 3 s, TCO 10 s) with 4 cores, restarting in the same QEMU:
#      a panic halts the 3 other cores (NMI, their timers stand still), keeps the record in the firmware variable
#      and restarts; the next start reports it, `absturz` shows it (panic text, series 1), the firmware no longer
#      holds it (a later start shows `-`); three panics in a row early after the start: the third stays down,
#   3. a kernel stack run over its bottom: the guard page catches it (double fault, "Kernel-Stapel übergelaufen"),
#      record kept, machine restarts; the same in a system call of a program, in its address space, and with the
#      stack the scheduler loop of the first core stays on; nobody writes into the one of another core,
#   4. core 0 hangs with interrupts off: the TCO watchdog restarts the machine, also when core 0 only waits for another one
#      that hangs while a disk works for a third; counter-check: with the watchdog's action switched off in QEMU
#      (-action watchdog=none) the same hang is never ended – the restart came from it,
#   5. a system call that stores a file on a slow disk for longer than the watchdog waits is no hang: the machine runs on, also
#      when core 0 only waits for the core that stores; keys and the network reach the other programs meanwhile,
#   6. the switch for developers, turned on while a large file goes to a slow disk, works before the file is there: the kernel's look
#      at it waits for a quiet moment of the disks, but a minute at most (ten seconds in the test kernel).
# IMG=<esp image of the shipped kernel> (default out/ultar-kern-esp.img, built by build-kern.sh IMG=1); TESTKERN=<efi>
# (vorbau.sh kern-panik): the test kernel already built.
# Ends with "PANIK-TEST: ALLES OK (<n> checks)" or "PANIK-TEST: FEHLER".
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG=${IMG:-out/ultar-kern-esp.img}
W=$(mktemp -d "${TMPDIR:-/tmp}/panik-test.XXXXXX")
trap 'rm -rf "$W"' EXIT
n=0; fail=0
check() { if [ "$2" = 0 ]; then echo "ok    $1"; n=$((n+1)); else echo "FAIL  $1"; fail=1; fi; }
has() { grep -aqF -- "$2" "$1"; echo $?; }
hasnt() { if grep -aqF -- "$2" "$1"; then echo 1; else echo 0; fi; }
count() { grep -acF -- "$2" "$1"; }
q() { timeout 900 python3 tools/kern-test/qtest.py "$@"; }

# --- 1. the kernel of the test image: the shipped sources without the faults on order (its console is the only
# difference to the shipped kernel, konsole-zu.sh)
mcopy -o -i "$IMG" kernel/ultar-kern/user/stapeltest ::/bin/stapeltest 2>/dev/null || true
SMP=${SMP:-2} WAIT=120 q "$IMG" "testfehler panik" "absturz" "/bin/stapeltest" > "$W/aus.log" 2>&1
check "shipped kernel: testfehler is an unknown command" "$(has "$W/aus.log" ": testfehler (")"
check "shipped kernel: no record of a previous stop (absturz = -)" "$(grep -aA1 "> absturz" "$W/aus.log" | grep -aqx -- "-"$'\r'"\?" ; echo $?)"
check "user stacks: STAPELTEST: ALLES OK (main and thread stack, with counter-checks)" "$(has "$W/aus.log" "STAPELTEST: ALLES OK")"
grep -aE "^(ok  |FAIL) " "$W/aus.log" | sed 's/^/      stapeltest: /'
check "shipped kernel: no stop" "$(hasnt "$W/aus.log" "[panik]")"

# --- the test kernel: the same source with the faults on order, a short restart wait and watchdog; in a target directory
# of its own, so that the shipped kernel's file stays as it is
if [ -z "${TESTKERN:-}" ]; then
  ( cd kernel/ultar-kern && source ../../scripts/baupfad.sh && ULTAR_TEST_FEHLER=1 ULTAR_PANIK_S=3 ULTAR_WDT_S=10 ULTAR_BLICK_S=10 RUSTC_BOOTSTRAP=1 \
    baupfad_cargo kernel/ultar-kern build --locked --release --features konsole --target-dir "$PWD/target/panik" ) > "$W/build.log" 2>&1 \
    || { tail -20 "$W/build.log"; echo "PANIK-TEST: FEHLER (test kernel build)"; exit 1; }
  TESTKERN=kernel/ultar-kern/target/panik/x86_64-unknown-uefi/release/ultar-kern.efi
fi
cp "$TESTKERN" "$W/test.efi"
check "the release gate refuses the test kernel" "$(FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh "$W/test.efi" >/dev/null 2>&1 && echo 1 || echo 0)"
check "the test kernel carries its mark TESTFEHLER=AN" "$(TESTFEHLER_LABOR=1 bash tools/release/check-kern-ferntest.sh "$W/test.efi" >/dev/null 2>&1; echo $?)"
cp "$IMG" "$W/test.img"
mcopy -o -i "$W/test.img" "$W/test.efi" ::/EFI/BOOT/BOOTX64.EFI

# --- 2. panic with 4 cores, restart in the same QEMU, the record after the restart
V=$W/vars.fd
QTEST_VARS=$V REBOOT=1 SMP=4 WAIT=300 q "$W/test.img" "testfehler panik" "absturz" "hilfe" > "$W/panik.log" 2>&1
check "panic: the 3 other cores halted by NMI, their timers still" "$(has "$W/panik.log" "[panik] 3 von 3 weiteren Kernen angehalten, Zeitgeber still")"
check "panic: record kept in the firmware variable (series 1)" "$(grep -aqE '\[panik\] Absturzprotokoll gesichert \([0-9]+ Bytes, Firmware-Variable UltarAbsturz, Folge 1\)' "$W/panik.log"; echo $?)"
check "panic: restart after 3 s" "$(has "$W/panik.log" "[panik] Neustart in 3 s")"
check "next start: reports the stop and deleted the record from the firmware" "$(has "$W/panik.log" "der letzte Start endete mit einem Kernstopp (Folge 1")"
check "next start: the stop line says it was deleted from the firmware" "$(has "$W/panik.log" "aus der Firmware geloescht")"
# the record as `absturz` prints it: header, the panic's own line, the halt line, at most 4096 bytes (`hilfe`
# after it: the record holds a prompt of the console, qtest.py would take it for the end of the output)
sed -n '/> absturz/,/> hilfe/p' "$W/panik.log" | tr -d '\r' > "$W/record.txt"
check "absturz: header ULTAR-ABSTURZ 1, series 1, slot, version" "$(grep -q '^ULTAR-ABSTURZ 1$' "$W/record.txt" && grep -q '^folge 1$' "$W/record.txt" && grep -q '^version ' "$W/record.txt"; echo $?)"
check "absturz: holds the panic message" "$(has "$W/record.txt" "testfehler: Kernel-Panik auf Bestellung")"
check "absturz: holds the halt of the other cores" "$(has "$W/record.txt" "weiteren Kernen angehalten")"
size=$(sed -n '/^ULTAR-ABSTURZ 1$/,$p' "$W/record.txt" | sed '$d' | wc -c)
check "absturz: record at most 4096 bytes ($size as printed)" "$([ "$size" -le 4096 ] && [ "$size" -gt 200 ] && echo 0 || echo 1)"
# a later start (same firmware variables): nothing left
QTEST_VARS=$V QTEST_KEEP_VARS=1 SMP=2 WAIT=120 q "$W/test.img" "absturz" > "$W/danach.log" 2>&1
check "a later start: the record is gone (absturz = -, no report)" "$(grep -aA1 "> absturz" "$W/danach.log" | grep -aqx -- "-"$'\r'"\?" && ! grep -aq "endete mit einem Kernstopp" "$W/danach.log"; echo $?)"

# three stops in a row early after the start: the third stays down (no endless restart loop)
QTEST_VARS=$W/vars3.fd REBOOT=1 SMP=2 WAIT=150 q "$W/test.img" "testfehler panik" "testfehler panik" "testfehler panik" > "$W/folge.log" 2>&1
check "series: stops 1, 2 and 3 counted" "$(grep -aq "Folge 1)" "$W/folge.log" && grep -aq "Folge 2)" "$W/folge.log" && grep -aq "Folge 3)" "$W/folge.log"; echo $?)"
check "series: the third stop stays down, the machine is not restarted" "$(grep -aq "3. Stopp in Folge kurz nach dem Start - der Rechner bleibt stehen" "$W/folge.log" && grep -aq "QEMU-ENDE: lief noch" "$W/folge.log" && [ "$(count "$W/folge.log" "Neustart in 3 s")" = 2 ]; echo $?)"
QTEST_VARS=$W/vars3.fd QTEST_KEEP_VARS=1 SMP=2 WAIT=120 q "$W/test.img" "absturz" > "$W/folge2.log" 2>&1
check "series: the next start shows the third record (folge 3)" "$(tr -d '\r' < "$W/folge2.log" | grep -q '^folge 3$'; echo $?)"

# --- 3. kernel stack over its bottom
SMP=2 WAIT=120 q "$W/test.img" "testfehler kstapel" > "$W/kstapel.log" 2>&1
check "kernel stack: the guard page catches the overrun (double fault, Kernel-Stapel übergelaufen)" "$(has "$W/kstapel.log" "Kernel-Stapel übergelaufen (Schutzseite getroffen)")"
check "kernel stack: record kept and restart" "$(grep -aq "Absturzprotokoll gesichert" "$W/kstapel.log" && grep -aq "QEMU-ENDE: selbst" "$W/kstapel.log"; echo $?)"
# the same in a system call of a program: it runs with the program's page tables, and a program with pages below 2 GiB
# has own copies of the kernel's page directories (paging/guard.rs, `show`; until 25.12.2026 without the guard page)
SMP=2 WAIT=120 q "$W/test.img" "testfehler kstapel-aufruf" "/bin/kerntest" > "$W/kstapel2.log" 2>&1
check "kernel stack in a system call: the overrun was made" "$(has "$W/kstapel2.log" "[test] Kernel-Stapel im Aufruf von Prozess")"
check "kernel stack in a system call: the guard page catches it there too" "$(has "$W/kstapel2.log" "Kernel-Stapel übergelaufen (Schutzseite getroffen)")"
# the stack the scheduler loop of the first core stays on (N-35; until 25.12.2026 the firmware's, without a guard page)
SMP=2 WAIT=120 q "$W/test.img" "testfehler planer" > "$W/planer.log" 2>&1
check "scheduler stack of the first core: the overrun was made" "$(has "$W/planer.log" "[test] Stapel des Planers auf Kern 0: laeuft ueber sein unteres Ende")"
check "scheduler stack of the first core: the guard page catches it" "$(has "$W/planer.log" "Kernel-Stapel übergelaufen (Schutzseite getroffen)")"
# that of another core: what it has there stays while the first core runs programs (until 25.12.2026 the first core cleared the
# marks 32 KiB down in every stack, also where they were in use)
SMP=2 WAIT=120 q "$W/test.img" "testfehler planer-tief" "/bin/busybox sleep 3" > "$W/tief.log" 2>&1
check "scheduler stack of another core: 40 KiB of it stay what they were" "$(has "$W/tief.log" "[test] Stapel des Planers auf Kern 1, 40 KiB tief: heil")"

# --- 4. hanging kernel: the TCO watchdog restarts the machine
t0=$(date +%s)
QARGS="-global ICH9-LPC.noreboot=false" SMP=2 WAIT=120 q "$W/test.img" "testfehler wachhund" > "$W/wdt.log" 2>&1
t1=$(date +%s)
check "watchdog: armed (10 s) and core 0 hangs with interrupts off" "$(grep -aq "Hardware-Wachhund aktiv" "$W/wdt.log" && grep -aq "haengt mit gesperrten Unterbrechungen (Wachhund aktiv)" "$W/wdt.log"; echo $?)"
check "watchdog: the machine was restarted ($((t1 - t0)) s for start + hang)" "$(grep -aq "QEMU-ENDE: selbst" "$W/wdt.log" && ! grep -aq "\[panik\]" "$W/wdt.log"; echo $?)"
# counter-check: the same, but QEMU ignores what the watchdog does (-action watchdog=none) – the hang then stays
# for a minute: the restart above came from the watchdog
QARGS="-global ICH9-LPC.noreboot=false -action watchdog=none" SMP=2 WAIT=60 q "$W/test.img" "testfehler wachhund" > "$W/wdt-aus.log" 2>&1
# it is only as alive as the one it waits for: a core that hangs with the file systems in its hands, while a third one's disk works
QARGS="-global ICH9-LPC.noreboot=false" SMP=4 WAIT=120 q "$W/test.img" "testfehler warten" > "$W/wdt-wartet.log" 2>&1
check "watchdog: the first core waits for one that hangs, the disks work on: the machine was restarted" \
  "$(grep -aq "wartet auf einen, der haengt (Wachhund aktiv)" "$W/wdt-wartet.log" && grep -aq "QEMU-ENDE: selbst" "$W/wdt-wartet.log" && ! grep -aq "\[panik\]" "$W/wdt-wartet.log"; echo $?)"
check "watchdog counter-check: without its restart the hang is never ended (it was the watchdog)" "$(grep -aq "haengt mit gesperrten Unterbrechungen" "$W/wdt-aus.log" && grep -aq "QEMU-ENDE: lief noch" "$W/wdt-aus.log"; echo $?)"

# --- 5. no hang: one system call stores 48 MiB on a slow disk (1.5 MB/s), and on the only core no timer interrupt reloads the
# watchdog (10 s) meanwhile. Each finished request does: until 25.12.2026 the machine was restarted in the middle of the file
# (noreboot=false: QEMU's watchdog restarts nothing without it, and these checks could not go wrong)
mke2fs -q -t ext4 "$W/langsam.ext4" 96M
python3 tools/kern-test/gptimg.py "$W/langsam.img" "ultar-data:linux:$W/langsam.ext4"
LANGSAM="-global ICH9-LPC.noreboot=false -drive file=$W/langsam.img,if=none,id=c,format=raw,throttling.bps-write=1500000 -device virtio-blk-pci,drive=c"
QARGS=$LANGSAM SMP=1 MEM=1536 WAIT=200 \
  q "$W/test.img" "/bin/busybox time /bin/busybox dd if=/dev/zero of=/data/gross bs=1M count=48 conv=fsync" > "$W/langsam.log" 2>&1
s=$(sed -nE 's/.*real[[:space:]]+([0-9]+)m ([0-9]+)\..*/\1 \2/p' "$W/langsam.log" | tail -1 | awk '{ print $1 * 60 + $2 }')
check "slow disk: storing the file took longer than the watchdog waits (${s:-no end} s, over 20)" "$([ "${s:-0}" -gt 20 ]; echo $?)"
check "slow disk: the machine was not restarted meanwhile" "$(grep -aq "Hardware-Wachhund aktiv" "$W/langsam.log" && grep -aq "QEMU-ENDE: lief noch" "$W/langsam.log"; echo $?)"
# the same stored by one thread on another processor, while a second one of the program raises an exception on the first: that one waits
# in the kernel for the other to leave it, its interrupts off (one thread of an address space at a time, paging/mark.rs; a system call
# gives its processor up instead, nebenher.sh). The first processor reads the keyboard and the network for everybody: until 25.12.2026
# they stood still all that time
QARGS="$LANGSAM -nic user,model=virtio-net-pci" SMP=3 MEM=1536 STEHT="/bin/grossdatei warten /data" EINGABE_LOG="$W/warten.log" \
  timeout 900 python3 tools/kern-test/eingabe-warten.py "$W/test.img" > "$W/steht.log" 2>&1
s=$(sed -nE 's/.*GROSSDATEI: GEWARTET ([0-9]+).*/\1/p' "$W/warten.log" | tail -1)
check "slow disk: the first processor waited for the one that stores longer than the watchdog does (${s:-no end} s, over 20)" "$([ "${s:-0}" -gt 20 ]; echo $?)"
check "slow disk: the machine was not restarted for it" "$(grep -aq "Hardware-Wachhund aktiv" "$W/warten.log" && grep -aq "^ok .*the machine runs on" "$W/steht.log"; echo $?)"
grep -aE "^(ok  |FAIL)" "$W/steht.log" | sed 's/^/      /'
check "slow disk: keys and the network reach the other programs while the first processor waits" "$(has "$W/steht.log" "EINGABE-WARTEN: ALLES OK")"

# --- 6. 24 MiB at 750 KB/s take 33 s; the listener the kernel starts then is a stand-in (`hallo`). Until 25.12.2026 the look came
# every two seconds and stood behind a piece of the file each time; without a bound it would come when the file is there
QARGS="-drive file=$W/langsam.img,if=none,id=c,format=raw,throttling.bps-write=750000 -device virtio-blk-pci,drive=c" SMP=3 MEM=1536 WAIT=120 \
  q "$W/test.img" "@/bin/busybox sh" "@/bin/busybox mkdir -p /usr/bin /etc/ultar; /bin/busybox cp /bin/hallo /usr/bin/ultar-sshd" \
  "@/bin/grossdatei sperre /data &" "?GROSSDATEI: SPEICHERT" "@echo > /etc/ultar/entwickler; echo SCHALTER-AN" "?GROSSDATEI: GEWARTET" > "$W/schalter.log" 2>&1
sed '/GROSSDATEI: GEWARTET/q' "$W/schalter.log" > "$W/bis.log"
check "developer switch: turned on while the file is being stored" "$(tail -1 "$W/bis.log" | grep -aq GEWARTET && grep -aqx "SCHALTER-AN"$'\r'"\?" "$W/bis.log"; echo $?)"
check "developer switch: the kernel sees it before the file is there" "$(has "$W/bis.log" "[entwickler] SSH-Zugang: Port")"

# the test kernel must never lie where the shipped one is looked for
check "the shipped kernel is still the one in the target directory (FERNTEST=AUS, no TESTFEHLER)" "$(FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi >/dev/null 2>&1; echo $?)"

if [ "$fail" = 0 ]; then echo "PANIK-TEST: ALLES OK ($n checks)"; else
  for f in "$W"/*.log; do echo "--- $f"; tail -25 "$f"; done
  echo "PANIK-TEST: FEHLER"; exit 1
fi
