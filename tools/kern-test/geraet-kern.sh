#!/bin/sh
# Measurements of the kernel on the installed device (OFFEN-PLAN 3.10, 3.11, 3.12, 3.27, 3.28, 7.35 f): run in a
# shell of the device itself (developer access, root), nothing attached, nobody typing. Reads counters only and
# writes nothing but a few files below /tmp; about 2 minutes. Copy it over with scp together with the static
# test programs named in PROBEN (from the test image: /bin/weckziel, /bin/eigentmp).
#   sh geraet-kern.sh [directory of the test programs]
# Each line: what was measured, the value, what is expected. "??" marks a value outside the expectation.
P="${1:-.}"
G=/proc/ultar/gruppen Z=/proc/ultar/zeitplan E=/proc/ultar/ext4
[ -r $G ] && [ -r $Z ] || { echo "kein Ultar-Kern (oder ohne Rechte)"; exit 1; }
feld() { sed -n "s/.*[ ^]\{0,1\}$2 \([0-9][0-9]*\).*/\1/p" "$1" | head -n 1; }
zeile() { # <name> <value> <most> <text>
  if [ -n "$2" ] && [ "$2" -le "$3" ]; then m="  "; else m="??"; fi
  printf '%s %-34s %8s  (erwartet: hoechstens %s; %s)\n' "$m" "$1" "${2:-fehlt}" "$3" "$4"
}
summe() { grep "^weckungen " $G | tr -c '0-9' ' ' | awk '{ s = 0; for (i = 1; i <= 6 && i <= NF; i++) s += $i; print s }'; }
echo "Kern: $(uname -r), $(grep -c ^processor /proc/cpuinfo) Kerne, laeuft $(cut -d. -f1 /proc/uptime) s"
# at rest for 60 s
i0=$(feld $Z weck_ipi) l0=$(feld $Z leitung_geweckt) d0=$(feld $Z geraet_geweckt) w0=$(summe) f0=$(feld $E fehlgriffe) p0=$(grep '^poll-geweckt' $G)
sleep 60
i1=$(feld $Z weck_ipi) l1=$(feld $Z leitung_geweckt) d1=$(feld $Z geraet_geweckt) w1=$(summe) f1=$(feld $E fehlgriffe)
zeile "3.11 Weck-IPI je s" $(((i1 - i0) / 60)) 500 "vor der Behebung 12000 bis 16000"
echo "   davon Leitung weckt anderen Kern: $((l1 - l0)), Geraet weckt: $((d1 - d0)) in 60 s"
zeile "3.10 Weckungen je s, alle Faeden" $(((w1 - w0) / 60)) 150 "mit der 8-ms-Frist kamen allein vom Compositor 120"
echo "   vorher $p0"; echo "   nach 60 s $(grep '^poll-geweckt' $G)"
zeile "3.10 nur durch Nachschau beendet" "$(sed -n 's/^weckungen .* nachschau [0-9]* [0-9]* \([0-9]*\)$/\1/p' $G)" 20 "Meldungen, die einer Quelle fehlten"
zeile "3.12 ext4-Fehlgriffe je min" $((f1 - f0)) 60 "der Rechner ruht"
# a path that was looked up is found in memory
stat /usr/bin/ultar-updated > /dev/null 2>&1
f0=$(feld $E fehlgriffe); n=0
while [ $n -lt 20 ]; do stat /usr/bin/ultar-updated > /dev/null 2>&1; n=$((n + 1)); done
f1=$(feld $E fehlgriffe)
zeile "3.12 Fehlgriffe bei 20 stat" $((f1 - f0)) 4 "vorher 33 Plattenzugriffe je stat"
zeile "3.28 Fehlfreigaben seit dem Start" "$(feld $G fehlfreigaben)" 0 "sonst die Zeile fehlfreigaben-orte aufheben"
echo "   $(grep '^freie-bloecke' $G)"; echo "   $(grep '^abgelehnt' $G)"
u=$(ps -o user 2> /dev/null | sort -u | grep -vc '^USER') # busybox and procps
[ "$u" -gt 1 ] && echo "   3.27 ps nennt $u Besitzer" || echo "?? 3.27 ps nennt nur einen Besitzer"
m=$(df /data 2> /dev/null | awk 'END { print $NF }')
[ "$m" = /data ] && echo "   3.27 df /data findet den eigenen Einhaengeort" || echo "?? 3.27 df /data nennt ${m:-nichts}"
[ -x "$P/eigentmp" ] && { "$P/eigentmp" --pruefen | tail -n 1; }
[ -x "$P/weckziel" ] && { "$P/weckziel" netz 48 300 | tail -n 1; "$P/weckziel" leerlauf 20 48 100 | tail -n 1; }
echo "GERAET-KERN: FERTIG"
