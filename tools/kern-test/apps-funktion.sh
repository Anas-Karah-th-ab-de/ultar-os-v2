#!/usr/bin/env bash
# The everyday system apps used as a person uses them, on the Ultar kernel in QEMU (tools/kern-test/apps-funktion.py;
# apps-e2e.sh shows only that each starts with a window). The same image, services, manifests and launcher as there,
# plus the settings and the task service and a data disk of its own (ext4), so that a restart and a full partition
# can be tried. Verdict line: "APPS-FUNKTION: ALLES OK" (one line "FUNKTION <part> <app>: OK …" per app).
# EDITION=phone: with the phone's small office apps doc and sheet (for PARTS=zweites).
# IMG, APPS_BIN, APPS_ONLY, SHOTS as in apps-e2e.sh (APPS_BIN also holds ultar-settingsd, ultar-taskd and
# examples/appsprobe, for the parts "laden" and "dienste" also ultar-authd, ultar-sysdialog,
# ultar-volumed, ultar-calld, ultar-sessiond, ultar-audiod, ultar-camerad, ultar-reader, upkg-keygen, upkg-sign, examples/catalog-sign, examples/modemdoppel and examples/huelldoppel); PARTS: which parts (see apps-funktion.py).
# PARTS=huelle: the desktop shell itself (apps_huelle.py): the clipboard's history, the window menu, a second display.
# PARTS=umzug: only the last step of the part "ton", music that moves to another card while it plays.
# PARTS=fern: the app “Remote view” with a second machine (apps_fern.py; APPS_BIN also holds ultar-mesh and ultar-screend).
# PARTS=fremd (never by itself: it needs the Linux area): apps from other systems through Files, the system dialog and
# Settings, with the real service (APPS_BIN also holds ultar-foreign and ultar-wayland). AREA=<out dir of
# make-linux-runtime.sh with TEST_PACKAGE=mousepad> (default out/foreign-linux, built when it is not there), or
# AREA_TAR=<dir> with it as linux.tar and mousepad.deb (vorbau.sh fremdbereich).
set -euo pipefail
cd "$(dirname "$0")/../.."
PARTS="${PARTS:-funktion auswahl zweites kaputt voll absturz speicher neustart laden dienste ton kamera rechte}"
part() { case " $PARTS " in *" $1 "*) return 0 ;; esac; return 1; }
source tools/vm/system-apps.sh
system_apps "${LANG_CODE:-en}" "${EDITION:-desktop}"  # what the screen says is read with tesseract
if [ "$PARTS" = fremd ]; then SYSTEM_APPS=$(tr '|' '\n' <<<"$SYSTEM_APPS" | grep -E '^(settings|files|terminal):' | paste -sd '|'); fi
IFS='|' read -r -a app_list <<<"$SYSTEM_APPS"
programs=""
for entry in "${app_list[@]}"; do rest=${entry#*:}; programs="$programs ${rest%%:*}"; done
SERVICES="ultar-init ultar-busd ultar-logd ultar-devd-seat ultar-compositor ultar-launcher ultar-settingsd ultar-taskd \
  ultar-authd ultar-sysdialog ultar-volumed ultar-calld ultar-sessiond ultar-audiod ultar-camerad ultar-reader"
MORE=""; [[ "$programs" != *ultar-store* ]] || MORE="--features ultar-store/gui"
if part huelle; then SERVICES="$SERVICES ultar-desktop ultar-notifyd" MORE="$MORE -p ultar-notifyd"; fi
if part fern; then SERVICES="$SERVICES ultar-mesh ultar-screend" MORE="$MORE -p ultar-mesh -p ultar-screend"; fi
if part fremd; then SERVICES="$SERVICES ultar-foreign ultar-wayland" MORE="$MORE -p ultar-foreign -p ultar-wayland"; fi
IMG="${IMG:-}"
if [ -z "$IMG" ]; then env -u CARGO_TARGET_DIR IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
if [ -z "${APPS_BIN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release --target x86_64-unknown-linux-gnu \
    -p ultar-init -p ultar-busd -p ultar-logd -p ultar-devd -p ultar-compositor -p ultar-launcher -p ultar-settingsd \
    -p ultar-taskd -p ultar-auth -p ultar-desktop -p ultar-pkg -p ultar-volumed -p ultar-call -p ultar-sessiond \
    -p ultar-audiod -p ultar-camerad -p ultar-reader $(for p in $programs; do printf -- '-p %s ' "$p"; done) $MORE --bins
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release --target x86_64-unknown-linux-gnu \
    -p ultar-launcher -p ultar-catalog -p phone-e2e -p ultar-shell-host --example appstest --example appsprobe \
    --example catalog-sign --example modemdoppel --example huelldoppel
  part fremd && RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release \
    --target x86_64-unknown-linux-gnu -p ultar-foreign --example foreigninstall
  APPS_BIN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release"
fi
WORK=$(mktemp -d); trap 'rm -rf "${WORK:?}"' EXIT
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p "$WORK/apptest/daten" "$WORK/apptest/probe" "$WORK/bin"
SITE_PORT=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
export SITE_PORT APPS_DIR="$WORK/apptest"
for entry in "${app_list[@]}"; do
  id=${entry%%:*}; rest=${entry#*:}; prog=${rest%%:*}; args=${rest#*:}
  system_app_manifest "$id" "$prog" "$args" "$VERSION" /bin >"$WORK/apptest/$id.toml"
  echo "$id" >>"$WORK/apptest/apps.txt"
  # the same manifest with the probe as its program (part "rechte")
  sed -e 's|^exec = .*|exec = "/bin/appsprobe"|' -e "s|^args = .*|args = [\"--probe-net\", \"11.7.7.2:$SITE_PORT\"]|" \
    "$WORK/apptest/$id.toml" >"$WORK/apptest/probe/$id.toml"
  cp "$APPS_BIN/$prog" "$WORK/bin/"
done
cp "$WORK/apptest/apps.txt" "$WORK/apptest/probe/"
# (SYSTEM_APP_HELPERS: what an app starts beside itself, in its own cell; only what the image has too)
# (huelldoppel: the stand-in for the shell, it hands out the sign for the windows the driver opens)
for b in $SERVICES $SYSTEM_APP_HELPERS examples/appstest examples/appsprobe examples/modemdoppel examples/huelldoppel; do
  cp "$APPS_BIN/$b" "$WORK/bin/"
done
strip "$WORK"/bin/* 2>/dev/null || true
# the Store's part: sticks with signed catalogues, the publisher's key where the Store looks for it
if [ "$PARTS" != fremd ]; then
  bash tools/kern-test/laden-sticks.sh "$APPS_BIN" "$WORK/bin/ultar-manual" "$WORK/sticks"
  mkdir -p "$WORK/apptest/laden" "$WORK/etc/ultar/trusted-keys"
  cp tools/kern-test/geraet-store.sh "$WORK/apptest/"
  cp "$WORK/sticks/probe.ed25519" "$WORK/apptest/laden/"
  cp "$WORK/sticks/probe.ed25519" "$WORK/etc/ultar/trusted-keys/"
fi
# what may reach the machine from outside: as shipped (without the file nothing may, and the devices of the mesh stay unseen)
install -D -m 0644 rootfs/etc/ultar/firewall "$WORK/etc/ultar/firewall"
python3 tools/kern-test/apps-funktion-daten.py "$WORK/apptest/daten"
cp apps/ultar-pdf/tests/fixtures/plain3.pdf "$WORK/apptest/daten/documents/"
cp apps/ultar-files/tests/data/rar/ppmd.rar "$WORK/apptest/daten/downloads/alt.rar"
python3 tools/kern-test/rar_satz.py "$WORK/apptest/daten/downloads" >/dev/null
python3 tools/kern-test/rar_gross.py "$WORK/apptest/daten/downloads/gross.rar" 256 >/dev/null
python3 tools/kern-test/rar_gross.py "$WORK/apptest/daten/downloads/mega.rar" 512 8 >/dev/null
if part fremd; then
  AREA="${AREA:-out/foreign-linux}"
  if [ -z "${AREA_TAR:-}" ] && { [ ! -f "$AREA/linux/etc/ultar-runtime" ] || [ ! -f "$AREA/mousepad.deb" ]; } \
    && [ "${WINDOWS:-0}" = 0 ]; then
    root=(); [ "$(id -u)" = 0 ] || root=(sudo -n)
    "${root[@]}" env TEST_PACKAGE=mousepad tools/foreign/make-linux-runtime.sh "$AREA"
  fi
  [ ! -f "${AREA_TAR:-$AREA}/mousepad.deb" ] || cp "${AREA_TAR:-$AREA}/mousepad.deb" "$WORK/apptest/daten/downloads/"
  # WINDOWS=1 (step "dialog-windows"): Wine's own editor out of an area with the component "windows", so that nothing is
  # loaded; FREMD_MEHR=<files>: packages for other steps APPS_ONLY names (dialog-android)
  if [ "${WINDOWS:-0}" = 1 ]; then
    exe=usr/lib/x86_64-linux-gnu/wine/x86_64-windows/notepad.exe
    if [ -n "${AREA_TAR:-}" ]; then tar -xOf "$AREA_TAR/linux.tar" "linux/$exe"; else cat "$AREA/linux/$exe"; fi \
      >"$WORK/apptest/daten/downloads/notepad.exe" || { echo "FAIL  the area has no Wine (COMPONENTS=windows)"; exit 1; }
  fi
  for f in ${FREMD_MEHR:-}; do cp "$f" "$WORK/apptest/daten/downloads/"; done
  # a program that asks for a file with the toolkit's own dialog (step "dialog"): GTK 4 is in every area
  P="$WORK/dateidialog"; mkdir -p "$P/DEBIAN" "$P/usr/bin" "$P/usr/share/applications"
  gcc -O2 -Wall -Wextra -s -o "$P/usr/bin/dateidialog" tools/kern-test/dateidialog.c
  printf 'Package: dateidialog\nVersion: 1\nArchitecture: amd64\nMaintainer: Test <test@example.org>\nDescription: test\n' \
    >"$P/DEBIAN/control"
  printf '[Desktop Entry]\nType=Application\nName=File dialog\nExec=/usr/bin/dateidialog\n' \
    >"$P/usr/share/applications/dateidialog.desktop"
  dpkg-deb --root-owner-group --build "$P" "$WORK/apptest/daten/downloads/dateidialog.deb" >/dev/null; rm -rf "$P"
  cp tools/foreign/geraet-fremd.sh tools/foreign/geraet-einbau.sh "$APPS_BIN/examples/foreigninstall" "$WORK/apptest/"
  cp "$APPS_BIN/ulaunch" "$APPS_BIN/ulog" "$WORK/bin/"
  export FREMD_DISK="$WORK/fremd.img"
  bash tools/kern-test/foreign-platte.sh "$FREMD_DISK" fremd/data/foreign "$AREA"
fi
size=$(( $(du -sm "$WORK/bin" | cut -f1) + 256 ))
truncate -s "${size}M" "$WORK/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$WORK/esp.img" >/dev/null
mkdir -p "$WORK/content"; mcopy -s -n -i "$IMG" "::/*" "$WORK/content/"
mcopy -s -i "$WORK/esp.img" "$WORK/content"/* ::/
mcopy -o -i "$WORK/esp.img" "$WORK"/bin/* ::/bin/
mcopy -s -i "$WORK/esp.img" "$WORK/apptest" ::/
[ ! -d "$WORK/etc" ] || mcopy -s -o -i "$WORK/esp.img" "$WORK/etc" ::/
if part fremd; then
  # the bridge where the launcher's configuration has it
  mkdir -p "$WORK/usr/lib/ultar/foreign"; mv "$WORK/bin/ultar-wayland" "$WORK/usr/lib/ultar/foreign/"
  mcopy -s -o -i "$WORK/esp.img" "$WORK/usr" ::/
fi
# the speech output where the image has it (the kernel shows the folder at /pkg)
if part ton; then
  bash tools/sprachausgabe/baue-espeak.sh out/sprachausgabe
  mkdir -p "$WORK/pkg/usr/lib/ultar/pkg/espeak-ng"; cp -r out/sprachausgabe/bin "$WORK/pkg/usr/lib/ultar/pkg/espeak-ng/"
  mcopy -s -o -i "$WORK/esp.img" "$WORK/pkg/usr" ::/
fi
# the data disk: empty, small enough to be filled in a moment
truncate -s 512M "$WORK/data.ext4"
mke2fs -q -t ext4 -O ^metadata_csum,^uninit_bg -m 0 -E root_owner=0:0 "$WORK/data.ext4"
python3 tools/kern-test/gptimg.py "$WORK/disk.img" "ultar-data:linux:$WORK/data.ext4"
SHOTS="${SHOTS:-out/apps-funktion/bild}"; mkdir -p "$(dirname "$SHOTS")"
LOG="${LOG:-$WORK/lauf.log}"
# shellcheck disable=SC2086
# (all parts took 1500 s on a loaded computer up to "laden", 25.12.2026: what came after it was cut off without a word)
timeout "${LIMIT:=5400}" python3 tools/kern-test/apps-funktion.py "$WORK/esp.img" "$WORK/disk.img" "$SHOTS" $PARTS \
  2>&1 | tee "$LOG" || [ "${PIPESTATUS[0]}" != 124 ] || echo "FEHLER: nach $LIMIT s abgebrochen, die Teile danach liefen nicht"
if grep -aqiE "kernel panic|PANIK" "$SHOTS"-*.log; then echo "FAIL  APPS-FUNKTION (kernel panic)"; exit 1; fi
# (a Windows program that may not use the Internet: Wine looks for network cards, and `socket`, call 41, is refused as it must be)
refused() { grep -ah "\[filter\].*verweigert" "$SHOTS"-*.log | grep -av "/wine/wine: Aufruf 41 verweigert" || true; }
if [ -n "$(refused)" ]; then refused | head -5; echo "FAIL  APPS-FUNKTION (Systemaufruf verweigert)"; exit 1; fi
if grep -aq "^APPS-FUNKTION: ALLES OK" "$LOG"; then echo "ok    $(grep -a '^APPS-FUNKTION: ALLES OK' "$LOG")"
else echo "FAIL  APPS-FUNKTION"; exit 1; fi
