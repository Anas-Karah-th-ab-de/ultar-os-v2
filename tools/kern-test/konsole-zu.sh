#!/usr/bin/env bash
# Console gate: the kernel console runs every command with the kernel's rights and without a login, so an
# installed system takes commands there only with developer access (shell::console_open).
#   1. test image (not installed): console open - `sicherheit` answers, a program runs;
#   2. installed (system language on the start partition), no developer access, no screen: console closed -
#      `sicherheit`, `firewall` and a program are refused, nothing of them runs;
#   3. the same with a screen: start page without the terminal tile - key 1 leads to no console;
#   4. installed with developer access (/etc/ultar/entwickler), no screen: console open;
#   5. the same with a screen: tile 1 is the terminal.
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
PAGE="\[oberflaeche\] Startseite"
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
  QARGS="$qargs" timeout 300 python3 tools/kern-test/qtest.py "$W/$name.img" "$@" > "$W/$name.log" 2>&1 || true
}

image plain
run plain "-vga none" "sicherheit" "/bin/kerntest"
want plain "test image: console answers" "$ANSWER"
want plain "test image: a program runs" "$PROGRAM"
wantnot plain "test image: nothing refused" "$CLOSED"

image closed installed
run closed "-vga none" "sicherheit" "firewall offen 22" "/bin/kerntest" "start /bin/kerntest" "installieren" "hilfe"
want closed "installed, no screen: the console says it is closed" "$CLOSED"
[ "$(grep -ac "$CLOSED" "$W/closed.log")" = 6 ] && ok "installed, no screen: all six commands refused" || bad "installed, no screen: all six commands refused ($(grep -ac "$CLOSED" "$W/closed.log"))"
wantnot closed "installed, no screen: no kernel command answered" "$ANSWER"
wantnot closed "installed, no screen: no program ran" "$PROGRAM"

image page installed
run page "" "@1" "sicherheit" "/bin/kerntest"
want page "installed, screen: start page shown" "$PAGE"
wantnot page "installed, screen: no console behind key 1" "$PROMPT"
wantnot page "installed, screen: no kernel command answered" "$ANSWER"
wantnot page "installed, screen: no program ran" "$PROGRAM"

image open installed developer
run open "-vga none" "sicherheit" "/bin/kerntest"
want open "installed, developer access, no screen: console answers" "$ANSWER"
want open "installed, developer access, no screen: a program runs" "$PROGRAM"
wantnot open "installed, developer access, no screen: nothing refused" "$CLOSED"

image tile installed developer
# the Enter after key 1 gives a second prompt: `pwd` before and after keeps the answers in step
run tile "" "@1" "pwd" "sicherheit" "pwd"
want tile "installed, developer access, screen: start page shown" "$PAGE"
want tile "installed, developer access, screen: tile 1 is the terminal" "$PROMPT"
want tile "installed, developer access, screen: console answers" "$ANSWER"

for l in plain closed page open tile; do
  if grep -aqiE "kernel panic|PANIK" "$W/$l.log"; then bad "kernel panic ($l)"; fi
done
if [ "$fail" = 0 ]; then echo "KONSOLE-ZU: ALLES OK ($n checks)"; else
  [ -n "${KONSOLE_ZU_KEEP:-}" ] && cp "$W"/*.log "$KONSOLE_ZU_KEEP"/ 2>/dev/null || true
  echo "KONSOLE-ZU: FEHLER"; exit 1
fi
