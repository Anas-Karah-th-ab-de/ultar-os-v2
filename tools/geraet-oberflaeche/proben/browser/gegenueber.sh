#!/bin/sh
# gegenueber.sh art|adresse|sechs|tls|leer|stand|da: das Gerät im Heimnetz, gegen das browser.txt prüft. Läuft in Ultar als root.
# /data/ultar/entwickler-heim/heimgeraet nennt es: „<IP>:<Port>“ (heimgeraet.py auf einem anderen Rechner) oder „pruefgeraet“ (ESP32-S3 als
# Zugangspunkt, tools/bios-fern/pruefgeraet). Ohne die Datei ist es heimgeraet.py auf dem Rechner, auf dem die Probe-VM läuft.
# sechs: seine öffentliche IPv6-Adresse (in der Probe-VM ist es immer die zwei im Netz der VM).
# leer, stand: was seit „leer“ dort ankam. Das Prüfgerät fragt der Ablauf danach über seine serielle Leitung (esp WLAN SEITEN).
# HEIM=tunnel: der Nachbar, den tuntest auf diesem Gerät hinter seiner Tunnelkarte spielt (geraet-ober.sh vorher); er schreibt jede
# Anfrage in sein Protokoll. „da“ sagt, ob er antwortet.
H=${HEIM:-$(cat /data/ultar/entwickler-heim/heimgeraet 2>/dev/null || echo 10.0.2.2:8181)}
N=/data/ultar/ober-probe/adresse.log; M=/data/ultar/ober-probe/adresse.leer
neue() { grep '^nachbar ' $N | tail -n +$(($(cat $M 2>/dev/null || echo 0) + 1)); }
case $H:$1 in
  tunnel:art) echo tunnel ;;
  tunnel:adresse | tunnel:sechs) echo '[2001:db8:77:9::2]:8181' ;;
  tunnel:da) [ "$(busybox wget -T 3 -q -O - 'http://[2001:db8:77:9::2]:8181/' | grep -c 'Selbst gebaut')" = 1 ] ;;
  tunnel:leer | tunnel:stand)
    [ "$1" = stand ] || grep -c '^nachbar ' $N > $M
    echo "$(neue | grep -c '^nachbar GET / ') Seiten, 0 verschlüsselt, $(neue | grep -c angriff) aus dem Internet" ;;
  tunnel:*) echo "der Nachbar im Tunnel kann kein $1"; exit 1 ;;
  pruefgeraet:art) echo pruefgeraet ;;
  *:art) echo rechner ;;
  pruefgeraet:adresse) echo 192.168.77.1 ;;
  pruefgeraet:*) echo "das Prüfgerät kann kein $1"; exit 1 ;;
  *:adresse) echo "$H" ;;
  10.0.2.2:*:sechs) sed -n 's/^address=\(2[0-9a-f]*:[0-9a-f]*:[0-9a-f]*:[0-9a-f]*\):.*/[\1::2]:'"${H##*:}"'/p' /sys/class/net/eth*/ultar_ipv6 | head -1 ;;
  *:sechs) busybox wget -T 5 -q -O - "http://$H/sechs" ;;
  *:tls) echo "${H%:*}:$((${H##*:} + 1))" ;;
  *:leer | *:stand) busybox wget -T 5 -q -O - "http://$H/$1" ;;
  *) echo "Aufruf: art|adresse|sechs|tls|leer|stand|da"; exit 2 ;;
esac
