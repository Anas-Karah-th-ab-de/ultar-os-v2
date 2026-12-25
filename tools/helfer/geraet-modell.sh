#!/bin/sh
# Prüft am Gerät, womit und wie schnell der Helfer rechnet (OFFEN-PLAN 3.17, 4.5b, 5.1c, 5.1d, 5.1f, 5.1g). Läuft in Ultar
# als root, nur busybox:
#
#   ssh root@<geraet> sh -s < tools/helfer/geraet-modell.sh
#
# Liest nur; einzige Wirkung sind zwei Fragen an den Modell-Dienst, falls er läuft (lädt das Modell, bis zu einigen
# Minuten): eine kurze und eine mit langem Text, deren Einlesen gemessen wird. Je Zeile OK, FEHLER oder UNGEPRUEFT mit Grund; am Ende die Zahl der Fehler (auch als Rückgabewert).
# WURZEL=<ordner>: statt des Geräts ein nachgebauter Baum (Probe des Skripts).
R=${WURZEL:-}; F=0
ok() { echo "OK          $*"; }
nein() { echo "FEHLER      $*"; F=$((F + 1)); }
offen() { echo "UNGEPRUEFT  $*"; }

if [ -x "$R/usr/bin/ultar-llm" ]; then ok "5.1c Programm: $("$R/usr/bin/ultar-llm" version 2>/dev/null </dev/null)"; else nein "5.1c /usr/bin/ultar-llm fehlt"; fi
if [ -f "$R/etc/ultar/services/llm.toml" ]; then ok "5.1c Dienstdatei llm.toml"; else nein "5.1c /etc/ultar/services/llm.toml fehlt"; fi

# /pkg zeigt genau einen Ordner (Kern, fs.rs `packages`): den des Abbilds, bei Entwicklerzugang zuerst /data/pkg
p=$(ls "$R/data/pkg" 2>/dev/null | tr '\n' ' '); a=$(ls "$R/usr/lib/ultar/pkg" 2>/dev/null | tr '\n' ' '); q=$(ls "$R/pkg" 2>/dev/null | tr '\n' ' ')
if [ -z "$q" ]; then nein "5.1f /pkg ist leer (Abbild: '$a', /data/pkg: '$p')"
elif [ "$q" = "$a" ]; then ok "5.1f /pkg zeigt die Pakete des Abbilds: $q"
elif [ "$q" = "$p" ]; then ok "5.1f /pkg zeigt /data/pkg: $q"
else nein "5.1f /pkg zeigt '$q', das Abbild hat '$a', /data/pkg '$p'"; fi

GPU=nein; AVX=nein
if [ -x "$R/usr/lib/ultar/llm-gpu/ultar-llm" ]; then
  if [ -e "$R/pkg/grafik-laufzeit/lib/libvulkan.so.1" ] && [ -e "$R/pkg/grafik-laufzeit/lib/ld-linux-x86-64.so.2" ]; then
    ok "5.1d Bau für die Grafikeinheit und grafik-laufzeit da"; GPU=ja
  else offen "5.1d Bau für die Grafikeinheit da, Paket grafik-laufzeit fehlt"; fi
else nein "5.1d /usr/lib/ultar/llm-gpu/ultar-llm fehlt im Abbild"; fi
if [ -x "$R/usr/lib/ultar/llm-avx2/ultar-llm" ]; then
  if "$R/usr/bin/ultar-llm" info 2>/dev/null </dev/null | grep -q avx2; then ok "3.17 AVX2-Bau da, Prozessor und Kern tragen AVX2"; AVX=ja
  else ok "3.17 AVX2-Bau da; dieses Gerät bleibt beim einfachen Bau"; fi
else nein "3.17 /usr/lib/ultar/llm-avx2/ultar-llm fehlt im Abbild"; fi

# welcher Bau läuft: der Dienst übergibt beim Start (exec); verglichen wird der Inhalt der Datei hinter dem Prozess, denn
# readlink auf /proc/<fremd>/exe beantwortet der Ultar-Kern nicht
P=
for d in "$R"/proc/[0-9]*; do
  [ "$(cat "$d/comm" 2>/dev/null)" = ultar-llm ] && P=${d##*/}
done
if [ -z "$P" ]; then
  offen "4.5b, 3.17 der Modell-Dienst läuft nicht (Einstellungen > Assistent einschalten, Modell in /data/ultar/models)"
else
  B=unbekannt
  for f in /usr/bin/ultar-llm /usr/lib/ultar/llm-avx2/ultar-llm /usr/lib/ultar/llm-gpu/ultar-llm; do
    cmp -s "$R/proc/$P/exe" "$R$f" && B=$f
  done
  WILL=/usr/bin/ultar-llm; [ $AVX = nein ] || WILL=/usr/lib/ultar/llm-avx2/ultar-llm
  [ $GPU = nein ] || WILL=/usr/lib/ultar/llm-gpu/ultar-llm
  if [ "$B" = "$WILL" ]; then ok "3.17/5.1d es läuft $WILL"; else nein "3.17/5.1d es läuft $B, erwartet $WILL"; fi
  v=$(cat "$R/proc/ultar/gpu_busy_ns" 2>/dev/null || echo 0); t=$(date +%s)
  if "$R/usr/bin/ultar-llm" ask "Antworte mit einem Wort: Hallo. /no_think" --endpoint unix:/run/ultar/llm/llm.sock </dev/null >/dev/null 2>&1; then
    ok "Antwort des Dienstes nach $(($(date +%s) - t)) s"
    n=$(cat "$R/proc/ultar/gpu_busy_ns" 2>/dev/null || echo 0)
    if [ $GPU = nein ]; then offen "4.5b ohne Bau für die Grafikeinheit"
    elif [ "$n" -gt "$v" ]; then ok "4.5b Grafikeinheit rechnete $(((n - v) / 1000000)) ms"
    else nein "4.5b die Grafikeinheit rechnete nicht"; fi
    # Einlesen eines langen Textes: rund 900 Token, bei jedem Aufruf andere (sonst nimmt der Dienst den Anfang wieder)
    i=0; T="Lauf $(date +%s):"
    while [ $i -lt 60 ]; do i=$((i + 1)); T="$T Im Regal $((i * 37 % 91)) steht Kiste $i mit $((i * 53 % 97)) Schrauben und Muttern."; done
    "$R/usr/bin/ultar-llm" ask "$T Antworte mit einem Wort: Hallo. /no_think" --endpoint unix:/run/ultar/llm/llm.sock </dev/null >/dev/null 2>&1
    S=$("$R/usr/bin/ultar-llm" status --endpoint unix:/run/ultar/llm/llm.sock 2>/dev/null </dev/null | tr -d ' ,"')
    wert() { echo "$S" | sed -n "s/^$1:\([0-9]*\).*/\1/p" | head -n 1; }
    n=$(wert prompt_tokens); a=$(wert cached_tokens); v=$(wert prompt_tps)
    # am G1 unter Linux 210–245 Token/s mit breiten Blöcken, 51–69 ohne (Qwen3.6 und Qwen4 35B, 25.12.2026)
    if [ -z "$v" ] || [ "${n:-0}" -lt 400 ]; then offen "5.1g Einlesen nicht gemessen (${n:-?} Token)"
    elif [ $GPU = nein ] || [ "$v" -ge 120 ]; then ok "5.1g Einlesen: $v Token/s ($n Token, $a wiederverwendet)"
    else offen "5.1g Einlesen: $v Token/s ($n Token, $a wiederverwendet); mit einem 35B-Modell auf der Grafikeinheit sind über 120 zu erwarten"; fi
  else nein "4.5b der Dienst antwortet nicht"; fi
fi
echo "GERAET-MODELL: $F Fehler"
exit "$F"
