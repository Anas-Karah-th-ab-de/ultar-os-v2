#!/bin/sh
# Großes Paket: Spitzenspeicher des App-Starters am Gerät (OFFEN-PLAN 2.4 a). Läuft in Ultar als root, nur busybox:
#   sh geraet-paket.sh [paket.uap]
# Ohne Angabe nimmt es das größte App-Paket des Abbilds (Ultar Office) und baut dieselbe Fassung über den laufenden Starter
# noch einmal ein: das Programm wird neu geschrieben, die Daten der App bleiben. Dauer unter 2 min, danach nichts übrig.
# Erwartet: „geraet-paket: … OK“ und „geraet-paket: FERTIG“; FEHLER, wenn der Einbau scheitert, die Gruppe an ihre Grenze
# stieß oder ihr Höchststand der Grenze auf 4 MiB nahe kommt (memory.max in etc/ultar/services/launcher.toml). Rund 53 MiB
# sind richtig, gleich wie groß das Paket ist: 10 der Starter, 32 das Stück einer Datei, das der Kern vor dem Schreiben hält.
sag() { echo "geraet-paket: $*"; }
G=${GRUPPE:-/sys/fs/cgroup/system/launcher}
P=${1:-$(ls -S /usr/lib/ultar/apps/*.uap 2>/dev/null | head -n 1)}
[ -r "$G/memory.peak" ] && [ -f "$P" ] || { sag "keine Gruppe $G oder kein Paket FEHLER"; exit 1; }
grenze=$(cat "$G/memory.max"); gross=$(($(wc -c < "$P") / 1024))
stoss() { sed -n 's/^max //p' "$G/memory.events"; }
vor=$(cat "$G/memory.peak"); s0=$(stoss); t0=$(cut -d. -f1 /proc/uptime)
sag "$P mit $gross KiB; Höchststand davor $((vor / 1024)) KiB von $((grenze / 1024)) KiB"
aus=$(ulaunch --lang en install "$P" 2>&1); rc=$?
t1=$(cut -d. -f1 /proc/uptime); nach=$(cat "$G/memory.peak"); s1=$(stoss)
if [ $rc = 0 ]; then sag "eingebaut in $((t1 - t0)) s ($aus) OK"; else sag "Einbau gescheitert ($aus) FEHLER"; fi
if [ "$s0" = "$s1" ] && [ "$nach" -le $((grenze - 4194304)) ]; then m=OK; else m=FEHLER; fi
sag "Höchststand danach $((nach / 1024)) KiB von $((grenze / 1024)) KiB, an die Grenze gestoßen: $((${s1:-0} - ${s0:-0})) mal $m"
sag FERTIG
[ "$m" = OK ] && [ $rc = 0 ]
