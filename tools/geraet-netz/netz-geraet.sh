#!/bin/sh
# Netz am Gerät prüfen (Laborkern, als root über ultar/pruefung.sh der Startpartition; Ausgabe dort). Nur busybox.
#   netz-geraet.sh lesen                 Zähler und Verbindungen (4.3b, 4.3c, 4.3l, 4.3m, 8.2a); ändert nichts, 40 s
#   netz-geraet.sh tempo <url> [karte]   Datei laden, MB/s und WLAN-Zähler davor und danach (4.3d, 8.3), je nach Datei
#   netz-geraet.sh ipv6                  IPv6 an, 20 s warten, Adressen, Ping zum Router, wieder aus (3.18), 40 s
#   netz-geraet.sh hotspot [s] [programm] eigenes WLAN „Ultar-Probe“ s Sekunden (60) in die Luft (4.3f); braucht das Programm
#                                        zugangspunkt (ultar-netd --example, statisch) neben dem Skript; Kabel bleibt unberührt
#   netz-geraet.sh sperre <server-ip>    VPN-Sperre ohne Tunnel 5 s an und wieder aus (8.5): in der Zeit geht nichts hinaus
#                                        als ins eigene Netz – nicht über eine SSH-Sitzung von weiter weg starten
# Jede Zeile „netz-geraet: …“ ist ein Ergebnis; am Ende steht „netz-geraet: FERTIG <teil>“.
set -u
S=/sys/class/net; F=/proc/ultar/firewall; V=/sys/kernel/ultar/vpn
sag() { echo "netz-geraet: $*"; }
karten() { ls $S | grep -v '^lo$'; }
wert() { sed -n "s/^$2=//p" "$S/$1/ultar_ipv4" 2>/dev/null | head -1; }

lesen() {
  for k in $(karten); do sag "$k treiber=$(cat $S/$k/ultar_driver) link=$(cat $S/$k/carrier) tempo=$(cat $S/$k/speed) $(tr '\n' ' ' < $S/$k/ultar_ipv4)"; done
  [ -f $S/wlan0/ultar_wifi ] && sag "wlan0 $(tr '\n' ' ' < $S/wlan0/ultar_wifi)"
  sed 's/^/netz-geraet: wlan /' /sys/kernel/ultar/wlan 2>/dev/null | tail -20
  for k in $(karten); do eval "a_$(echo "$k" | tr -c 'a-z0-9\n' _)=$(cat $S/$k/ultar_link_changes)"; done
  sleep 30
  for k in $(karten); do
    eval "vor=\$a_$(echo "$k" | tr -c 'a-z0-9\n' _)"; nach=$(cat $S/$k/ultar_link_changes)
    if [ "$vor" = "$nach" ]; then sag "$k link_changes ruhig ($nach) OK"; else sag "$k link_changes $vor -> $nach ohne Umstecken FEHLER"; fi
  done
}

tempo() {
  url=$1; k=${2:-}
  [ -n "$k" ] && sag "Karte $k Adresse $(wert "$k" address) Metrik $(wert "$k" metric)"
  sag "vorher $(tr '\n' ' ' < /sys/kernel/ultar/wlan | tail -c 600)"
  t0=$(cut -d. -f1 /proc/uptime); n=$(busybox wget -q -O - "$url" | wc -c); t1=$(cut -d. -f1 /proc/uptime)
  s=$((t1 - t0)); [ "$s" -gt 0 ] || s=1
  sag "$n Bytes in $s s = $((n / s / 1000)) kB/s"
  sag "nachher $(tr '\n' ' ' < /sys/kernel/ultar/wlan | tail -c 600)"
}

ipv6() {
  grep -q '^ipv6 an' $F && war=an || war=aus
  echo "ipv6 an" > $F; sleep 20
  for k in $(karten); do [ -f $S/$k/ultar_ipv6 ] && sed "s/^/netz-geraet: $k /" $S/$k/ultar_ipv6; done
  if grep -hq '^address=2.*preferred' $S/*/ultar_ipv6; then sag "oeffentliche Adresse OK"; else sag "keine oeffentliche Adresse (bietet der Router IPv6 an?)"; fi
  busybox wget -q -T 8 -O /dev/null "http://[2606:4700:4700::1111]/" && sag "Internet ueber IPv6 OK" || sag "Internet ueber IPv6: keine Antwort"
  [ $war = an ] || echo "ipv6 aus" > $F
  sag "wieder $war"
}

hotspot() {
  p=${2:-$(dirname "$0")/zugangspunkt}; [ -x "$p" ] || { sag "hotspot: $p fehlt FEHLER"; return 1; }
  sag "vorher $(grep -h '^state' /sys/kernel/ultar/wlan)"
  "$p" wlan0 "${1:-60}" | sed 's/^/netz-geraet: /'
  sag "nachher $(grep -h '^state' /sys/kernel/ultar/wlan)"
}

sperre() {
  vor=$(head -1 $V); echo "nur $1 51820" > $V; sag "Stand $(head -1 $V)"
  busybox wget -q -T 3 -O /dev/null http://1.1.1.1/ && sag "Internet trotz Sperre FEHLER" || sag "Internet gesperrt OK"
  sleep 2; sag "$(tail -1 $V)"
  echo "$vor" > $V; sag "Stand wieder $(head -1 $V)"
}

case "${1:-}" in
  lesen | ipv6) "$1" ;;
  tempo) [ $# -ge 2 ] || exit 2; tempo "$2" "${3:-}" ;;
  sperre) [ $# = 2 ] || exit 2; sperre "$2" ;;
  hotspot) hotspot "${2:-60}" "${3:-}" ;;
  *) sed -n '2,12p' "$0"; exit 2 ;;
esac
sag "FERTIG $1"
