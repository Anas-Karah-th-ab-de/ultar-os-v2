#!/usr/bin/env bash
# Self-check for agents. Every command ends with a verdict line, exit code 0 only on success.
#   tools/agent/verify.sh quick [crate ...]    fmt + ultar-check + clippy + tests of the named crates (minutes)
#   tools/agent/verify.sh kern  [name ...]     build kernel image once, run the named end-to-end checks
#   tools/agent/verify.sh list                 names and verdict lines of the end-to-end checks
# Names for `kern`: see `list`. `kern smoke` = AUSSCHALTEN + SSH. Environment: SMP=<cpus> QEMU, ULTAR_KVM=0 forces emulation.
# Crates may also be given as manifest paths (drivers/kernel/*/Cargo.toml), which are not in the workspace.
set -uo pipefail
cd "$(dirname "$0")/../.."
export ULTAR_LANG=en CARGO_TERM_COLOR=never
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export PATH="$PWD/tools/kern-test/kvm-shim:$PATH"
if [ "${ULTAR_KVM:-1}" != 0 ] && [ -r /dev/kvm ] && [ -w /dev/kvm ]; then export SMP="${SMP:-$(( $(nproc) / 2 > 8 ? 8 : $(nproc) / 2 < 2 ? 2 : $(nproc) / 2 ))}"; fi

# name | script | verdict line | seconds (timeout)
CHECKS='
ausschalten|ausschalten.sh|AUSSCHALTEN: ALLES OK|600
ssh|ssh-e2e.sh|SSH: ALLES OK|900
usbnet|usb-net-e2e.sh|RNDIS: bind, MAC/DHCP/TCP|900
netz|netz-e2e.sh|NETZ: ALLES OK|1200
init|init-e2e.sh|INIT: ALLES OK|900
svc|svc-e2e.sh|SVC: ALLES OK|900
dienste|dienste-e2e.sh|DIENSTE: ALLES OK|1200
launcher|launcher-e2e.sh|LAUNCHER: ALLES OK|900
desktop|desktop-e2e.sh|DESKTOP: ALLES OK|1200
settings|settings-e2e.sh|SETTINGS: ALLES OK|1200
telefon|telefon-e2e.sh|TELEFON: ALLES OK|900
bt|bt-e2e.sh|BT: ALLES OK|900
zellnetz|zell-netz-e2e.sh|ZELL-NETZ: ALLES OK|900
zellbind|zell-bind-e2e.sh|ZELL-BIND: ALLES OK|900
fremd|fremd-kern.sh|FREMD-KERN: ALLES OK|900
wine|wine-kern.sh|WINE-KERN: ALLES OK|900
foreignapp|foreign-app-kern.sh|FOREIGN-APP-KERN: ALLES OK|1800
wayland|wayland-kern.sh|WAYLAND: ALLES OK|1200
devd|devd-qemu.sh|DEVD-QEMU: ALLES OK|900
installerdisk|installer-disk.sh|INSTALLER-DISK: ALLES OK|900
installer|installer-e2e.sh|INSTALLER: ALLES OK|3600
crypt|crypt-data.sh|CRYPTTEST: ALLES OK|1200
ext4|ext4-durable.sh|EXT4TEST: ALLES OK|1200
ab|ab-test.sh|AB-TEST: ALLES OK|1200
rechte|rechte-ext4.sh|RECHTETEST-EXT4: ALLES OK|900
vmwarelike|vmware-like.sh|VMWARE-LIKE: ALLES OK|2400
'

fail=0
say() { printf '%s\n' "$*"; }
ok()  { say "ok    $*"; }
bad() { say "FAIL  $*"; fail=1; }

quick() {
  local crates=("$@")
  cargo fmt --all --check >/tmp/verify-fmt.log 2>&1 && ok "cargo fmt --all --check" || { bad "cargo fmt --all --check (cargo fmt --all, then repeat)"; grep "^Diff in" /tmp/verify-fmt.log | sed 's/:[0-9]*:$//' | sort -u | head -10; }
  if out=$(cargo run --locked -q -p ultar-check -- all --target-dir target/aarch64-unknown-linux-gnu 2>&1); then ok "ultar-check all ($(echo "$out" | tail -1 | cut -c1-80))"; else bad "ultar-check all"; echo "$out" | tail -15; fi
  local strict; strict=" $(grep -E '^\s*STRICT_PACKAGES:' .github/workflows/ci.yml | sed 's/.*STRICT_PACKAGES://') "
  for c in "${crates[@]}"; do
    local man=() name="$c"
    if [[ "$c" == */Cargo.toml ]]; then man=(--manifest-path "$c"); else man=(-p "$c"); fi
    local deny=""; [[ "$strict" == *" -p $name "* || "$c" == */Cargo.toml ]] && deny="-D warnings"
    if out=$(cargo clippy "${man[@]}" --all-targets -- $deny 2>&1); then ok "clippy $c ${deny:+(strict)}"; else bad "clippy $c"; echo "$out" | grep -E "^(error|warning)" -A6 | head -30; fi
    if out=$(cargo test -q "${man[@]}" 2>&1); then ok "test $c ($(echo "$out" | grep -oE '[0-9]+ passed' | paste -sd+ | sed 's/ passed//g' | bc 2>/dev/null || echo ?) passed)"; else bad "test $c"; echo "$out" | grep -E "FAILED|failed|panicked|error" | head -20; fi
  done
}

kern() {
  local names=("$@"); [ "${names[0]:-}" = smoke ] && names=(ausschalten ssh)
  [ "${#names[@]}" -eq 0 ] && { say "usage: verify.sh kern <name...> (see: verify.sh list)"; exit 2; }
  if ! out=$(IMG=1 bash scripts/build-kern.sh 2>&1); then bad "kernel build (scripts/build-kern.sh)"; echo "$out" | grep -E "^error" -A8 | head -40; return; fi
  ok "kernel build + image out/ultar-kern-esp.img"
  for n in "${names[@]}"; do
    local line; line=$(printf '%s\n' "$CHECKS" | grep "^$n|" || true)
    [ -z "$line" ] && { bad "unknown check '$n'"; continue; }
    IFS='|' read -r _ script verdict secs <<<"$line"
    local log; log=$(mktemp)
    timeout "$secs" bash "tools/kern-test/$script" >"$log" 2>&1; if grep -aq "$verdict" "$log" && ! grep -aqiE "kernel panic|PANIK|KERNEL EXCEPTION" "$log"; then ok "$n -> $verdict"; else bad "$n (expected: $verdict) log: $log"; tail -25 "$log"; fi
  done
}

case "${1:-}" in
  quick) shift; quick "$@";;
  kern)  shift; kern "$@";;
  list)  printf '%s\n' "$CHECKS" | awk -F'|' 'NF>=3 {printf "%-14s %-26s %s\n",$1,$2,$3}';;
  *) sed -n 2,9p "$0"; exit 2;;
esac
if [ "$fail" -eq 0 ]; then say "VERIFY: ALLES OK"; else say "VERIFY: FEHLER"; fi
exit "$fail"
