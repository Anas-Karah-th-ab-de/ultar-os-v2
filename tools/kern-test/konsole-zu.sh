#!/usr/bin/env bash
# Console gate (OFFEN-PLAN 3.7a, 3.7c): the kernel console runs every command with the kernel's rights and without a login, so an
# installed system takes commands there only with developer access (shell::console_open).
#   1. test image (not installed): console open - `sicherheit` answers, a program runs;
#   2. installed (system language on the start partition), no developer access, no screen: console closed -
#      `sicherheit`, `firewall` and a program are refused, nothing of them runs;
#   3. the same with a screen: the two keys (restart, power off), no console, no command answered;
#   4. installed with developer access (/etc/ultar/entwickler), with and without a screen: console open.
# These run the kernel of the test image (cargo feature `konsole`). The shipped kernel has no console at all:
#   5. its file carries no text of the console, and the check that says so refuses the test kernel;
#   6. test image, installed, installed with developer access: typed commands do nothing, key 2 powers off, key 1 restarts;
#   7. the self test of the shipped kernel runs the same ring-3 programs from the start medium, without a console; while it writes
#      its log onto a slow disk, a program still gets at its files;
#   8. the session ends (PID 1 dies while its children live): the children are ended, the session starts again three
#      times, then the two keys follow (OFFEN-PLAN 3.7a).
# Verdict line: "KONSOLE-ZU: ALLES OK (<n> checks)" or "KONSOLE-ZU: FEHLER"; exit code 0 only when all passed.
# IMG=<start image> (default out/ultar-kern-esp.img, from IMG=1 scripts/build-kern.sh).
# Needs: qemu-system-x86, ovmf, mtools, python3.
set -euo pipefail
cd "$(dirname "$0")/../.."
SRC="${IMG:-out/ultar-kern-esp.img}"
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
export QTEST_VARS="$W/vars.fd" SMP="${SMP:-2}" WAIT=20
ANSWER="tcp-folgenummern zufaellig"   # only the command `sicherheit` prints this
PROGRAM="Ergebnis: ALLES OK"          # /bin/kerntest
CLOSED="console closed: installed system without developer access"
PROMPT="ultar-kern:[^>]*> "
PAGE="\[sitzung\] keine Sitzung: 1 = neu starten, 2 = ausschalten"
SHIPPED="${KERN:-kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi}"
TESTKERN="${TESTKERN:-kernel/ultar-kern/target/konsole/ultar-kern.efi}"
n=0; fail=0
ok() { n=$((n + 1)); echo "ok    $1"; }
bad() { fail=1; echo "FAIL  $1"; }
has() { grep -aqE "$2" "$W/$1.log"; }
want() { if has "$1" "$3"; then ok "$2"; else bad "$2"; fi; }   # log, what, pattern that must be there
wantnot() { if has "$1" "$3"; then bad "$2"; else ok "$2"; fi; }  # log, what, pattern that must not be there
image() { # name [installed] [developer]
  cp "$SRC" "$W/$1.img"
  if [ "${2:-}" = installed ]; then
    printf 'en\n' > "$W/lang"; mmd -i "$W/$1.img" ::/ultar 2>/dev/null || true; mcopy -o -i "$W/$1.img" "$W/lang" ::/ultar/sprache
  fi
  if [ "${3:-}" = developer ]; then
    printf '# developer access on\n' > "$W/dev"; mmd -i "$W/$1.img" ::/etc ::/etc/ultar 2>/dev/null || true
    mcopy -o -i "$W/$1.img" "$W/dev" ::/etc/ultar/entwickler
  fi
}
run() { # name, QEMU arguments, commands...
  local name=$1 qargs=$2; shift 2
  QARGS="$qargs" timeout 900 python3 tools/kern-test/qtest.py "$W/$name.img" "$@" > "$W/$name.log" 2>&1 || true
}

image plain
run plain "-vga none" "sicherheit" "/bin/kerntest"
want plain "test image: console answers" "$ANSWER"
want plain "… and the kernel itself says that it is a test kernel (/proc/ultar/sicherheit)" "^konsole im kern \(Testkern\)"
want plain "test image: a program runs" "$PROGRAM"
wantnot plain "test image: nothing refused" "$CLOSED"

image closed installed
run closed "-vga none" "sicherheit" "firewall offen 22" "/bin/kerntest" "start /bin/kerntest" "partitionen" "hilfe"
want closed "installed, no screen: the console says it is closed" "$CLOSED"
[ "$(grep -ac "$CLOSED" "$W/closed.log")" = 6 ] && ok "installed, no screen: all six commands refused" || bad "installed, no screen: all six commands refused ($(grep -ac "$CLOSED" "$W/closed.log"))"
wantnot closed "installed, no screen: no kernel command answered" "$ANSWER"
wantnot closed "installed, no screen: no program ran" "$PROGRAM"

image page installed
START="keine Sitzung" run page "" "=sicherheit" "=/bin/kerntest" "=2" "?NIE"
want page "installed, screen: the two keys" "$PAGE"
wantnot page "installed, screen: no console" "$PROMPT"
wantnot page "installed, screen: no kernel command answered" "$ANSWER"
wantnot page "installed, screen: no program ran" "$PROGRAM"
want page "installed, screen: key 2 powers off" "QEMU-ENDE: selbst 0"

image open installed developer
run open "-vga none" "sicherheit" "/bin/kerntest"
want open "installed, developer access, no screen: console answers" "$ANSWER"
want open "installed, developer access, no screen: a program runs" "$PROGRAM"
wantnot open "installed, developer access, no screen: nothing refused" "$CLOSED"

image tile installed developer
run tile "" "sicherheit"
want tile "installed, developer access, screen: console answers" "$ANSWER"

# --- the shipped kernel
if bash tools/release/check-kern-konsole.sh "$SHIPPED"; then ok "shipped kernel: no console in the file"; else bad "shipped kernel: no console in the file"; fi
if bash tools/release/check-kern-konsole.sh "$TESTKERN" >/dev/null 2>&1; then bad "the check refuses the test kernel"; else ok "the check refuses the test kernel"; fi
if KONSOLE_TEST=1 bash tools/release/check-kern-konsole.sh "$TESTKERN"; then ok "the test kernel has every text the check looks for"; else bad "the test kernel has every text the check looks for"; fi
shipped() { mcopy -o -i "$W/$1.img" "$SHIPPED" ::/EFI/BOOT/BOOTX64.EFI; }
# each: what is typed (a line with Enter would press the chosen key, so without one), then the key and what it does
for v in "s-plain - -" "s-inst installed -" "s-dev installed developer" "s-ohnebild installed developer"; do
  read -r name inst dev <<< "$v"
  image "$name" "$inst" "$dev"; shipped "$name"
  screen=""; [ "$name" != s-ohnebild ] || screen="-vga none"
  key=2; what="powers off"; [ "$name" != s-inst ] || { key=1; what="restarts"; }
  START="keine Sitzung" run "$name" "$screen" "=sicherheit" "=/bin/kerntest" "=$key" "?NIE"
  want "$name" "shipped kernel ($name): the two keys" "$PAGE"
  wantnot "$name" "shipped kernel ($name): no console, no answer, no program" "$PROMPT|$ANSWER|$PROGRAM|console closed"
  want "$name" "shipped kernel ($name): key $key $what" "QEMU-ENDE: selbst 0"
done

# what the test kernel proves through its console the shipped kernel proves through its self test: the same programs
image s-test; shipped s-test
mmd -i "$W/s-test.img" ::/ultar-kern; head -c 262144 /dev/zero | tr '\0' ' ' > "$W/selbsttest.txt"
mcopy -i "$W/s-test.img" "$W/selbsttest.txt" ::/ultar-kern/selbsttest.txt
START="keine Sitzung" ANFANG=600 run s-test "-netdev user,id=n2 -device e1000,netdev=n2" "=2" "?NIE"
for p in "Ergebnis: ALLES OK" "ZELLTEST: ALLES OK" "RECHTETEST: ALLES OK" "GERAETETEST: ALLES OK" "WECKERTEST: ALLES OK" \
  "SPAWNTEST: ALLES OK" "FENSTERTEST: ALLES OK" "\[test\] fertig" "$PAGE"; do
  want s-test "shipped kernel, self test: $p" "$p"
done

# One lock covers all file systems. Every 10 s the self test writes its log, 256 KiB into clusters of 512 bytes; here the disk does
# 100 writes a second, as one on a busy computer. Cluster by cluster that kept every core that wanted a file for five seconds
# (the signal checks of weckertest red on a full runner, 25.12.2026). Only this program runs, longer than from one log to the next.
# cache=unsafe: how slow the disk is, the limit alone says, not the disk of this computer (QEMU waits for it after every write).
image s-platte; shipped s-platte
mcopy -i "$W/s-platte.img" ::/bin/weckertest "$W/dateien"; mdel -i "$W/s-platte.img" '::/bin/*'
echo "/ultar/dateien --dateien 12" > "$W/testprogramm"; mmd -i "$W/s-platte.img" ::/ultar 2>/dev/null || true
mmd -i "$W/s-platte.img" ::/ultar-kern; mcopy -i "$W/s-platte.img" "$W/selbsttest.txt" ::/ultar-kern/selbsttest.txt
mcopy -i "$W/s-platte.img" "$W/dateien" "$W/testprogramm" ::/ultar/
START="keine Sitzung" ANFANG=300 run s-platte "-set drive.b.cache=unsafe -set drive.b.throttling.iops-write=100" "=2" "?NIE"
want s-platte "self test, slow disk: a program gets at its files while the log is written" "DATEIEN: ALLES OK"
want s-platte "self test, slow disk: it ends, key 2 powers off" "QEMU-ENDE: selbst 0"

# the session ends: PID 1 dies, its children (one waits, one computes) live on
for v in "e-shipped shipped" "e-test test"; do
  read -r name kern <<< "$v"
  image "$name" installed
  [ "$kern" = test ] || shipped "$name"
  printf 'init\n' > "$W/session"; mmd -i "$W/$name.img" ::/etc ::/etc/ultar ::/sbin 2>/dev/null || true
  mcopy -o -i "$W/$name.img" "$W/session" ::/etc/ultar/session
  mcopy -o -i "$W/$name.img" kernel/ultar-kern/user/sitzungstest ::/sbin/ultar-init
  START="keine Sitzung" run "$name" "" "=2" "?NIE"
  c() { grep -acE "$1" "$W/$name.log" || true; }
  [ "$(c 'SITZUNGSTEST: pid 1, andere prozesse keine')" = 4 ] && ok "session ends ($kern): four starts, nothing left from the one before" \
    || bad "session ends ($kern): four starts, nothing left from the one before ($(c 'SITZUNGSTEST: pid 1, andere prozesse keine'))"
  [ "$(c 'PID 1 ist beendet: die übrigen')" = 4 ] && ok "session ends ($kern): its children are ended" || bad "session ends ($kern): its children are ended"
  [ "$(c 'beendet: Neustart der Sitzung [123] von 3')" = 3 ] && ok "session ends ($kern): started again three times" || bad "session ends ($kern): started again three times"
  want "$name" "session ends ($kern): then no further try" "nach 3 Neustarts wieder beendet: kein weiterer Versuch"
  want "$name" "session ends ($kern): the two keys, key 2 powers off" "QEMU-ENDE: selbst 0"
done

for l in plain closed page open tile s-plain s-inst s-dev s-ohnebild s-test s-platte e-shipped e-test; do
  if grep -aqiE "kernel panic|PANIK" "$W/$l.log"; then bad "kernel panic ($l)"; fi
done
if [ "$fail" = 0 ]; then echo "KONSOLE-ZU: ALLES OK ($n checks)"; else
  [ -n "${KONSOLE_ZU_KEEP:-}" ] && cp "$W"/*.log "$KONSOLE_ZU_KEEP"/ 2>/dev/null || true
  echo "KONSOLE-ZU: FEHLER"; exit 1
fi
