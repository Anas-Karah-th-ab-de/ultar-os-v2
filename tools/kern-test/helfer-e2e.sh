#!/usr/bin/env bash
# The helper and the document apps under the real launcher on the Ultar kernel (OFFEN-PLAN 5.11): ultar-init (not
# PID 1) starts the shipped logd, bus, launcher and agentd definitions; launchtest --helfer installs pdf, sheet and
# doc with their own manifests as signed packages, and the helper reads and changes documents through each app's
# service in its cell (system/core/ultar-launcher/examples/launchtest/helper.rs; stand-ins: model, settings,
# system dialog). Also Ultar Office's service in its cell (5.9) and a file chosen for another device (5.12):
# office_send.rs; stand-ins there: ibisOffice, the Files window, the mesh. Verdict line: "HELFER: ALLES OK".
# IMG=<esp image> to use a built kernel image (else scripts/build-kern.sh builds one);
# HELFER_BIN=<dir> with static builds of the programs and examples/launchtest (else built here);
# HELFER_MANIFEST_SED=<sed script> changes the manifests (counter-proof: '/^bus /d', a cell without the bus, must fail).
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then env -u CARGO_TARGET_DIR IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
PROGRAMS="ultar-init ultar-busd ultar-logd ultar-launcher ultar-agentd"
if [ -z "${HELFER_BIN:-}" ]; then
  export RUSTFLAGS="-C target-feature=+crt-static"
  cargo build -q --locked --release --target x86_64-unknown-linux-gnu --bins \
    -p ultar-init -p ultar-busd -p ultar-logd -p ultar-launcher -p ultar-agentd -p ultar-pdf -p ultar-sheet -p ultar-doc \
    -p ultar-office-suite
  cargo build -q --locked --release --target x86_64-unknown-linux-gnu -p ultar-launcher --example launchtest
  HELFER_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/bin" "$WORK/helfer" "$WORK/content"
for b in $PROGRAMS examples/launchtest; do cp "$HELFER_BIN/$b" "$WORK/bin/"; done
for id in pdf sheet doc office-suite files; do
  mkdir -p "$WORK/helfer/$id"; manifest="apps/ultar-$id/ultar-app.toml"
  case "$id" in
    # the shipped agent; the stand-in for ibisOffice where the package has its loader (OFFEN-PLAN 5.9)
    office-suite) manifest=external/ibis-office/host/ultar-app.toml
      mkdir -p "$WORK/helfer/$id/assets/runtime/lib"
      cp "$HELFER_BIN/ultar-office-agent" "$HELFER_BIN/ultar-office-suite" "$WORK/helfer/$id/"
      cp "$HELFER_BIN/ultar-office-fake" "$WORK/helfer/$id/assets/runtime/lib/ld-linux-x86-64.so.2" ;;
    # the Files window: launchtest itself chooses like a person (office_send.rs, OFFEN-PLAN 5.12)
    files) cp "$HELFER_BIN/examples/launchtest" "$WORK/helfer/$id/ultar-files" ;;
    *) cp "$HELFER_BIN/ultar-$id" "$WORK/helfer/$id/" ;;
  esac
  # arch and exec before the first [table], as tools/release/build-apps.sh writes them
  sed "0,/^\[/s|^\[|arch = \"x86_64\"\nexec = \"/app/ultar-$id\"\n\n[|" "$manifest" |
    sed "${HELFER_MANIFEST_SED:-}" >"$WORK/helfer/$id.toml"
done
strip "$WORK"/bin/* "$WORK"/helfer/*/ultar-* 2>/dev/null || true
size=$(( $(du -sm "$WORK/bin" "$WORK/helfer" | awk '{s+=$1} END {print s}') + 256 ))
truncate -s "${size}M" "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
mcopy -o -i "$WORK/esp.img" "$WORK"/bin/* ::/bin/
mcopy -s -i "$WORK/esp.img" "$WORK/helfer" ::/
LOG="${LOG:-$WORK/helfer-e2e.log}"
SMP="${SMP:-2}" MEM="${MEM:-2048}" WAIT="${WAIT:-600}" timeout 900 python3 tools/kern-test/qtest.py "$WORK/esp.img" \
  "/bin/launchtest --bin /bin --work /tmp/lt --groups --helfer /helfer" > "$LOG" 2>&1 || true
if grep -aq "HELFER: ALLES OK" "$LOG" && ! grep -aqiE "kernel panic|PANIK" "$LOG" \
  && ! grep -aq "\[filter\].*verweigert" "$LOG"; then
  if [ "${VERBOSE:-0}" = 1 ]; then grep -aE "^HELFER" "$LOG"; fi
  echo "ok    HELFER: ALLES OK (document apps through the launcher, changed only after a yes)"
else
  echo "FAIL  HELFER"; grep -aE "HELFER|ultar-init|refused|verweigert|exit " "$LOG" | tail -40
  # (a message of several lines: its rest)
  grep -aA40 "[A-Z]: FEHLER" "$LOG" | tail -n +2; exit 1
fi
