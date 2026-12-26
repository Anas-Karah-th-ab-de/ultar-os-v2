#!/usr/bin/env bash
# Baut den Ultar-Kern (eigener Rust-Kernel, UEFI) und optional ein startfähiges Testabbild.
#   scripts/build-kern.sh            → kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
#   IMG=1 scripts/build-kern.sh      → zusätzlich out/ultar-kern-esp.img (FAT, \EFI\BOOT\BOOTX64.EFI)
#                                      mit dem Testkern (Konsole für die Prüfungen, cargo-Feature konsole):
#                                      kernel/ultar-kern/target/konsole/ultar-kern.efi; KERN_KONSOLE=1 baut nur ihn mit
#   RUN=1 scripts/build-kern.sh      → in QEMU starten (Konsole auf dem Terminal)
#   KERN_FEATURES=verity-labor …     → Laborkern des geprüften Starts (Slot ohne Signatur startet ungeprüft,
#                                      Entwicklungsschlüssel vertraut; nie für ein Release, check-kern-verity.sh)
#   KERN_FEATURES=displaylink …      → Laborkern mit dem DisplayLink-Treiber (GPL-2.0; nie weitergeben, check-kern-gpl.sh)
#   KERN_TARGET=target/<name> …      → eigener Zielordner unter kernel/ultar-kern: der übliche Kern bleibt, wie er ist
#   KERN_KONSOLE=nur …               → nur der Testkern, mit IMG=1 auch das Testabbild (die A/B-Prüfung und die Gegenproben
#                                      brauchen keinen zweiten)
# Werkzeugkette: Rust mit Ziel x86_64-unknown-uefi (rustup target add x86_64-unknown-uefi) ODER Ubuntu-Pakete
# rustc-1.97 cargo-1.97 rust-1.97-src (dann baut cargo core/alloc aus den Quellen mit).
set -euo pipefail
trap 'echo "build-kern: line $LINENO ended with $?: $BASH_COMMAND" >&2' ERR   # no silent end (CI 24.12.2026)
# private scratch directory per run: fixed names under /tmp break on a shared runner (another user's
# file) and could be pre-planted as links
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/ultar-kern.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
cd "$(dirname "$0")/../kernel/ultar-kern"
# every path below is the kernel's own target folder, whatever folder the caller set for the programs
unset CARGO_TARGET_DIR
# RUST_PAKET=0: rustup's toolchain although Ubuntu's package is there (tools/ci/reproduzierbar.sh)
[ "${RUST_PAKET:-1}" != 0 ] && [ -d /usr/lib/rust-1.97/bin ] && export PATH=/usr/lib/rust-1.97/bin:$PATH
export RUSTC_BOOTSTRAP=1
# through the fixed build path (reproducible, scripts/baupfad.sh)
source ../../scripts/baupfad.sh
# KERN_FEATURES=startplatte: the kernel carries the block driver (kernel/ultar-kern/src/proc/carried.rs) - a
# static program, built first; ULTAR_BLOCKTREIBER names it (default: built here into STARTPLATTE_TARGET)
case " ${KERN_FEATURES:-} " in *startplatte*)
  if [ -z "${ULTAR_BLOCKTREIBER:-}" ]; then
    ST=$(mkdir -p "${STARTPLATTE_TARGET:-../../target/startplatte}" && cd "${STARTPLATTE_TARGET:-../../target/startplatte}" && pwd)
    ( cd ../.. && RUSTC_BOOTSTRAP= RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-blocktreiber \
        --target x86_64-unknown-linux-gnu --target-dir "$ST" )
    export ULTAR_BLOCKTREIBER="$ST/x86_64-unknown-linux-gnu/release/ultar-blocktreiber"
  fi
  [ -s "$ULTAR_BLOCKTREIBER" ] || { echo "build-kern: $ULTAR_BLOCKTREIBER fehlt"; exit 1; } ;;
esac
# KERN_FEATURES=retpoline: every indirect branch through a return trampoline (OFFEN-PLAN 7.16); the cargo
# config's rustflags of the target are joined with this one, not replaced
RETPOLINE=()
case " ${KERN_FEATURES:-} " in *" retpoline "*) RETPOLINE=(--config 'target.x86_64-unknown-uefi.rustflags=["-Zretpoline"]') ;; esac
ZIEL=${KERN_TARGET:-target}
EFI=$ZIEL/x86_64-unknown-uefi/release/ultar-kern.efi
# The test image starts a kernel of its own, with the console of the kernel tests (cargo feature `konsole`); it is
# built first and kept under another name, so that $EFI is always the kernel without it.
TESTKERN=$ZIEL/konsole/ultar-kern.efi
if [ "${IMG:-0}" = 1 ] || [ "${RUN:-0}" = 1 ]; then [ "${KERN_KONSOLE:-}" = nur ] || KERN_KONSOLE=1; fi
[ -z "${KERN_TARGET:-}" ] || export CARGO_TARGET_DIR=$PWD/$ZIEL
if [ "${KERN_KONSOLE:-0}" != 0 ]; then
  baupfad_cargo kernel/ultar-kern build --locked --release --features "${KERN_FEATURES:+$KERN_FEATURES }konsole" "${RETPOLINE[@]}"
  mkdir -p "$ZIEL/konsole"
  cp --remove-destination "$EFI" "$TESTKERN"
  KONSOLE_TEST=1 bash ../../tools/release/check-kern-konsole.sh "$TESTKERN"
  if [ "$KERN_KONSOLE" = nur ]; then ls -la "$TESTKERN"; [ "${IMG:-0}" = 1 ] || exit 0; fi
fi
if [ "${KERN_KONSOLE:-0}" != nur ]; then
  baupfad_cargo kernel/ultar-kern build --locked --release ${KERN_FEATURES:+--features "$KERN_FEATURES"} "${RETPOLINE[@]}"
  ls -la "$EFI"
  # ohne das Labor-Feature ferntest gebaut (Kennung im Kern, OFFEN-PLAN 7.1b); die CI-Kernprüfung läuft hierüber
  bash ../../tools/release/check-kern-ferntest.sh "$EFI"
  # geprüfter Start (OFFEN-PLAN 7.3a): Release-Kern ohne verity-labor; ein bestellter Laborkern wird als solcher gemeldet
  case " ${KERN_FEATURES:-} " in *verity-labor*) VERITY_LABOR=1 ;; *) VERITY_LABOR=0 ;; esac
  VERITY_LABOR=$VERITY_LABOR bash ../../tools/release/check-kern-verity.sh "$EFI"
  # ohne die Konsole der Kernprüfungen (OFFEN-PLAN 3.7c)
  bash ../../tools/release/check-kern-konsole.sh "$EFI"
  # kein GPL-Code im Kern (DisplayLink-Treiber); ein bestellter Laborkern wird als solcher gemeldet
  case " ${KERN_FEATURES:-} " in *displaylink*) DISPLAYLINK_LABOR=1 ;; *) DISPLAYLINK_LABOR=0 ;; esac
  DISPLAYLINK_LABOR=$DISPLAYLINK_LABOR bash ../../tools/release/check-kern-gpl.sh "$EFI"
fi
OUT=../../out; mkdir -p "$OUT"
# KERN_ESP: another name for the test image (a kernel built with other features beside the usual one)
ESP="$OUT/${KERN_ESP:-ultar-kern-esp.img}"
if [ "${IMG:-0}" = 1 ] || [ "${RUN:-0}" = 1 ]; then
  # 128 MiB: the gates copy their own programs into a copy of this image (driver processes, pcmtest, devd);
  # with the compositor and busybox of the CI the former 64 MiB ran full ("Disk full", 17.12.2026)
  rm -f "$ESP"; truncate -s 128M "$ESP"
  # mtools: file times from SOURCE_DATE_EPOCH, stored as local time – in UTC
  export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || date +%s)} TZ=UTC
  mkfs.vfat --invariant -F 32 -n ULTAR-KERN "$ESP" >/dev/null
  mmd -i "$ESP" ::/EFI ::/EFI/BOOT
  mcopy -i "$ESP" "$TESTKERN" ::/EFI/BOOT/BOOTX64.EFI
  # Testprogramme für Ring 3 (statisch) und – falls vorhanden – Ubuntus busybox-static unverändert
  mmd -i "$ESP" ::/bin
  # -B: the test programs are rebuilt every time (checked-in binaries can be older than their sources while a
  # checkout gives both the same time stamp)
  ( cd user && make -s -B ) && for p in user/hallo user/hallo-glibc user/kerntest user/ereignis user/fadentest user/blocktest user/lauscher user/zelltest user/grenztest user/ausbruch user/rechtetest user/geraetetest user/weckertest user/spawntest user/marktest user/ext4test user/grossdatei user/mehrkern user/schlaftest user/fenstertest user/installtest user/bttest user/ausschalttest user/nettest user/avxtest user/schutztest user/crypttest user/growtest user/zellnetz user/zellbind user/fremdtest user/winetest user/vorlader user/fdtest user/weckziel user/filtertest user/zuteiltest user/sysfuzz user/stapeltest user/aslrtest user/pcitest user/netzproz user/usbproz user/tonproz user/plattenproz user/eigentmp user/ersatzbild user/dauerlast user/sitzungstest user/wechseltest user/ip6test user/tuntest user/kartentest user/forktest user/abbildtest user/messtest user/platztest user/halttest user/spitzentest user/fifotest; do mcopy -i "$ESP" "$p" ::/bin/; done
  # Compositor + its test client (static builds, docs/archiv/integration/ultar-compositor.md), if built
  for p in ultar-compositor ultar-compositor-testclient; do
    b="${COMPOSITOR_BIN:-../../target/x86_64-unknown-linux-gnu/release}/$p"; [ -x "$b" ] && mcopy -i "$ESP" "$b" ::/bin/
  done
  BB=$(bash ../../scripts/static-busybox.sh)   # /bin/busybox, or busybox-static on newer Ubuntu
  if [ -n "$BB" ]; then
    mcopy -i "$ESP" "$BB" ::/bin/busybox
    "$BB" --list > "$SCRATCH/applets" && mcopy -i "$ESP" "$SCRATCH/applets" ::/bin/.applets
  fi
  printf 'Willkommen auf dem Ultar-Kern.\nDiese Datei liegt auf der FAT-Startpartition.\n' > "$SCRATCH/liesmich.txt"
  mcopy -i "$ESP" "$SCRATCH/liesmich.txt" ::/liesmich.txt
  ls -la "$ESP"
fi
if [ "${RUN:-0}" = 1 ]; then
  CODE=/usr/share/OVMF/OVMF_CODE_4M.fd; cp /usr/share/OVMF/OVMF_VARS_4M.fd "$SCRATCH/vars.fd"
  exec qemu-system-x86_64 -machine q35 -m 1024 -smp 4 -cpu max -drive if=pflash,format=raw,readonly=on,file=$CODE \
    -drive if=pflash,format=raw,file="$SCRATCH/vars.fd" -drive file="$ESP",if=none,id=b,format=raw \
    -device virtio-blk-pci,drive=b -netdev user,id=n -device virtio-net-pci,netdev=n -serial stdio
fi
