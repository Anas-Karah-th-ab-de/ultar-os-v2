#!/bin/sh
# Netz am Gerät prüfen (Laborkern, als root über ultar/pruefung.sh der Startpartition; Ausgabe dort). Nur busybox.
#   netz-geraet.sh lesen                 Zähler und Verbindungen (4.3b, 4.3c, 4.3l, 4.3m, 8.2a); ändert nichts, 40 s
#   netz-geraet.sh tempo <url> [karte]   Datei laden, MB/s und WLAN-Zähler davor und danach (4.3d, 8.3), je nach Datei
#   netz-geraet.sh ipv6                  IPv6 an, 20 s warten, Adressen, Ping zum Router, wieder aus (3.18), 40 s
#   netz-geraet.sh hotspot [s] [programm] eigenes WLAN „Ultar-Probe“ s Sekunden (60) in die Luft (4.3f); braucht das Programm
#                                        zugangspunkt (ultar-netd --example, statisch) neben dem Skript; Kabel bleibt unberührt
#   netz-geraet.sh land                  Regeln des Landes (4.3e): Schalter an, Suche, was die Firmware nennt, Schalter zurück; 25 s
#   netz-geraet.sh sparen [ip]           Stromsparen (4.3e), nur mit WLAN-Verbindung: Antwortzeiten wach und schlafend zum Router
#                                        (oder zu <ip>), Schalter zurück; rund 60 s
#   netz-geraet.sh beitritte <name> [n]  n-mal (48) in dasselbe WLAN, jedes Mal neu und bis zur Adresse (4.3b); Kennwort in WLAN_KENNWORT,
#                                        Programm wlan-beitreten neben dem Skript; rund 5 min
#   netz-geraet.sh woher kabel|wlan      http://example.com laden, bis die Seite über dieses Netz kommt (höchstens 2 min); wlan heißt: Das
#                                        selbst gebaute Prüfgerät ist der Zugangspunkt und antwortet für jeden Namen selbst (8.2b)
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

# über die Einstellung, nicht am Kern vorbei: der Netzdienst stellt dort jederzeit wieder her, was die Einstellung sagt
ipv6() {
  war=$(an network.ipv6); sag "Schalter an: $(schalter set network.ipv6 true)"; sleep 20
  for k in $(karten); do [ -f $S/$k/ultar_ipv6 ] && sed "s/^/netz-geraet: $k /" $S/$k/ultar_ipv6; done
  if grep -hq '^state=on' $S/*/ultar_ipv6; then sag "IPv6 eingeschaltet OK"; else sag "keine Karte schaltete IPv6 ein FEHLER"; fi
  if grep -hq '^address=2.*preferred' $S/*/ultar_ipv6; then sag "oeffentliche Adresse OK"; else sag "keine oeffentliche Adresse (bietet der Router IPv6 an?)"; fi
  busybox wget -q -T 8 -O /dev/null "http://[2606:4700:4700::1111]/" && sag "Internet ueber IPv6 OK" || sag "Internet ueber IPv6: keine Antwort"
  schalter set network.ipv6 "$war" > /dev/null; sleep 2; sag "Schalter wieder $(an network.ipv6)"
}

hotspot() {
  p=${2:-$(dirname "$0")/zugangspunkt}; [ -x "$p" ] || { sag "hotspot: $p fehlt FEHLER"; return 1; }
  sag "vorher $(grep -h '^state' /sys/kernel/ultar/wlan)"
  # (Zeile für Zeile: sed gibt in eine Datei erst am Ende aus, die Bedienung liest aber mit)
  "$p" wlan0 "${1:-60}" | while IFS= read -r z; do sag "$z"; done
  sag "nachher $(grep -h '^state' /sys/kernel/ultar/wlan)"
}

# Einstellung lesen und setzen (als root über den Verwaltersockel des Busses)
schalter() { usettings --socket "${ULTAR_BUS_SOCKET:-/run/ultar/bus/system.sock}" --lang en "$@" 2>&1 | tail -1; }
an() { case "$(schalter get "$1")" in *true*) echo true ;; *) echo false ;; esac; }
W=/sys/kernel/ultar/wlan

land() {
  war=$(an developer.wifi_country); sag "vorher Schalter $war; $(grep -c '^bss' $W) Netze"
  sag "Schalter an: $(schalter set developer.wifi_country true)"; sleep 3
  echo scan > $W; sleep 12
  grep -h '^country' $W | sed 's/^/netz-geraet: /'
  grep -h '^bss' $W | sed 's/^/netz-geraet: /' | head -20
  if grep -q '^country [A-Z0-9][A-Z0-9] ' $W; then sag "Regeln der Firmware OK"; else sag "Firmware nennt keine Regeln FEHLER"; fi
  schalter set developer.wifi_country "$war" > /dev/null; sleep 1
  grep -q '^country' $W && [ "$war" = false ] && sag "Schalter ging nicht zurück FEHLER"
  sag "Schalter wieder $(an developer.wifi_country)"
}

# die letzte Zeile des Verlaufs über die Energie der Karte
energie() { grep ' power: ' $W | tail -1; }
# zwanzig Fragen, je eine Sekunde Pause: so schläft die Karte dazwischen ein
frage() { busybox ping -c 20 -i 1 "$1" 2>&1 | grep -E 'packets|round-trip' | tr '\n' ' '; }

sparen() {
  grep -q '^state connected' $W || { sag "sparen: keine WLAN-Verbindung FEHLER"; return 1; }
  ziel=${1:-$(wert wlan0 gateway)}; war=$(an developer.wifi_power_save); sag "Ziel $ziel, Schalter $war"
  schalter set developer.wifi_power_save false > /dev/null; sleep 2; sag "wach: $(frage "$ziel")"
  sag "Schalter an: $(schalter set developer.wifi_power_save true)"; sleep 2; jetzt=$(energie); sag "schlafend: $(frage "$ziel")"
  case "$jetzt" in *"power: saving"*) sag "Firmware nahm das Schlafen an OK" ;; *) sag "zuletzt „$jetzt“ FEHLER" ;; esac
  schalter set developer.wifi_power_save "$war" > /dev/null; sleep 1
  sag "zuletzt „$(energie)“; Schalter wieder $(an developer.wifi_power_save)"
}

uhr() { cut -d. -f1 /proc/uptime; }
beitritte() {
  p=$(dirname "$0")/wlan-beitreten; [ -x "$p" ] || { sag "beitritte: $p fehlt FEHLER"; return 1; }
  gut=0; i=0; t0=$(uhr)
  while [ $i -lt "$2" ]; do
    i=$((i + 1)); t1=$(uhr)
    if o=$("$p" /run/ultar/bus/desktop.sock "$1" 2>&1); then gut=$((gut + 1)); else sag "Beitritt $i nach $(($(uhr) - t1)) s: $(echo "$o" | tail -1)"; fi
  done
  sag "$gut von $2 Beitritten gut, zusammen $(($(uhr) - t0)) s"
  if [ "$gut" = "$2" ]; then sag "Beitritte OK"; else sag "Beitritte FEHLER"; fi
}

woher() {
  i=0
  while [ $i -lt 20 ]; do
    case "$(busybox wget -q -T 5 -O - http://example.com/ 2>/dev/null)" in
      *"Selbst gebaut"*) w=wlan ;;
      *"Example Domain"*) w=kabel ;;
      *) w=nichts ;;
    esac
    [ $w = "$1" ] && { sag "Seite kam über $w OK"; return; }
    i=$((i + 1)); sleep 2
  done
  sag "Seite kam über $w, nicht über $1 FEHLER"
}

sperre() {
  vor=$(head -1 $V); echo "nur $1 51820" > $V; sag "Stand $(head -1 $V)"
  busybox wget -q -T 3 -O /dev/null http://1.1.1.1/ && sag "Internet trotz Sperre FEHLER" || sag "Internet gesperrt OK"
  sleep 2; sag "$(tail -1 $V)"
  echo "$vor" > $V; sag "Stand wieder $(head -1 $V)"
}

case "${1:-}" in
  lesen | ipv6 | land) "$1" ;;
  sparen) sparen "${2:-}" ;;
  tempo) [ $# -ge 2 ] || exit 2; tempo "$2" "${3:-}" ;;
  sperre) [ $# = 2 ] || exit 2; sperre "$2" ;;
  woher) [ $# = 2 ] || exit 2; woher "$2" ;;
  beitritte) [ $# -ge 2 ] || exit 2; beitritte "$2" "${3:-48}" ;;
  hotspot) hotspot "${2:-60}" "${3:-}" ;;
  *) sed -n '2,19p' "$0"; exit 2 ;;
esac
sag "FERTIG $1"
