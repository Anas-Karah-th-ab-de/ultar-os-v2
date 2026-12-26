#!/bin/sh
# Store am Gerät (OFFEN-PLAN 2.6a, 2.6b, 2.13, 2.14): legt her, was die Klicks im Store brauchen, und räumt es wieder weg. Läuft
# in Ultar als root, nur busybox:
#   sh geraet-store.sh apps                  eingebaute Apps: Kennung, Fassung, Art
#   sh geraet-store.sh fassung <Kennung>     die App bekommt eine vorige Fassung 0.0.1: dasselbe Programm mit älterem Etikett,
#                                            abgelegt, wie der Starter sie nach einem Update ablegt (die App muss beendet sein)
#   sh geraet-store.sh offen <Kennung>       nach dem Zurückgehen im Store: das Update zählt wieder als neu (der Store hält es
#                                            sonst zurück) – für die Update-Mitteilung
#   sh geraet-store.sh voll [freie MiB]      belegt die Datenplatte bis auf so viel (Vorgabe 48) und legt einer ruhenden App
#                                            200 MiB Zwischenablage hin: das bietet der Store zum Freigeben an. Die Blöcke
#                                            gehören danach wirklich Dateien, geschrieben werden sie nicht (`fallocate`: Sekunden,
#                                            gleich wie groß die Platte ist). Kerne vor dem 26.12.2026 können das nicht: dort
#                                            schreibt es Nullen (850 GB am G1: 100 Minuten)
#   sh geraet-store.sh lage                  freier Platz, Zwischenablagen, aufgehobene Fassungen
#   sh geraet-store.sh leer                  Füllung und Zwischenablage weg (die Fassung nimmt der Store selbst)
# Jeder Aufruf endet mit „geraet-store: … OK“ oder „… FEHLER“. Nach „voll“ immer „leer“: ohne Platz kann kein Dienst schreiben.
D=${DATEN:-/data}; U=${ULTAR_DATEN:-$D/ultar}; L=$U/launcher; P=$U/programs; A=$U/appdata; F=$D/geraet-store-voll
sag() { echo "geraet-store: $*"; }
nein() { sag "$* FEHLER"; exit 1; }
[ -r "$L/apps.state" ] || nein "kein $L/apps.state (kein root, kein Ultar?)"
frei() { df -m "$D" | awk 'END {print $(NF-2)}'; }
apps() { awk '$1 == "app" && $5 == 1 {print $2, $6, $4}' "$L/apps.state"; }
ruht() { ! grep -qs "^Uid:[[:space:]]*$(stat -c %u "$A/$1")[[:space:]]" /proc/[0-9]*/status; }   # kein Programm ihrer Kennung läuft
lage() {
  echo "        frei: $(frei) MiB"
  for c in "$A"/*/.cache; do [ -d "$c" ] && echo "        Zwischenablage: $(basename "$(dirname "$c")") $(du -sm "$c" | cut -f1) MiB"; done
  for v in "$P"/.prev-*; do [ -f "$v/record" ] && echo "        aufgehoben: $(basename "$v" | cut -c7-) $(sed -n 2p "$v/record" | cut -d' ' -f1)"; done
}
case ${1:-} in
  apps) apps; sag "$(apps | wc -l) Apps OK" ;;
  fassung)
    id=${2:?Kennung (sh geraet-store.sh apps)}; z=$(awk -v i="$id" '$1 == "app" && $2 == i && $5 == 1' "$L/apps.state")
    [ -n "$z" ] || nein "$id ist nicht eingebaut"
    set -- $z; art=$4 jetzt=$6 wer=$9
    [ -d "$P/$id" ] || nein "$id hat kein eigenes Programm (Teil des Abbilds)"
    grep -q '^version' "$L/manifests/$id.toml" || nein "keine Fassung im Manifest von $id"
    N=$P/.prevnew-$id; rm -rf "$N"; mkdir -m 700 "$N" && cp -a "$P/$id" "$N/program" || nein "kopieren"
    sed 's/^version *=.*/version = "0.0.1"/' "$L/manifests/$id.toml" > "$N/manifest.toml"
    printf 'ultar-previous 1\n0.0.1 %s %s\n' "$art" "$wer" > "$N/record"
    chmod 600 "$N/record" "$N/manifest.toml"; chown "$(stat -c %u:%g "$P")" "$N" "$N/record" "$N/manifest.toml"
    rm -rf "$P/.prev-$id"; mv "$N" "$P/.prev-$id" || nein "ablegen"
    H=$L/history/$id; { echo "$(($(date +%s) - 86400)) installed 0.0.1"; cat "$H" 2>/dev/null; } > "$H.neu"
    chown "$(stat -c %u:%g "$L")" "$H.neu"; chmod 600 "$H.neu"; mv "$H.neu" "$H"
    sag "$id: eingebaut $jetzt, aufgehoben 0.0.1 OK" ;;
  offen)
    H=$L/history/${2:?Kennung}; tail -n 1 "$H" 2>/dev/null | grep -q " rolled-back " || nein "$2 ging zuletzt nicht zurück"
    sed '$d' "$H" > "$H.neu"; chown "$(stat -c %u:%g "$H")" "$H.neu"; chmod 600 "$H.neu"; mv "$H.neu" "$H"; sag "$2: Update wieder offen OK" ;;
  voll)
    # eine App, die ruht: Läuft etwas von ihr, auch nur ihr Dienst wie bei „Datensicherung“, gibt der Starter ihre Ablage nicht frei
    rest=${2:-48}; for id in $(apps | awk '$3 == "app.system" {print $1}') ""; do [ -n "$id" ] && [ -d "$A/$id" ] && ruht "$id" && break; done
    [ -n "$id" ] || nein "keine ruhende App mit eigenen Daten in $A"; c=$A/$id/.cache
    mkdir -p "$c" && dd if=/dev/zero of="$c/geraet-store" bs=1M count=200 2>/dev/null && chown -R "$(stat -c %u:%g "$A/$id")" "$c" || nein "Zwischenablage bei $id"
    mkdir -p "$F"; i=$(ls "$F" | wc -l)
    while n=$(($(frei) - rest)); [ "$n" -gt 0 ]; do
      [ "$n" -gt 16384 ] && n=16384; i=$((i + 1))
      fallocate -l $((n * 1048576)) "$F/$i" 2>/dev/null || dd if=/dev/zero of="$F/$i" bs=1M count="$n" 2>/dev/null || break
    done
    sync; lage; [ "$(frei)" -le $((rest + 16)) ] || nein "noch $(frei) MiB frei"
    sag "voll, Zwischenablage bei $id OK" ;;
  lage) lage; sag "Lage OK" ;;
  leer) rm -rf "$F"; rm -f "$A"/*/.cache/geraet-store; sync; lage; sag "leer OK" ;;
  *) sed -n '4,16p' "$0"; exit 2 ;;
esac
