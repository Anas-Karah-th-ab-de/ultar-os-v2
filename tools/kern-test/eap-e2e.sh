#!/usr/bin/env bash
# Signing in at a cable (802.1X, OFFEN-PLAN 8.5) on the Ultar kernel with the shipped services: init, bus, log, network service and
# the sign-in service (user 877: no kernel right, no network) against a switch and a server played outside (eap-kabel.py). For each
# method: a server of a stranger, one with another name, a wrong password – refused, and no address; then the right sign-in, and an
# address at once. Counter-check: a server that knows another password must fail the run. Verdict line: "EAP-E2E: ALLES OK".
# IMG=<esp image> (else scripts/build-kern.sh builds one); METHODS="peap:1.3 …"; EAP_LOG=<file>; BUILD_ONLY=1: only the programs.
set -euo pipefail
cd "$(dirname "$0")/../.."
PROGRAMS="ultar-init ultar-busd ultar-logd ultar-authd ultar-sessiond ultar-powerd ultar-notifyd ultar-calendard ultar-audiod ultar-mediad ultar-netd ultar-btd ultar-volumed ultar-agentd ultar-folderwatch ultar-eapd"
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
T=x86_64-unknown-linux-gnu
export RUSTFLAGS="-C target-feature=+crt-static"
cargo build -q --release --target $T -p ultar-init -p ultar-busd -p ultar-logd -p ultar-auth -p ultar-sessiond -p ultar-powerd \
  -p ultar-notifyd -p ultar-calendard -p ultar-audiod -p ultar-mediad -p ultar-netd -p ultar-btd -p ultar-volumed -p ultar-agentd \
  -p ultar-folderwatch -p ultar-eapd --bins
cargo build -q --release --target $T -p ultar-powerd --example dienstetest
cargo build -q --release --target $T -p ultar-eap --example eap-partner
BIN="${CARGO_TARGET_DIR:-target}/$T/release"
if [ "${BUILD_ONLY:-0}" = 1 ]; then exit 0; fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
truncate -s 256M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"; mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
for b in $PROGRAMS examples/dienstetest; do
  cp "$BIN/$b" "$WORK/$(basename "$b")"; strip "$WORK/$(basename "$b")" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/$(basename "$b")" ::/bin/
done
OUT="${EAP_LOG:-$WORK/eap.txt}"; : > "$OUT"; bad=0
one() { LOG="$OUT.$1" timeout 600 python3 tools/kern-test/eap-kabel.py "$WORK/esp.img" "$BIN/examples/eap-partner" "$@" >> "$OUT" 2>&1; }
for m in ${METHODS:-peap:1.3 ttls:1.2 tls:1.3}; do
  if one "${m%:*}" "${m#*:}"; then echo "ok     ${m%:*} over TLS ${m#*:}"; else echo "FEHLER ${m%:*} over TLS ${m#*:}"; bad=1; fi
done
if one peap 1.3 --wrong; then echo "FEHLER counter-check: another password at the server went through"; bad=1
elif grep -aq "the right sign-in: (Failed, Some(Refused))" "$OUT"; then echo "ok     counter-check: refused with another password at the server"
else echo "FEHLER counter-check: failed for another reason"; bad=1; fi
if [ $bad = 0 ]; then echo "ok    EAP-E2E: ALLES OK"; else grep -aE "KABEL|DIENSTE|switch" "$OUT" | tail -40; echo "FAIL  EAP-E2E"; exit 1; fi
