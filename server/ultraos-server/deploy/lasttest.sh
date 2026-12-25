#!/usr/bin/env bash
# Lasttest des Ultar-Servers mit echten Abbildgrößen (OFFEN-PLAN 7.9), nur gegen einen eigenen Server auf diesem Rechner:
# KLIENTEN Geräte laden gleichzeitig ein Abbild von GROESSE MiB, jedes mit eigener Adresse wie hinter dem Proxy, eines
# davon mit einer Unterbrechung; daneben laufen Anfragen an den Katalog. Geprüft wird:
#   · jedes Abbild kommt ganz an (SHA-256), auch das unterbrochene
#   · der Katalog antwortet währenddessen (95 von 100 Anfragen unter KATALOG_MS)
#   · der Server braucht dabei wenig Speicher (unter SPEICHER_MIB) und antwortet nie mit 5xx
#   · ein einzelner Klient bekommt auch mit vielen Verbindungen nicht mehr als seine Bandbreite und seine 16 Downloads
#   deploy/lasttest.sh [GROESSE] [KLIENTEN]   (3000 8)   Platz: dreimal GROESSE in TMPDIR · BIN=<ultraos-server>, sonst wird
#   gebaut · RATE=<MiB/s je Klient> (50, die Vorgabe des Servers). Letzte Zeile „LASTTEST: ALLES OK“.
set -uo pipefail
D=$(cd "$(dirname "$0")" && pwd); GROESSE=${1:-3000}; KLIENTEN=${2:-8}; RATE=${RATE:-50}
KATALOG_MS=${KATALOG_MS:-250}; SPEICHER_MIB=${SPEICHER_MIB:-128}
if [ -z "${BIN:-}" ]; then (cd "$D/.." && cargo build --release --locked) || exit 1; BIN=$D/../target/release/ultraos-server; fi
T=$(mktemp -d "${TMPDIR:-/tmp}/ultraos-last.XXXXXX"); P=""
trap '[ -z "$P" ] || kill "$P" 2>/dev/null; rm -rf "$T"' EXIT
platz=$(df -Pm "$T" | awk 'NR==2{print $4}')
[ "$platz" -gt $((GROESSE * 3 + 500)) ] || { echo "LASTTEST: FEHLER (nur $platz MiB frei in $T, nötig $((GROESSE * 3 + 500)))"; exit 1; }
frei() { python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }
export ULTRAOS_DB=$T/db.sqlite ULTRAOS_FILES=$T/files ULTRAOS_STATUS_BIND=127.0.0.1:$(frei) LANG=de_DE.UTF-8
export ULTRAOS_RATE_PER_CLIENT=$RATE ULTRAOS_LIMIT_GENERAL=100000,100000 ULTRAOS_LIMIT_DOWNLOAD=1000,1000 ULTRAOS_LOG=warn
U=http://127.0.0.1:$(frei); fehl=0
sagt() { if [ "$1" = 0 ]; then echo "ok    $2"; else echo "FEHLT $2"; fehl=$((fehl + 1)); fi; }
head -c "${GROESSE}M" /dev/urandom > "$T/abbild"; soll=$(sha256sum < "$T/abbild" | cut -d' ' -f1)
printf '{"channel":"stable","version":"1.0","roothash":"%064d","sig":"c2ln"}' 1 > "$T/meta.json"
"$BIN" admin publish-release "$T/meta.json" "$T/abbild" > /dev/null || { echo "LASTTEST: FEHLER (veröffentlichen)"; exit 1; }
rm "$T/abbild"; for i in $(seq 200); do printf '{"id":"last.app%s","name":"App %s","version":"1.0"}' "$i" "$i" > "$T/app.json"; echo "$i" > "$T/app.uap"
  "$BIN" admin publish-app "$T/app.json" "$T/app.uap" > /dev/null; done
ULTRAOS_SECRET=$(printf '%064d' 7) ULTRAOS_BIND=${U#http://} "$BIN" 2> "$T/server.log" & P=$!
for _ in $(seq 100); do curl -sf "$U/v1/health" > /dev/null && break; sleep 0.1; done
laden() { curl -s -H "X-Forwarded-For: 198.51.100.$1" "$U/v1/update/file/1" | sha256sum | cut -d' ' -f1; }
echo "== $KLIENTEN Klienten laden je $GROESSE MiB, höchstens $RATE MiB/s je Klient"
von=$(date +%s%N); warten=()
for k in $(seq 2 "$KLIENTEN"); do laden "$k" > "$T/k$k" & warten+=($!); done
( curl -s --max-time 5 -o "$T/teil" -H "X-Forwarded-For: 198.51.100.1" "$U/v1/update/file/1"; stat -c %s "$T/teil" > "$T/bis"
  curl -s -C - -o "$T/teil" -H "X-Forwarded-For: 198.51.100.1" "$U/v1/update/file/1"; sha256sum < "$T/teil" | cut -d' ' -f1 > "$T/k1"; rm "$T/teil" ) & warten+=($!)
: > "$T/zeiten"; while kill -0 "${warten[@]}" 2>/dev/null; do
  curl -s -o /dev/null -w '%{time_total}\n' -H "X-Forwarded-For: 203.0.113.9" "$U/v1/store/catalog?q=App&page=$((RANDOM % 5 + 1))" >> "$T/zeiten"; sleep 0.05; done 2>/dev/null
wait "${warten[@]}"; ms=$((($(date +%s%N) - von) / 1000000))
ganz=$(cat "$T"/k[0-9]* | grep -cx "$soll")
[ "$ganz" = "$KLIENTEN" ]; sagt $? "$ganz von $KLIENTEN Abbildern ganz angekommen, zusammen $((GROESSE * KLIENTEN * 1000 / ms)) MiB/s in $((ms / 1000)) s (unterbrochen und fortgesetzt bei $(($(cat "$T/bis") / 1048576)) MiB)"
read -r n p95 < <(sort -n "$T/zeiten" | awk '{a[NR]=$1} END{i=int(NR*0.95); if(i<1)i=1; printf "%d %d\n", NR, a[i]*1000+1}')
[ "$n" -ge 20 ] && [ "$p95" -le "$KATALOG_MS" ]; sagt $? "Katalog währenddessen: $n Anfragen, 95 % unter $p95 ms (Grenze $KATALOG_MS)"
echo "== Ein Klient mit 20 Verbindungen"
for i in $(seq 20); do curl -s --max-time 12 -o /dev/null -w '%{http_code} %{size_download}\n' -H "X-Forwarded-For: 198.51.100.77" "$U/v1/update/file/1" & done > "$T/viele"; wait $(jobs -p | grep -vx "$P")
nein=$(grep -c '^429' "$T/viele"); mib=$(awk '/^200/{s+=$2} END{print int(s/1048576)}' "$T/viele")
[ "$nein" = 4 ]; sagt $? "16 laufen, $nein abgewiesen (429)"
[ "$mib" -le $((RATE * 14)) ] && [ "$mib" -ge $((RATE * 8)) ]; sagt $? "in 12 s zusammen $mib MiB (Grenze $RATE MiB/s)"
hoch=$(awk '/^VmHWM/{print int($2/1024)}' "/proc/$P/status"); [ "$hoch" -le "$SPEICHER_MIB" ]; sagt $? "Speicher des Servers höchstens $hoch MiB (Grenze $SPEICHER_MIB)"
"$BIN" admin status > "$T/status" 2>&1; grep -qx "  failed=0" "$T/status"; sagt $? "keine 5xx ($(sed -n 's/^  answers=//p' "$T/status") Antworten)"
if [ $fehl = 0 ]; then echo "LASTTEST: ALLES OK"; else echo "LASTTEST: $fehl FEHLER"; exit 1; fi
