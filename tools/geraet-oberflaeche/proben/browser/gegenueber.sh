#!/bin/sh
# gegenueber.sh art|adresse|sechs|tls|leer|stand: das Gerät im Heimnetz, gegen das browser.txt prüft. Läuft in Ultar als root.
# /data/ultar/entwickler-heim/heimgeraet nennt es: „<IP>:<Port>“ (heimgeraet.py auf einem anderen Rechner) oder „pruefgeraet“ (ESP32-S3 als
# Zugangspunkt, tools/bios-fern/pruefgeraet). Ohne die Datei ist es heimgeraet.py auf dem Rechner, auf dem die Probe-VM läuft.
# sechs: seine öffentliche IPv6-Adresse (in der Probe-VM ist es immer die zwei im Netz der VM).
# leer, stand: was seit „leer“ dort ankam. Das Prüfgerät fragt der Ablauf danach über seine serielle Leitung (esp WLAN SEITEN).
H=$(cat /data/ultar/entwickler-heim/heimgeraet 2>/dev/null || echo 10.0.2.2:8181)
case $H:$1 in
  pruefgeraet:art) echo pruefgeraet ;;
  *:art) echo rechner ;;
  pruefgeraet:adresse) echo 192.168.77.1 ;;
  pruefgeraet:*) echo "das Prüfgerät kann kein $1"; exit 1 ;;
  *:adresse) echo "$H" ;;
  10.0.2.2:*:sechs) sed -n 's/^address=\(2[0-9a-f]*:[0-9a-f]*:[0-9a-f]*:[0-9a-f]*\):.*/[\1::2]:'"${H##*:}"'/p' /sys/class/net/eth*/ultar_ipv6 | head -1 ;;
  *:sechs) busybox wget -T 5 -q -O - "http://$H/sechs" ;;
  *:tls) echo "${H%:*}:$((${H##*:} + 1))" ;;
  *:leer | *:stand) busybox wget -T 5 -q -O - "http://$H/$1" ;;
  *) echo "Aufruf: art|adresse|sechs|tls|leer|stand"; exit 2 ;;
esac
