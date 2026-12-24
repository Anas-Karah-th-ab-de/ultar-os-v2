#!/usr/bin/env bash
# What Wine and other Linux programs need from the Ultar kernel (docs/archiv/integration/kern-wine.md), with
# winetest (kernel/ultar-kern/user/winetest.c): mmap address wishes (hint, MAP_FIXED_NOREPLACE, MAP_FIXED over
# other mappings, partial munmap/mremap, MAP_32BIT, large MAP_NORESERVE reservations, the second low window
# at 0x7c000000 for Wine's preloader and KUSER_SHARED_DATA), fault siginfo (si_addr, si_code, REG_CR2),
# waitid (P_PID, P_ALL, P_PGID, WEXITED|WNOHANG|WNOWAIT), arch_prctl GS kept across switches and fork,
# sigaltstack with SA_ONSTACK and SS_AUTODISARM, MAP_SHARED on files (coherent with read/write, msync).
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
SMP="${SMP:-2}" WAIT="${WAIT:-180}" timeout 600 python3 tools/kern-test/qtest.py "$IMG" "/bin/winetest" > "$LOG" 2>&1 || true
grep -aE "^(ok|FEHLER|skip) " "$LOG" || true
if grep -aq "^WINETEST: ALLES OK" "$LOG" && ! grep -aqiE "kernel panic|PANIK" "$LOG"; then
  echo "WINE-KERN: ALLES OK"
else
  tail -30 "$LOG"
  echo "WINE-KERN: FEHLER"
  exit 1
fi
