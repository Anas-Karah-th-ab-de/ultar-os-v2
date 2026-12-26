#!/bin/sh
# Helfer in den Einstellungen einrichten, wie es eine Person tut (OFFEN-PLAN 5.14b, dazu die Empfehlung 5.1a), ohne den Store-Schlüssel
# des Inhabers und ohne das Modell des Geräts anzufassen: Ein zweiter Modelldienst mit eigenem „Stick“, eigenem Schlüsselordner und
# eigenem Modellordner unter /data/ultar/modellprobe; der richtige ruht so lange. Läuft in Ultar als root, nur busybox:
#
#   sh geraet-modellprobe.sh paket [GiB]   der „Stick“ PROBE: ein Auszug (8 GiB) aus dem größten Modell des Geräts als Paket „Probe gross“,
#                                          dazu zwei Etiketten ohne Teile: „Probe klein“ passt, „Probe riesig“ braucht zu viel Speicher
#   (unterschreiben: Schritt `unterschreibe /data/ultar/modellprobe` von tools/geraet-oberflaeche/bedienen.py, Wegwerfschlüssel)
#   sh geraet-modellprobe.sh an            den Modelldienst anhalten, den der Probe starten (nach 30 min geht er von selbst)
#   sh geraet-modellprobe.sh nachher       das installierte Paket ist Byte für Byte der Auszug; die Modelle des Geräts sind unberührt
#   sh geraet-modellprobe.sh aus           Probe weg, der Modelldienst läuft wieder
#
# Die letzte Zeile ist „MODELLPROBE <befehl>: ALLES OK“ oder „MODELLPROBE <befehl>: FEHLER …“.
export ULTAR_BUS_SOCKET=/run/ultar/bus/system.sock
M=${MODELLE:-/data/ultar/models}; O=${PROBE:-/data/ultar/modellprobe}; W=${1:-}; G=1073741824; WER=859
ende() { echo "MODELLPROBE $W: $*"; case "$1" in ALLES) exit 0 ;; esac; exit 1; }
summe() { sha256sum | cut -d' ' -f1; }
gross() { ls -S "$M"/*.gguf "$M"/*/*.gguf 2>/dev/null | grep -v /mmproj | head -n 1; }
stand() { ls -lR "$M" | grep -v '^total'; }
laeuft() { [ -s "$O/pid" ] && kill -0 "$(cat "$O/pid")" 2>/dev/null; }

etikett() { # <kennung> <stufe> <MB> <name> <datei> <größe> <summe> <teile>
  printf 'format = "ultar-modelpack-v1"\nid = "%s"\ntier = "%s"\nversion = "1"\npart_size = %s\n\n[needs]\nram_mb = %s\n\n' "$1" "$2" $G "$3"
  # (nur der deutsche Name heißt „Probe“: steht er auf der Seite und im Dialog, gilt die Sprache der Person)
  printf '[name]\nar = "%s"\nen = "%s"\nde = "%s"\n\n[[file]]\nrole = "chat"\nname = "%s"\n' "Trial $2" "Trial $2" "$4" "$5"
  printf 'size = %s\nsha256 = "%s"\nlicence = "Apache-2.0"\nparts = [%s]\n' "$6" "$7" "$8"
}

paket() {
  d=$(gross); [ -n "$d" ] || ende "FEHLER kein Modell in $M"
  n=${1:-8}; hat=$(($(stat -c %s "$d") / G)); [ "$hat" -ge "$n" ] || n=$hat
  [ "$n" -ge 1 ] || ende "FEHLER $d ist kleiner als 1 GiB"
  frei=$(($(df -m "${O%/*}" | awk 'END {print $(NF-2)}') / 1024)); [ "$frei" -gt $((3 * n + 5)) ] || ende "FEHLER nur $frei GiB frei"
  s=$O/media/PROBE/ultar-models; rm -rf "$O"; mkdir -p "$s" "$O/models" || ende "FEHLER $O nicht angelegt"
  # (split kennt das Gerät nicht: ein head nach dem anderen liest an derselben Stelle weiter)
  i=0; while [ $i -lt "$n" ]; do head -c $G >"$s/teil-$i"; i=$((i + 1)); done <"$d"
  i=0; teile=
  while [ $i -lt "$n" ]; do
    f=$s/teil-$i; [ "$(stat -c %s "$f")" = $G ] || ende "FEHLER der Auszug ist unvollständig"
    h=$(summe <"$f"); mv "$f" "$s/$h"; teile="$teile${teile:+, }\"$h\""; i=$((i + 1))
  done
  ganz=$(for h in $(echo "$teile" | tr -d ',"'); do cat "$s/$h"; done | summe)
  nichts=$(echo Probe | summe)
  etikett probe-gross gross 4000 "Probe gross" probe-gross.gguf $((n * G)) "$ganz" "$teile" >"$s/probe-gross.modelpack.toml"
  etikett probe-klein klein 1000 "Probe klein" probe-klein.gguf 700000000 "$nichts" "\"$nichts\"" >"$s/probe-klein.modelpack.toml"
  etikett probe-riesig gross 900000 "Probe riesig" probe-riesig.gguf 700000000 "$nichts" "\"$nichts\"" >"$s/probe-riesig.modelpack.toml"
  chown -R $WER "$O/models" 2>/dev/null; chmod 755 "$O" "$O/models"; stand >"$O/vorher"
  echo "        Auszug: $n GiB aus $d"; ende ALLES OK
}

an() {
  [ -s "$O/keys/probe.ed25519" ] || ende "FEHLER nicht unterschrieben ($O/keys)"
  laeuft && ende ALLES OK
  # (der Dienst liest als eigener Benutzer; Schlüssel, die andere ändern dürfen, zählen nicht)
  chown -R 0 "$O/keys" "$O/media"; chmod -R go-w,a+rX "$O/keys" "$O/media"
  uinit stop modeld; sleep 2
  start-stop-daemon -S -b -m -p "$O/pid" -c $WER:$WER -x /usr/bin/ultar-modeld -- --bus /run/ultar/bus/modeld.sock --media "$O/media" \
    --trusted "$O/keys" --models "$O/models" --log-socket /run/ultar/log/modeld.sock
  sleep 3; laeuft || { uinit start modeld; ende "FEHLER der Modelldienst der Probe läuft nicht"; }
  cp "$0" "$O/skript"; p=$(cat "$O/pid")
  setsid sh -c "sleep 1800; grep -qx $p $O/pid && sh $O/skript aus" >/dev/null 2>&1 </dev/null &
  ende ALLES OK
}

nachher() {
  da=$O/models/llm/probe-gross.gguf; [ -f "$da" ] || da=$(find "$O/models" -name probe-gross.gguf | head -n 1)
  [ -n "$da" ] || ende "FEHLER probe-gross.gguf ist nicht installiert"
  soll=$(sed -n 's/^sha256 = "\(.*\)"/\1/p' "$O/media/PROBE/ultar-models/probe-gross.modelpack.toml")
  [ "$(summe <"$da")" = "$soll" ] || ende "FEHLER das installierte Paket ist nicht der Auszug"
  stand | cmp -s - "$O/vorher" || ende "FEHLER in $M hat sich etwas geändert"
  ls -l "$da" "$O/models/installed.toml"; ende ALLES OK
}

aus() {
  laeuft && { kill "$(cat "$O/pid")"; sleep 2; }
  rm -rf "$O"; [ -e "$O" ] && ende "FEHLER $O ist noch da"
  uinit start modeld >/dev/null 2>&1; sleep 2
  uinit --lang en status | awk '$1 == "modeld" && $2 == "running" {f = 1} END {exit !f}' || ende "FEHLER der Modelldienst läuft nicht"
  ende ALLES OK
}

case "$W" in
  paket) paket "${2:-}" ;;
  an | nachher | aus) "$W" ;;
  *) sed -n '6,14p' "$0"; exit 2 ;;
esac
