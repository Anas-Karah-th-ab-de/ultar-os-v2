#!/usr/bin/env bash
# Read-only look at a running Ultar device over the developer access (OFFEN-PLAN 7.13, 7.14, 7.16, 7.23, 7.3a): what the
# kernel says about its own protections, judged. Changes nothing, starts nothing but `cat` and `uname`; about 10 seconds.
#   tools/kern-test/geraet-ablesen.sh <ssh target> [ssh options …]     e.g. root@192.0.2.7 -p 2222
#   tools/kern-test/geraet-ablesen.sh --datei <file>    the same answers written down on the device (tools/geraet-lebenszyklus)
# Needs the access to be on and this computer's key on its list. Verdict line: "GERAET-ABLESEN: ALLES OK".
set -uo pipefail
[ $# -ge 1 ] || { sed -n '2,7p' "$0"; exit 2; }
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
if [ "$1" = --datei ]; then sed -n '/^ABLESEN/,/^=== ende/p' "$2" | sed 1d > "$T/alles"; ziel=; else ziel=$1; shift; fi
SSH=(ssh -o ConnectTimeout=10 -o BatchMode=yes "$@" "$ziel")
[ -z "$ziel" ] || "${SSH[@]}" 'uname -a; for f in cpu-schutz kpti sysfilter verity rechte firewall boot_slot; do echo "=== $f"; cat /proc/ultar/$f 2>&1; done; echo "=== ende"' \
  >"$T/alles" 2>"$T/err" || { echo "FAIL  no answer: $(head -1 "$T/err")"; exit 1; }
rot=0
teil() { awk -v t="=== $1" '$0 == t {an = 1; next} /^=== / {an = 0} an' "$T/alles" | tr -d '\r'; }
ok() { echo "ok    $1"; }
nein() { echo "FAIL  $1"; rot=1; }
grep -q "^=== ende" "$T/alles" && ok "read: $(head -1 "$T/alles" | cut -c1-100)" || nein "the answer was cut off"
teil cpu-schutz | grep -E "^(cpu|arch_cap|smep|smap|kpti|spectre|bhi|ibpb|stibp|ssbd)" | sed 's/^/      /'
[ -n "$(teil cpu-schutz)" ] && ! teil cpu-schutz | grep -q UNGESCHUETZT && ok "7.14/7.16: no protection reported as missing" \
  || nein "7.14/7.16: $(teil cpu-schutz | grep UNGESCHUETZT | head -3 | tr '\n' ' ')"
teil cpu-schutz | grep -q "virtuell" && nein "this is a virtual machine: no evidence for a device" || ok "not a virtual machine"
if teil kpti | grep -q "^kpti an"; then
  teil kpti | grep -q "fremde-kernseiten 0" && ok "7.14: KPTI on, no foreign kernel page in the user view ($(teil kpti | grep ^pcid))" || nein "7.14: KPTI user view"
else
  teil kpti | grep -q "^noetig nein" && ok "7.14: KPTI off, this CPU does not need it" || nein "7.14: KPTI off although needed"
fi
[ -n "$(teil sysfilter)" ] && ok "7.13: /proc/ultar/sysfilter answers" || nein "7.13: /proc/ultar/sysfilter is empty"
teil sysfilter | head -12 | sed 's/^/      /'
teil verity | grep -qw ungeprueft && nein "7.3a: the system partition runs unchecked (laboratory kernel)" || { teil verity | grep -qi geprueft \
  && ok "7.3a: system partition checked: $(teil verity | head -1)" || nein "7.3a: $(teil verity | head -1)"; }
mit=$(teil rechte | grep -cE '^ *[0-9]+ +851 +851 +0+ .* ultar-sshd$')
if [ "$mit" -ge 1 ] && [ "$(teil rechte | grep -cE '^ *[0-9]+ +850 .* ultar-sshd$')" -ge 1 ]; then
  ok "7.23 (V-15): the SSH connection runs as 851 without a right, the listener as 850"
elif [ -z "$ziel" ] && ! teil rechte | grep -qE "^ *[0-9]+ +851 .* ultar-sshd$"; then
  echo "note  7.23 (V-15): no SSH connection while it was read, only the listener ($(teil rechte | grep -c ' ultar-sshd'))"
else
  nein "7.23 (V-15): $(teil rechte | grep ' ultar-sshd' | head -3 | tr -s ' ' | tr '\n' ';')"
fi
[ "$rot" = 0 ] && echo "GERAET-ABLESEN: ALLES OK" || { echo "GERAET-ABLESEN: FEHLER"; exit 1; }
