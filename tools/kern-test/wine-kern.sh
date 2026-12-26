#!/usr/bin/env bash
# What Wine and other Linux programs need from the Ultar kernel (docs/archiv/integration/kern-wine.md), with
# winetest (kernel/ultar-kern/user/winetest.c): mmap address wishes (hint, MAP_FIXED_NOREPLACE, MAP_FIXED over
# other mappings, partial munmap/mremap, MAP_32BIT, large MAP_NORESERVE reservations, the second low window
# at 0x7c000000 for Wine's preloader and KUSER_SHARED_DATA), fault siginfo (si_addr, si_code, REG_CR2),
# waitid (P_PID, P_ALL, P_PGID, WEXITED|WNOHANG|WNOWAIT), arch_prctl GS kept across switches and fork,
# sigaltstack with SA_ONSTACK and SS_AUTODISARM, MAP_SHARED on files (coherent with read/write, msync).
# vorlader (user/vorlader.c): who insists on an address of a Windows program, 0x140000000 above all, gets a view of its own
# at that moment, with all it had mapped before; until then it shares the common one (OFFEN-PLAN 2.22).
# A second run with KPTI forced and 4 GiB: there QEMU's firmware lies in the second low window and it is closed without
# KPTI; with it a program has its pages below 2 GiB in its own view (docs/archiv/integration/kern-wine.md, "Room below 4 GiB").
# A third with 6 GiB and without KPTI: that window is open in a view of its own alone (vorlader begins with one, winetest
# runs in one as a whole), and the machine has memory at 0x140000000 itself.
# IMG=<esp image> (else scripts/build-kern.sh builds one). Verdict line: "WINE-KERN: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
LOG="${WINE_KERN_LOG:-$(mktemp)}"
# Without KVM (TCG) QEMU 8.2 reads the stack of a far return (`lretq` into the 32-bit code selector 0x23) as a
# kernel access: with SMAP on, the guest gets a page fault with a supervisor error code (0x1) on a user page it has
# just written, and the wow64 child dies with SIGSEGV. Real processors (and KVM) read it as a user access; Linux
# 6.18 on hardware passes. So TCG runs this gate without SMAP; schutztest and the kernel gate check SMAP itself.
if [ -z "${CPU:-}" ] && { [ "${ULTAR_KVM:-1}" = 0 ] || [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; }; then
  export CPU="max,+smep,-smap"
  echo "wine-kern: TCG, the guest without SMAP (QEMU 8.2 far return, see above)"
fi
S=$(mktemp -d "${TMPDIR:-/tmp}/wine-kern.XXXXXX"); trap 'rm -rf "$S"' EXIT
cp "$IMG" "$S/kpti.img"; echo an > "$S/an"
mmd -i "$S/kpti.img" ::/ultar 2>/dev/null || true
mcopy -o -i "$S/kpti.img" "$S/an" ::/ultar/kpti
bad=0
for run in "$IMG 1024 $LOG without /bin/winetest" "$S/kpti.img 4096 $S/kpti with /bin/winetest" "$IMG 6144 $S/gross with /bin/winetest sicht"; do
  read -r img mem log begins winetest <<<"$run"
  SMP="${SMP:-2}" MEM=$mem WAIT="${WAIT:-180}" timeout 600 python3 tools/kern-test/qtest.py "$img" "$winetest" "/bin/vorlader" > "$log" 2>&1 || true
  echo "-- $mem MiB$([ "$img" = "$IMG" ] || echo ", KPTI forced")"
  grep -aE "^(ok|FEHLER|skip) |a system call|first wish" "$log" || true
  for want in "WINETEST: ALLES OK" "VORLADER: ALLES OK" "ok     it begins $begins a view"; do
    grep -aq "^$want" "$log" || { tail -30 "$log"; echo "FEHLER missing: $want"; bad=1; }
  done
  # (1 GiB has no room for a second large program, vorlader says so; the other machines have it)
  [ "$mem" -le 1024 ] || grep -aq "^ok     beside a program that holds" "$log" || { echo "FEHLER missing: beside a program ($mem MiB)"; bad=1; }
  if grep -aqiE "kernel panic|PANIK" "$log"; then tail -30 "$log"; bad=1; fi
done
if [ "$bad" = 0 ]; then
  echo "WINE-KERN: ALLES OK"
else
  echo "WINE-KERN: FEHLER"
  exit 1
fi
