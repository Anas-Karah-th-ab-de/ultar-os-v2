#!/usr/bin/env bash
# Ultar Office (external/ibis-office) on the Ultar kernel (QEMU): the unpacked store package on the data disk,
# office-kern asks the program for its version (loader, C library and program run on the kernel), starts the
# compositor on the screen and the package's starter with a document; a screenshot is taken.
# APP=<the unpacked package> (the payload of office-suite-<version>.payload.tar.gz) DOC=<a .docx>;
# IMG=<esp image> (else scripts/build-kern.sh builds one); SHOT=<png> (default out/office-kern.png);
# KERN_BIN=<dir> with the static ultar-compositor and examples/office-kern (else built here).
# Last line: "ok    OFFICE-KERN: ALLES OK (…)" (and the screenshot to look at) or "FAIL  OFFICE-KERN".
set -euo pipefail
cd "$(dirname "$0")/../.."
APP="${APP:?the unpacked package}"; DOC="${DOC:?a .docx}"
[ -x "$APP/ultar-office-suite" ] && [ -f "$APP/assets/libexec/ibisOffice" ] || { echo "FAIL  OFFICE-KERN ($APP is not the package)"; exit 2; }
IMG="${IMG:-}"
# the kernel is built in its own target directory (build-kern.sh looks for it there)
if [ -z "$IMG" ]; then env -u CARGO_TARGET_DIR IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${KERN_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked --target x86_64-unknown-linux-gnu \
    -p ultar-compositor --bin ultar-compositor -p ultar-office-suite --example office-kern
  KERN_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
truncate -s 512M "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
for b in ultar-compositor examples/office-kern; do
  cp "$KERN_BIN/$b" "$WORK/$(basename "$b")"; strip "$WORK/$(basename "$b")" 2>/dev/null || true
  mcopy -o -i "$WORK/esp.img" "$WORK/$(basename "$b")" ::/bin/
done
# the data disk: the package as the launcher unpacks it, one area with one document, the app's data area
mkdir -p "$WORK/data/areas/documents" "$WORK/data/office"
cp -a "$APP" "$WORK/data/app"
cp "$DOC" "$WORK/data/areas/documents/a.docx"
size=$(( $(du -sm "$WORK/data" | cut -f1) * 3 / 2 + 512 ))
# every block group initialised (no uninit_bg/metadata_csum), as in foreign-app-kern.sh
mke2fs -q -t ext4 -O ^metadata_csum,^uninit_bg -m 0 -E root_owner=0:0 -d "$WORK/data" "$WORK/data.ext4" "${size}M"
rm -rf "$WORK/data"
python3 tools/kern-test/gptimg.py "$WORK/disk.img" "ultar-data:linux:$WORK/data.ext4"
rm -f "$WORK/data.ext4"
SHOT="${SHOT:-out/office-kern.png}"; mkdir -p "$(dirname "$SHOT")"
LOG="${LOG:-$WORK/office-kern.log}"
MEM="${MEM:-6144}" SMP="${SMP:-4}" timeout 5400 python3 tools/kern-test/office-qemu.py "$WORK/esp.img" "$WORK/disk.img" "$SHOT" \
  "/bin/office-kern --bin /bin --app /data/app --data /data/office --areas /data/areas --uri files://documents/a.docx --draw ${DRAW:-90}" > "$LOG" 2>&1 || true
grep -aE "^OFFICE-KERN" "$LOG" | tr -d '\r' || true
if grep -aiqE "kernel panic|PANIK" "$LOG"; then echo "FAIL  kernel panic"; grep -aiE -A5 "kernel panic|PANIK" "$LOG" | head -20; exit 1; fi
if grep -aq "^OFFICE-KERN: ALLES OK" "$LOG" && grep -aq "OFFICE-KERN-SHOT:" "$LOG"; then
  echo "ok    OFFICE-KERN: ALLES OK ($(grep -aoE 'OFFICE-KERN-SHOT:.*' "$LOG" | tr -d '\r'))"
else
  echo "FAIL  OFFICE-KERN"; tr -d '\r' <"$LOG" | grep -avE "^\s*$" | tail -40; exit 1
fi
