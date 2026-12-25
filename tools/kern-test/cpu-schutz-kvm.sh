#!/usr/bin/env bash
# The processor protections on the CPU of this computer (OFFEN-PLAN 7.14, 7.16; docs/archiv/integration/kernel-cpu-schutz.md):
# QEMU's own emulation (TCG) knows neither PCID nor INVPCID nor the speculation registers, so the gates of ci.sh never
# take those paths. With KVM and `-cpu host` the kernel sees them as the host's KVM hands them on. Three starts:
#   normal      what the kernel decides by itself for this CPU; PCID for the programs with a view of their own (2.22)
#   an          KPTI forced (\ultar\kpti = an): with PCID and, where the CPU has it, INVPCID
#   ohne-pcid   KPTI forced without PCID
# each with the programs that stress address spaces, threads, signals, sleep and the protections. Every start must have
# its programs at ALLES OK and no line UNGESCHUETZT; `an` must say PCID when the CPU has it. The lines of
# /proc/ultar/cpu-schutz are printed: the evidence is for this CPU only, and through the hypervisor.
# Needs: KVM, out/ultar-kern-esp.img (IMG=1 scripts/build-kern.sh). Verdict line: "CPU-SCHUTZ-KVM: ALLES OK (<cpu>)".
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG=${IMG:-out/ultar-kern-esp.img}
[ -r /dev/kvm ] && [ -w /dev/kvm ] || { echo "skip  CPU-SCHUTZ-KVM (no KVM)"; exit 0; }
[ -s "$IMG" ] || { echo "FAIL  CPU-SCHUTZ-KVM ($IMG missing)"; exit 1; }
PATH=$PWD/tools/kern-test/kvm-shim:$PATH
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
AUS=${KEEP_LOG:-$T}; mkdir -p "$AUS"
cpu=$(sed -n 's/^model name[^:]*: //p' /proc/cpuinfo | head -1)
kann() { grep -m1 '^flags' /proc/cpuinfo | grep -qw "$1"; }
# (vorlader: a program with a view of its own – also without KPTI, there with PCID as well where the CPU has it)
progs=(kerntest zelltest rechtetest weckertest spawntest fenstertest avxtest schutztest filtertest schlaftest aslrtest vorlader)
fail=0
for wie in normal an ohne-pcid; do
  cp "$IMG" "$T/esp.img"
  if [ "$wie" != normal ]; then
    [ "$wie" = an ] && echo an >"$T/kpti" || echo an-ohne-pcid >"$T/kpti"
    mmd -i "$T/esp.img" ::/ultar </dev/null 2>/dev/null
    mcopy -o -i "$T/esp.img" "$T/kpti" ::/ultar/kpti || { echo "FAIL  $wie: switch not written"; exit 1; }
  fi
  log=$AUS/cpu-schutz-$wie.log
  CPU="host,migratable=off" SMP="${SMP:-4}" MEM=1024 timeout 900 python3 tools/kern-test/qtest.py "$T/esp.img" "cat /proc/ultar/cpu-schutz" \
    "cat /proc/ultar/kpti" "${progs[@]/#//bin/}" "/bin/weckziel 48 300" "cat /proc/ultar/cpu-schutz" >"$log" 2>&1
  muss=("Ergebnis: ALLES OK" "ZELLTEST: ALLES OK" "RECHTETEST: ALLES OK" "WECKERTEST: ALLES OK" "SPAWNTEST: ALLES OK"
    "FENSTERTEST: ALLES OK" "AVXTEST: ALLES OK" "SCHUTZTEST: ALLES OK" "FILTERTEST: ALLES OK" "SCHLAFTEST: ALLES OK"
    "ASLRTEST: ALLES OK" "WECKZIEL: ALLES OK" "VORLADER: ALLES OK")
  if [ "$wie" != normal ]; then
    muss+=("fremde-kernseiten 0" "selbstpruefung ok" "^kpti an")
  fi
  if [ "$wie" != ohne-pcid ] && kann pcid; then muss+=("^pcid an"); else muss+=("^pcid aus"); fi
  if [ "$wie" != ohne-pcid ] && kann invpcid; then muss+=("^invpcid an"); fi
  tr -d '\r' <"$log" >"$T/log"
  rot=0
  for m in "${muss[@]}"; do grep -aq -- "$m" "$T/log" || { echo "FAIL  $wie: $m"; rot=1; }; done
  if grep -aqE "UNGESCHUETZT|kernel panic|PANIK" "$T/log"; then
    echo "FAIL  $wie:"; grep -aE "UNGESCHUETZT|kernel panic|PANIK" "$T/log" | sort -u | head -5; rot=1
  fi
  echo "---- $wie"; grep -a "a system call" "$T/log"; awk '/^cpu /{n++} n==1&&/^(cpu|arch_cap|ibpb|retpoline|kpti|spectre|bhi|stibp|ssbd|srso|mds|l1tf|smep|smap|umip|eintritt|spek|schalter|pcid|invpcid)/' \
    "$T/log" | head -30
  [ "$rot" = 0 ] && echo "ok    $wie" || fail=1
done
[ "$fail" = 0 ] && echo "CPU-SCHUTZ-KVM: ALLES OK ($cpu)" || { echo "CPU-SCHUTZ-KVM: FEHLER ($cpu)"; exit 1; }
