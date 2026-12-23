#!/usr/bin/env bash
# Recovery of every driver class that runs as a process (OFFEN-PLAN 7.27 (b)-(d), 7.31 "Offen, Software" (a)-(c)):
# one fault injector for all of them, at the device handle of a test kernel (svcdev/pci/einspeisen.rs) - the
# drivers are the shipped ones. Classes: virtio-blk, NVMe, AHCI, xHCI (with a stick), virtio-net,
# vmxnet3, HDA; with `alle` also SDHCI, IDE, e1000e, igb, RTL8139. Faults per class: SIGKILL while idle and in the middle of its work, a driver
# that hangs (the kernel ends it), garbage in every DMA buffer, buffers gone from the device's page table (real
# DMA faults), and seven kills and restarts in a row (memory, vectors, handles as before). After each: the
# device bound again and used, a second driver process untouched, no kernel stop.
# Unsteady with `alle`: e1000e / dma-weg (1 of 7 runs without network after the restart, cause open).
# RTL8139 / dma-weg: the card reports its frames as sent although it could not read them, the driver has nothing to
# notice - the kernel ends it when the faults go on (svcdev/pci/sturm.rs, docs/integration/treiber-sicherheit.md).
# Not here: the cap of a crash loop (ultar-init: cargo test -p ultar-init), virtio-gpu (no wait on its handle;
# anzeige-treiber.sh), AC'97 (ton-treiber.sh), E610, BE200, NPU (no QEMU model).
#   treiber-recovery.sh [<class> ... | alle]   (without: the seven classes of the CI, under 6 minutes)
# Result: TREIBER-RECOVERY: ALLES OK; the table class x fault in out/treiber-recovery/tabelle.md.
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
OUT="${TREIBER_RECOVERY_OUT:-out/treiber-recovery}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/treiber-recovery.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
rm -rf "$OUT"; mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
# the test kernel in a target directory of its own: the shipped kernel's file stays as it is
if [ -z "${TESTKERN:-}" ]; then
  # shellcheck source=scripts/baupfad.sh
  ( cd kernel/ultar-kern && source ../../scripts/baupfad.sh && ULTAR_TEST_FEHLER=1 ULTAR_PANIK_S=3 ULTAR_HAENGER_S=4 RUSTC_BOOTSTRAP=1 \
    baupfad_cargo kernel/ultar-kern build --locked --release --features konsole --target-dir "$PWD/target/testkern" ) > "$OUT/bau.log" 2>&1 \
    || { tail -20 "$OUT/bau.log"; echo "TREIBER-RECOVERY: FEHLER (test kernel build)"; exit 1; }
  TESTKERN=kernel/ultar-kern/target/testkern/x86_64-unknown-uefi/release/ultar-kern.efi
fi
if FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh "$TESTKERN" >/dev/null 2>&1; then
  echo "FAIL  treiber-recovery: the release gate takes the test kernel"; exit 1
fi
TARGET="${TREIBER_RECOVERY_TARGET:-$SCRATCH/target}"
RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-blocktreiber -p ultar-netztreiber -p ultar-usbtreiber \
  -p ultar-tontreiber -p ultar-zufallsquelle --target x86_64-unknown-linux-gnu --target-dir "$TARGET" \
  && RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-call --example pcmtest \
  --target x86_64-unknown-linux-gnu --target-dir "$TARGET" || { echo "TREIBER-RECOVERY: FEHLER (driver build)"; exit 1; }
BIN="$TARGET/x86_64-unknown-linux-gnu/release"
cp "$IMG" "$SCRATCH/esp.img"
mdel -i "$SCRATCH/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
mcopy -o -i "$SCRATCH/esp.img" "$TESTKERN" ::/EFI/BOOT/BOOTX64.EFI \
  && mcopy -o -i "$SCRATCH/esp.img" "$BIN"/ultar-{blocktreiber,netztreiber,usbtreiber,tontreiber,zufallsquelle} "$BIN/examples/pcmtest" ::/bin/ \
  || { echo "TREIBER-RECOVERY: FEHLER (copy into the image)"; exit 1; }
if python3 tools/kern-test/treiber-recovery.py "$SCRATCH/esp.img" "$OUT" "$@"; then
  cat "$OUT/tabelle.md"; echo "TREIBER-RECOVERY: ALLES OK"
else
  cat "$OUT/tabelle.md" 2>/dev/null; echo "TREIBER-RECOVERY: FEHLER (logs: $OUT/*.log)"; exit 1
fi
