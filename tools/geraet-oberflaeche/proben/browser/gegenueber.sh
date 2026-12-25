#!/bin/sh
# gegenueber.sh adresse|tls|leer|stand: das Gerät im Heimnetz, gegen das browser.txt prüft, und was seit „leer“ dort ankam. Läuft in Ultar als root.
# /data/ultar/entwickler-heim/heimgeraet nennt es: „<IP>:<Port>“ (heimgeraet.py auf einem anderen Rechner) oder „pruefgeraet“ (ESP32-S3 als
# Zugangspunkt, tools/bios-fern/pruefgeraet). Ohne die Datei ist es heimgeraet.py auf dem Rechner, auf dem die Probe-VM läuft.
# Das Prüfgerät schreibt auf jede Seite, die wievielte es ist („Seite 12“): Daraus folgt, wie viele andere abriefen; die eigenen Fragen sind
# abgezogen. Was mit POST kommt, zählt es so nicht, das kann nur heimgeraet.py.
H=$(cat /data/ultar/entwickler-heim/heimgeraet 2>/dev/null || echo 10.0.2.2:8181); Z=/tmp/gegenueber.zahl
hole() { busybox wget -T 5 -q -O - "http://$1"; }
nummer() { hole 192.168.77.1/ | sed -n 's/.*Seite \([0-9][0-9]*\)<.*/\1/p'; }
case $H:$1 in
  pruefgeraet:adresse) echo 192.168.77.1 ;;
  pruefgeraet:tls) echo "das Prüfgerät kann kein https"; exit 1 ;;
  pruefgeraet:leer) n=$(nummer); [ -n "$n" ] || { echo "das Prüfgerät antwortet nicht"; exit 1; }
    echo "$n" >$Z; echo "0 Seiten, 0 verschlüsselt, 0 aus dem Internet" ;;
  pruefgeraet:stand) n=$(nummer); [ -n "$n" ] || { echo "das Prüfgerät antwortet nicht"; exit 1; }
    m=$((n - $(cat $Z) - 1)); echo $((n - m)) >$Z; echo "$m Seiten, 0 verschlüsselt, $([ $m = 0 ] && echo 0 || echo '?') aus dem Internet" ;;
  *:adresse) echo "$H" ;;
  *:tls) echo "${H%:*}:$((${H##*:} + 1))" ;;
  *:leer | *:stand) hole "$H/$1" ;;
  *) echo "Aufruf: adresse|tls|leer|stand"; exit 2 ;;
esac
