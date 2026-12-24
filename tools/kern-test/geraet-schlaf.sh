#!/bin/sh
# What the light sleep of background apps saves (OFFEN-PLAN 3.2 f): power, wake-ups and processor time of the
# installed device with the same apps awake and asleep. Decides `[sleep] enabled` in rootfs/etc/ultar/launcher.toml.
# Run as root in a shell of the device (developer access), somebody signed in, nobody typing, no film playing.
#   sh geraet-schlaf.sh [seconds of a part, 120] [app ...]
# It starts apps with `ulaunch`, measures four parts – awake, asleep, awake, asleep, so a drift of the device
# shows –, ends the apps it started and changes nothing else; about 4 × the seconds and one minute. "Asleep" is what
# the launcher does (`cgroup.freeze` of the app's group), done here by hand because it is off as shipped.
# A line per part, the comparison, and at the end "GERAET-SCHLAF: FERTIG" (or "ABBRUCH" and why).
# Power comes from /proc/ultar/energie (Meteor, Arrow and Lunar Lake); elsewhere only wake-ups and time are compared.
T="${1:-120}"; [ $# -gt 0 ] && shift
APPS="${*:-files media browser images editor tasks}"
W="${WURZEL:-}"                                      # tests: a directory with stand-ins for the files below
Z=$W/proc/ultar/zeitplan E=$W/proc/ultar/energie A=$W/sys/fs/cgroup/apps
WARTE="${RUHE:-30}"
ende() { echo "GERAET-SCHLAF: ABBRUCH - $1"; exit 1; }
case "$T" in "" | *[!0-9]* | 0) ende "Sekunden je Abschnitt: eine Zahl" ;; esac
[ -r "$Z" ] && [ -d "$A" ] || ende "kein Ultar-Kern oder ohne Rechte"

wort() { awk -v k="$2" '{ for (i = 1; i < NF; i++) if ($i == k) { print $(i + 1); exit } }' "$1" 2> /dev/null; }
gruppen() { for a in $APPS; do [ -f "$A/$a/ui/cgroup.freeze" ] && echo "$A/$a/ui"; done; }
schalte() { for g in $(gruppen); do echo "$1" > "$g/cgroup.freeze"; done; }
aufraeumen() {
  schalte 0
  for a in $GESTARTET; do ulaunch stop "$a" > /dev/null 2>&1; done
}

GESTARTET=""
trap aufraeumen EXIT
trap 'exit 1' INT TERM HUP
for a in $APPS; do
  [ -f "$A/$a/ui/cgroup.freeze" ] && continue        # runs already: stays as it is
  ulaunch start "$a" > /dev/null 2>&1 && GESTARTET="$GESTARTET $a"
done
sleep "$WARTE"
n=$(gruppen | grep -c .)
[ "$n" -gt 0 ] || ende "keine App laeuft und keine liess sich starten ($APPS) - ist jemand angemeldet?"
echo "Kern $(uname -r), $n Apps:$(gruppen | sed "s|$A/||; s|/ui||" | tr '\n' ' ' | sed 's/^/ /')- je Abschnitt $T s"
[ "$(wort "$E" paket_mj)" ] || echo "   Stromaufnahme hier nicht messbar: nur Weckungen und Rechenzeit"

# energy (mJ), halts of all cores (each ends with a wake-up), time in them (ms), processor time of the apps (us), clock (ms)
zaehler() {
  echo "$(wort "$E" paket_mj) $(wort "$Z" schlaf) $(wort "$Z" schlaf_ms) $(wort "$A/cpu.stat" usage_usec) $(wort "$Z" laufzeit_ms)" |
    awk 'NF == 4 { $0 = "- " $0 } { print }'
}
neu=$(wort "$E" beginnt_neu_bei_mj)
abschnitt() { # <name> <freeze>
  schalte "$2"; sleep "${EINSCHWINGEN:-5}"
  vor=$(zaehler); sleep "$T"; nach=$(zaehler)
  for g in $(gruppen); do
    [ "$2" = 0 ] || grep -q '^frozen 1' "$g/cgroup.events" || echo "?? $g schlaeft nicht"
  done
  echo "$vor $nach" | awk -v name="$1" -v neu="${neu:-0}" '{
    ms = $10 - $5; if (ms <= 0) ms = 1
    mj = $6 - $1; if (mj < 0) mj += neu
    mw = ($1 == "-") ? "-" : sprintf("%d", mj * 1000 / ms)
    printf "%s %s %d %d %.1f\n", name, mw, ($7 - $2) * 1000 / ms, ($8 - $3) / ms, ($9 - $4) / ms / 10
  }'
}
{ abschnitt wach 0; abschnitt schlaf 1; abschnitt wach 0; abschnitt schlaf 1; } | awk '
  /^\?\?/ { print; next }
  { printf "   %-6s  %7s mW  %6d Weckungen je s  %3d Kerne im Mittel in Ruhe  %6.1f %% Rechenzeit der Apps\n", $1, $2, $3, $4, $5
    k[$1]++; if ($2 == "-") ohne = 1; mw[$1] += $2; w[$1] += $3; r[$1] += $5 }
  END {
    if (!k["wach"] || !k["schlaf"]) exit
    a = mw["wach"] / k["wach"]; b = mw["schlaf"] / k["schlaf"]
    if (!ohne) printf "Ersparnis: %d mW von %d mW (%.1f %%)\n", a - b, a, a ? (a - b) * 100 / a : 0
    printf "Weckungen: %d je s wach, %d je s im Schlaf; Rechenzeit der Apps %.1f %% und %.1f %%\n", w["wach"] / k["wach"], w["schlaf"] / k["schlaf"], r["wach"] / k["wach"], r["schlaf"] / k["schlaf"]
    if (r["schlaf"] / k["schlaf"] > 0.05) print "?? die Apps rechnen im Schlaf"
  }'
echo "GERAET-SCHLAF: FERTIG"
