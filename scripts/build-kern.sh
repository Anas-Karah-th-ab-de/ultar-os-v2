#!/usr/bin/env bash
# Baut den Ultar-Kern (eigener Rust-Kernel, UEFI) und optional ein startfähiges Testabbild.
#   scripts/build-kern.sh            → kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
#   IMG=1 scripts/build-kern.sh      → zusätzlich out/ultar-kern-esp.img (FAT, \EFI\BOOT\BOOTX64.EFI)
#   RUN=1 scripts/build-kern.sh      → in QEMU starten (Konsole auf dem Terminal)
#   KERN_FEATURES=verity-labor …     → Laborkern des geprüften Starts (Slot ohne Signatur startet ungeprüft,
#                                      Entwicklungsschlüssel vertraut; nie für ein Release, check-kern-verity.sh)
# Werkzeugkette: Rust mit Ziel x86_64-unknown-uefi (rustup target add x86_64-unknown-uefi) ODER Ubuntu-Pakete
# rustc-1.97 cargo-1.97 rust-1.97-src (dann baut cargo core/alloc aus den Quellen mit).
set -euo pipefail
# private scratch directory per run: fixed names under /tmp break on a shared runner (another user's
# file) and could be pre-planted as links
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/ultar-kern.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
cd "$(dirname "$0")/../kernel/ultar-kern"
[ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export RUSTC_BOOTSTRAP=1
# through the fixed build path (reproducible, scripts/baupfad.sh)
source ../../scripts/baupfad.sh
baupfad_cargo kernel/ultar-kern build --locked --release ${KERN_FEATURES:+--features "$KERN_FEATURES"}
EFI=target/x86_64-unknown-uefi/release/ultar-kern.efi
ls -la "$EFI"
# ohne das Labor-Feature ferntest gebaut (Kennung im Kern, OFFEN-PLAN 7.1b); die CI-Kernprüfung läuft hierüber
bash ../../tools/release/check-kern-ferntest.sh "$EFI"
# geprüfter Start (OFFEN-PLAN 7.3a): Release-Kern ohne verity-labor; ein bestellter Laborkern wird als solcher gemeldet
case " ${KERN_FEATURES:-} " in *verity-labor*) VERITY_LABOR=1 ;; *) VERITY_LABOR=0 ;; esac
VERITY_LABOR=$VERITY_LABOR bash ../../tools/release/check-kern-verity.sh "$EFI"
OUT=../../out; mkdir -p "$OUT"
if [ "${IMG:-0}" = 1 ] || [ "${RUN:-0}" = 1 ]; then
  # 128 MiB: the gates copy their own programs into a copy of this image (driver processes, pcmtest, devd);
  # with the compositor and busybox of the CI the former 64 MiB ran full ("Disk full", 17.12.2026)
  rm -f "$OUT/ultar-kern-esp.img"; truncate -s 128M "$OUT/ultar-kern-esp.img"
  # mtools: file times from SOURCE_DATE_EPOCH, stored as local time – in UTC
  export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)} TZ=UTC
  mkfs.vfat --invariant -F 32 -n ULTAR-KERN "$OUT/ultar-kern-esp.img" >/dev/null
  mmd -i "$OUT/ultar-kern-esp.img" ::/EFI ::/EFI/BOOT
  mcopy -i "$OUT/ultar-kern-esp.img" "$EFI" ::/EFI/BOOT/BOOTX64.EFI
  # Testprogramme für Ring 3 (statisch) und – falls vorhanden – Ubuntus busybox-static unverändert
  mmd -i "$OUT/ultar-kern-esp.img" ::/bin
  # -B: the test programs are rebuilt every time (checked-in binaries can be older than their sources while a
  # checkout gives both the same time stamp)
  ( cd user && make -s -B ) && for p in user/hallo user/hallo-glibc user/kerntest user/ereignis user/fadentest user/blocktest user/lauscher user/zelltest user/grenztest user/ausbruch user/rechtetest user/geraetetest user/weckertest user/spawntest user/ext4test user/grossdatei user/mehrkern user/schlaftest user/fenstertest user/installtest user/bttest user/ausschalttest user/nettest user/avxtest user/schutztest user/crypttest user/growtest user/zellnetz user/zellbind user/fremdtest user/winetest user/fdtest user/weckziel user/filtertest user/zuteiltest user/sysfuzz user/stapeltest user/aslrtest user/pcitest user/netzproz user/usbproz user/tonproz user/plattenproz; do mcopy -i "$OUT/ultar-kern-esp.img" "$p" ::/bin/; done
  # Compositor + its test client (static builds, docs/integration/ultar-compositor.md), if built
  for p in ultar-compositor ultar-compositor-testclient; do
    b="${COMPOSITOR_BIN:-../../target/x86_64-unknown-linux-gnu/release}/$p"; [ -x "$b" ] && mcopy -i "$OUT/ultar-kern-esp.img" "$b" ::/bin/
  done
  BB=$(bash ../../scripts/static-busybox.sh)   # /bin/busybox, or busybox-static on newer Ubuntu
  if [ -n "$BB" ]; then
    mcopy -i "$OUT/ultar-kern-esp.img" "$BB" ::/bin/busybox
    "$BB" --list > "$SCRATCH/applets" && mcopy -i "$OUT/ultar-kern-esp.img" "$SCRATCH/applets" ::/bin/.applets
  fi
  printf 'Willkommen auf dem Ultar-Kern.\nDiese Datei liegt auf der FAT-Startpartition.\n' > "$SCRATCH/liesmich.txt"
  mcopy -i "$OUT/ultar-kern-esp.img" "$SCRATCH/liesmich.txt" ::/liesmich.txt
  ls -la "$OUT/ultar-kern-esp.img"
fi
if [ "${RUN:-0}" = 1 ]; then
  CODE=/usr/share/OVMF/OVMF_CODE_4M.fd; cp /usr/share/OVMF/OVMF_VARS_4M.fd "$SCRATCH/vars.fd"
  exec qemu-system-x86_64 -machine q35 -m 1024 -smp 4 -cpu max -drive if=pflash,format=raw,readonly=on,file=$CODE \
    -drive if=pflash,format=raw,file="$SCRATCH/vars.fd" -drive file="$OUT/ultar-kern-esp.img",if=none,id=b,format=raw \
    -device virtio-blk-pci,drive=b -netdev user,id=n -device virtio-net-pci,netdev=n -serial stdio
fi
