#!/bin/sh
# Threads of one program on several cores (OFFEN-PLAN 3.8), on the installed device as root: how many tokens a second
# the language model makes with 1, 2, 4, 8 and 16 threads, how many the program and the running service chose by
# themselves, and – with the static test program – how much more several threads count than one. Reads only; nobody
# types, 3 to 10 minutes (the model is loaded once per number of threads).
#   sh geraet-faeden.sh [tokens, 64] [directory of the test program mehrkern]
# "??" marks a value outside the expectation; the last line is "GERAET-FAEDEN: FERTIG".
N="${1:-64}" P="${2:-.}"
L="${LLM:-ultar-llm}"
k=$(grep -c '^processor' /proc/cpuinfo)
echo "Kern $(uname -r), $k Kerne"

wahl=$("$L" info 2> /dev/null | tr -d ' \n' | sed -n 's/.*"auto_threads":\[\([0-9]*\),\([0-9]*\)\].*/\1 \2/p')
case "$wahl" in
  "") echo "?? ultar-llm info nennt keine Fadenzahl" ;;
  "1 1") echo "?? ultar-llm rechnet mit einem Faden: zwei Faeden zaehlen hier nicht zugleich" ;;
  *) echo "   ultar-llm waehlt selbst: $(echo "$wahl" | cut -d' ' -f1) Faeden zum Erzeugen, $(echo "$wahl" | cut -d' ' -f2) zum Einlesen" ;;
esac
dienst=$(ulog query --service llm --limit 1000 2> /dev/null | sed -n 's/.*Threads \([0-9]*\/[0-9]*\).*/\1/p' | tail -n 1)
case "$dienst" in
  "") echo "   der laufende Dienst nennt im Protokoll keine Fadenzahl (nicht gestartet?)" ;;
  1/1) echo "?? der laufende Dienst rechnet mit einem Faden" ;;
  *) echo "   der laufende Dienst rechnet mit $dienst Faeden" ;;
esac

# "Threads 8: … Erzeugen 14.50 Tok/s" (llama) or "Text: … generate 14.50 tok/s" (infer)
tempo() { sed -n 's/.*Erzeugen *\([0-9.]*\) Tok.*/\1/p; s/^Text: .*generate *\([0-9.]*\) tok.*/\1/p' | head -n 1; }
eins="" best=0 bei=0
for t in 1 2 4 8 16; do
  [ "$t" -le "$k" ] || continue
  v=$("$L" bench --threads "$t" --tokens "$N" 2> /dev/null | tempo)
  [ "$v" ] || { echo "?? $t Faeden: keine Messung (kein Modell?)"; continue; }
  printf '   %2s Faeden: %7s Token/s\n' "$t" "$v"
  [ "$t" = 1 ] && eins=$v
  if awk -v a="$v" -v b="$best" 'BEGIN { exit !(a > b) }'; then best=$v bei=$t; fi
done
[ "$eins" ] && awk -v a="$best" -v b="$eins" -v t="$bei" 'BEGIN {
  f = b > 0 ? a / b : 0
  printf "%s bestes Tempo mit %d Faeden: %.1f-mal so viel wie mit einem (erwartet: mindestens 2)\n", f < 2 ? "??" : "  ", t, f }'
[ -x "$P/mehrkern" ] && "$P/mehrkern" | tail -n 4
echo "GERAET-FAEDEN: FERTIG"
