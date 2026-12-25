#!/usr/bin/env bash
# Every system app of the image on the Ultar kernel, started through the launcher, each with its window on the
# screen: ultar-init (not PID 1) starts the shipped logd, bus, seat, compositor and launcher definitions, each as
# its own user; appstest (system/core/ultar-launcher/examples/appstest.rs) signs the image's app manifests
# (tools/vm/system-apps.sh, the same as tools/vm/make-vmware.sh installs) with a system key, installs them over
# the bus and starts one app after the other with launcher.start, as the shell does for a tile; each runs in its
# cell as its own user with the image's arguments. The host (tools/kern-test/apps-qemu.py) judges the screen:
# a window with content (colours, text and symbols, not black, not another app's picture), still there HOLD
# seconds later, and the app still running with the same process until the launcher stops it.
# Before the apps run, appstest checks the revoked keys (B-06) on the kernel: a signed list (the format the launcher
# reads, published where the Store publishes it) revokes a second system key; a package of that key is refused at
# installation, an app of it installed before is refused at start ("APPTEST: WIDERRUF OK …", required below).
# Verdict line: "APPS: ALLES OK" (and one line "APP <id>: OK …" per app).
# IMG=<esp image> to use a built kernel image (else scripts/build-kern.sh builds one);
# APPS_BIN=<dir> with static ultar-init, ultar-busd, ultar-logd, ultar-devd-seat, ultar-compositor, ultar-launcher,
# the app programs and examples/appstest (else built here). APPS_ONLY="<id> …": only these apps (for working on
# one; the verdict then names only them). LANG_CODE: the apps' language (ar, as the image).
# SHOTS=<prefix> keeps the screenshots (<prefix>-<id>.png; out/apps-kern/shot by default).
set -euo pipefail
trap 'echo "apps-e2e: line $LINENO ended with $?: $BASH_COMMAND" >&2' ERR   # no silent end (CI 24.12.2026)
cd "$(dirname "$0")/../.."
source tools/vm/system-apps.sh
system_apps "${LANG_CODE:-ar}"
IFS='|' read -r -a app_list <<<"$SYSTEM_APPS"
programs=""
for entry in "${app_list[@]}"; do rest=${entry#*:}; programs="$programs ${rest%%:*}"; done
IMG="${IMG:-}"
# the kernel is built in its own target directory (build-kern.sh looks for it there)
if [ -z "$IMG" ]; then env -u CARGO_TARGET_DIR IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${APPS_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release --target x86_64-unknown-linux-gnu \
    -p ultar-init -p ultar-busd -p ultar-logd -p ultar-devd -p ultar-compositor -p ultar-launcher \
    $(for p in $programs; do printf -- '-p %s ' "$p"; done) --features ultar-store/gui --bins
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release --target x86_64-unknown-linux-gnu \
    -p ultar-launcher --example appstest
  APPS_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
# the manifests as the image has them, the programs in /bin of the boot medium instead of /usr/bin
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p "$WORK/apptest" "$WORK/bin"
for entry in "${app_list[@]}"; do
  id=${entry%%:*}; rest=${entry#*:}; prog=${rest%%:*}; args=${rest#*:}
  if [ -n "${APPS_ONLY:-}" ] && ! [[ " $APPS_ONLY " == *" $id "* ]]; then continue; fi
  system_app_manifest "$id" "$prog" "$args" "$VERSION" /bin >"$WORK/apptest/$id.toml"
  echo "$id" >>"$WORK/apptest/apps.txt"
  cp "$APPS_BIN/$prog" "$WORK/bin/"
done
[ -s "$WORK/apptest/apps.txt" ] || { echo "FAIL  APPS (APPS_ONLY names no app of the image)"; exit 2; }
for b in ultar-init ultar-busd ultar-logd ultar-devd-seat ultar-compositor ultar-launcher examples/appstest; do
  cp "$APPS_BIN/$b" "$WORK/bin/"
done
strip "$WORK"/bin/* 2>/dev/null || true
# A larger copy of the image: the static programs (fonts inside) do not fit the 64 MiB test image.
size=$(( $(du -sm "$WORK/bin" | cut -f1) + 256 ))
truncate -s "${size}M" "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
mcopy -o -i "$WORK/esp.img" "$WORK"/bin/* ::/bin/
mcopy -s -i "$WORK/esp.img" "$WORK/apptest" ::/
rm -rf "$WORK/content" "$WORK/bin"
LOG="${LOG:-$WORK/apps-e2e.log}"
SHOTS="${SHOTS:-out/apps-kern/shot}"; mkdir -p "$(dirname "$SHOTS")"
n=$(wc -l <"$WORK/apptest/apps.txt")
# about a minute an app under TCG, seconds with KVM; the limit covers TCG
SMP="${SMP:-2}" MEM="${MEM:-3072}" timeout $(( 900 + n * 420 )) python3 tools/kern-test/apps-qemu.py "$WORK/esp.img" "$SHOTS" \
  "/bin/appstest --bin /bin --work /tmp/at --apps /apptest --group-root /sys/fs/cgroup" > "$LOG" 2>&1 || true
grep -aE "^(APP |screen )|APPTEST: WIDERRUF" "$LOG" | tr -d '\r' || true
# a refused system call of a filtered service or app (P1.3) fails the run
if grep -a "\[filter\].*verweigert" "$LOG" | head -5 | grep . ; then echo "Systemaufruf verweigert (Filter)"; fi
if grep -aq "^APPS: ALLES OK" "$LOG" && grep -aq "APPTEST: ALLES OK" "$LOG" && grep -aq "APPTEST: WIDERRUF OK " "$LOG" \
    && ! grep -aqiE "kernel panic|PANIK" "$LOG" \
    && ! grep -aq "\[filter\].*verweigert" "$LOG"; then
  echo "ok    $(grep -a '^APPS: ALLES OK' "$LOG" | tr -d '\r')"
else
  echo "FAIL  APPS"; grep -aE "^APPS|APPTEST|appstest:|ultar-init|refused|exit " "$LOG" | tr -d '\r' | tail -60
  echo "--- the last lines of the machine:"; tail -n 25 "$LOG" | tr -d '\r' | cut -c1-300; exit 1
fi
