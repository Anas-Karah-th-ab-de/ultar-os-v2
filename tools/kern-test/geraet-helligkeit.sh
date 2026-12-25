#!/bin/sh
# The brightness of the monitors on the installed device (OFFEN-PLAN 4.15): each screen is asked over DDC/CI, set to another
# value and back; it is seen for about a second. Run as root in a shell of the device (developer access), no hand needed;
# copy the static program over with scp first:
#   cargo build --release --target x86_64-unknown-linux-gnu -p ultar-hal-gfx --example helligkeit   (RUSTFLAGS="-C target-feature=+crt-static")
#   sh geraet-helligkeit.sh [path of the program, default ./helligkeit]
# Expected last line: GERAET-HELLIGKEIT: ALLES OK - or GERAET-HELLIGKEIT: KEINE (no monitor here has the control; many
# televisions and laptop panels). A monitor may have DDC/CI switched off in its own menu.
P="${1:-./helligkeit}"
[ -x "$P" ] && [ -r /proc/ultar/anzeige ] || { echo "kein Ultar-Kern oder $P fehlt"; exit 1; }
grep -E "^(anzeige|bildschirm-an)=" /proc/ultar/anzeige
gut=0 schlecht=0
for fb in /dev/fb0 /dev/fb1; do
  [ -c "$fb" ] || continue
  echo "-- $fb"; "$P" "$fb" pruefen; r=$?
  case $r in 0) gut=$((gut + 1)) ;; 2) ;; *) schlecht=$((schlecht + 1)) ;; esac
done
grep "^helligkeit" /proc/ultar/anzeige
if [ $schlecht != 0 ]; then echo "GERAET-HELLIGKEIT: FEHLER"; exit 1; fi
if [ $gut = 0 ]; then echo "GERAET-HELLIGKEIT: KEINE"; else echo "GERAET-HELLIGKEIT: ALLES OK"; fi
