#!/usr/bin/env bash
# Störprüfung des Geräteverbunds (ultar-mesh; OFFEN-PLAN 11.16): vier Geräte im Heimnetz, eines unterwegs, dazwischen
# der echte Kontoserver mit seinem Relais (ultraos-server). Gerechnet werden verteilte Aufgaben, während die Prüfung
# abstürzt, Kabel zieht, das Relais beendet, Leitungen stört, Geräte ausschaltet; dazu Kopplung, Rechte und Angriffe.
# Jeder Lauf: GENAU n Ergebnisse, jedes richtig (die SHA-256-Kette wird unabhängig nachgerechnet). 20 Prüfungen,
# Urteil „VERBUND-CHAOS: ALLES OK“. Die Geräte 2–5 sind das Programm ultar-mesh am Bus mit den Regeln des Abbilds;
# Gerät 1 vergibt die Aufgaben mit derselben Kiste (examples/verbundchaos).
#   tools/verbund-chaos/chaos.sh   als root (nur für Netzräume; am Rechner wird nichts angelegt), sonst in einem
#                                  eigenen Benutzerraum, wo der Rechner das zulässt. Etwa fünf Minuten.
# BIN=<Ordner mit ultar-mesh und examples/verbundchaos>, SRV=<ultraos-server>: fertige Programme statt eines Baus.
# N, RUNDEN: Aufgaben je Lauf und ihre Größe.
set -u
D=$(cd "$(dirname "$0")" && pwd); R=$(cd "$D/../.." && pwd)
if [ -z "${UVC_INNEN:-}" ]; then
  cd "$R" || exit 1
  if [ -z "${BIN:-}" ]; then
    cargo build --release --locked -p ultar-mesh --bins --examples || exit 1
    BIN=$R/${CARGO_TARGET_DIR:-target}/release
  fi
  if [ -z "${SRV:-}" ]; then
    cargo build --release --locked --manifest-path server/ultraos-server/Cargo.toml || exit 1
    SRV=$R/server/ultraos-server/target/release/ultraos-server
  fi
  F=-n; [ "$(id -u)" = 0 ] || F=-rn
  # eine Prozessgruppe für alles: nichts davon überlebt den Lauf, auch nicht nach einem Abbruch
  UVC_INNEN=1 BIN=$(cd "$BIN" && pwd) SRV=$SRV setsid unshare $F "$0" "$@" & G=$!
  trap 'kill -9 -- "-$G" 2>/dev/null' EXIT; trap 'exit 130' INT TERM
  wait "$G"; exit $?
fi
MESH=$BIN/ultar-mesh; CHAOS=$BIN/examples/verbundchaos; N=${N:-120}; RUNDEN=${RUNDEN:-800000}
T=$(mktemp -d "${TMPDIR:-/tmp}/uvc.XXXXXX")
source "$D/lib.sh"
trap 'alles_aus; [ -n "${BEHALTEN:-}" ] || rm -rf "$T"' EXIT
ok=0; fehl=0
ergebnis() { # name OK|FEHLER text
  printf '%-14s %-6s %s\n' "$1" "$2" "$3"; if [ "$2" = OK ]; then ok=$((ok+1)); else fehl=$((fehl+1)); fi
}
opfer() { wc -l 2>/dev/null < "$T/getoetet" || echo 0; } # wie viele Programme bis jetzt abgeschossen sind
lauf() { # name [mindestens so viele fremde Geräte] – verteilt N Aufgaben von Gerät 1 aus
  local name=$1 von p; von=$(date +%s%N)
  sag 1 verteilt "$name" "$N" "$RUNDEN" > "$T/$name.json" 2>&1
  local ms=$(( ($(date +%s%N) - von) / 1000000 ))
  if p=$(pruefe "$T/$name.json" "$N" "$RUNDEN" 2>&1); then
    [ "$(tr ' ' '\n' <<< "$p" | grep -vc '^hier:')" -ge "${2:-0}" ] || { ergebnis "$name" FEHLER "zu wenige Geräte: $p"; return; }
    ergebnis "$name" OK "$ms ms – $p"
  else ergebnis "$name" FEHLER "$ms ms – $p"; fi
}
im_netz() { for n in 2 3; do warte 40 sieht 1 $n gekoppelt direkt || return 1; done; warte 60 sieht 1 5 gekoppelt relais; }
koppeln() { local c; c=$(sag "$1" code) && sag "$2" koppeln "geraet$1" "$c"; } # wer den Code zeigt, wer ihn eingibt
aufbau() { echo "VERBUND-CHAOS: FEHLER (Aufbau: $1)"; for f in "$T"/d*/log "$T"/d1/umfeld.log; do echo "== $f"; tail -4 "$f"; done 2>/dev/null; exit 1; }

echo "== Aufbau"
netz_auf || aufbau Netz
server_start || aufbau Server
for n in 1 2 3 4 5; do geraet_neu $n; done
for n in 2 3 4 5; do umfeld $n || aufbau "Umfeld $n"; done
MARKE=$(in_raum srv "$CHAOS" konto $SERVER anas) && FREMD=$(in_raum srv "$CHAOS" konto $SERVER fremd) || aufbau "Konto: $MARKE"
for n in 1 2 3 5; do echo "$MARKE" > "$T/d$n/marke"; done
in_raum 1 "$CHAOS" rechner "$T/d1" geraet1 "ws://10.77.0.100:8080$RELAIS" > "$T/d1/umfeld.log" 2>&1 & PIDS+=($!)
for n in 2 3; do dienst_start $n 10.77.0.100:8080; done; dienst_start 4; dienst_start 5 10.78.0.100:8080
for n in 1 2 3 5; do W=$(in_raum srv "$CHAOS" eintragen "$T/d$n" $SERVER "geraet$n") || aufbau "Eintrag geraet$n: $W"; done
for n in 2 3 4 5; do W=$(sag $n an) || aufbau "Schalter $n: $W"; done
for n in 2 3 5; do
  warte 60 sag 1 geraete && W=$(koppeln 1 $n) || aufbau "Kopplung $n: $W"
  W=$(sag $n rechte geraet1 rechnen) || aufbau "Recht $n: $W"
done
im_netz && ergebnis entdeckung OK "Heimnetz per Rundruf, geraet5 über das Relais, je einmal gekoppelt" || ergebnis entdeckung FEHLER "$(sag 1 geraete)"

echo "== 1 Grundlauf"
lauf grundlauf 3

echo "== 2 Steuern über das Relais: erst mit dem Recht"
W=$(koppeln 5 2) || aufbau "Kopplung 2–5: $W"
warte 40 sieht 2 5 gekoppelt relais; a=$(sag 2 tu geraet5 "Licht an" 2>&1)
sag 5 rechte geraet2 steuern; b=$(sag 2 tu geraet5 "Licht an" 2>&1)
[[ "$a" == "false "* && "$b" == "true Licht an" ]] && ergebnis steuern OK "ohne Recht abgewiesen, mit Recht führt geraet5 (anderes Netz) es aus" || ergebnis steuern FEHLER "$a | $b"

echo "== 3 Kopplung mit Code (falsch, richtig), danach eine Datei"
touch "$T/d2/nimmt"; head -c 300000 /dev/urandom > "$T/d4/share/brief.bin"
warte 30 sieht 4 2 fremd direkt; code=$(sag 2 code); falsch=000000; [ "$code" != 000000 ] || falsch=000001
a=$(sag 4 koppeln geraet2 $falsch 2>&1); b=$(sag 4 koppeln geraet2 "$code" 2>&1); c=$(sag 4 sende geraet2 brief.bin 2>&1)
[[ "$a" == *abgelehnt* && "$b" == gekoppelt && "$c" == angekommen ]] && cmp -s "$T/d4/share/brief.bin" "$T/d2/inbox/brief.bin" \
  && ergebnis kopplung OK "falscher Code abgewiesen, richtiger gekoppelt, 300 000 Bytes unverändert angekommen" || ergebnis kopplung FEHLER "$a | $b | $c"

echo "== 4 Absturz (kill -9) von zwei Geräten mitten im Lauf"
v=$(opfer); ( sleep 1; dienst_kill 2; sleep 1; dienst_kill 3 ) & lauf absturz; wait $!
[ "$(opfer)" = $((v + 2)) ] || ergebnis absturz FEHLER "es sind $(($(opfer) - v)) statt 2 abgestürzt"
im_netz || ergebnis absturz FEHLER "die Geräte kommen nicht von selbst wieder: $(sag 1 geraete)"

echo "== 5 Kabel ab für 4 s"
( sleep 1; ip link set k2 down; ip link set k3 down; sleep 4; ip link set k2 up; ip link set k3 up ) & lauf trennung; wait $!
im_netz

echo "== 6 Der Relais-Server stürzt ab und kommt wieder"
v=$(opfer); ( sleep 1; server_kill; sleep 2 ) & lauf relais_weg; wait $!
[ "$(opfer)" = $((v + 1)) ] || ergebnis relais_weg FEHLER "der Server ist nicht abgestürzt"
server_stop; server_start && im_netz || ergebnis relais_weg FEHLER "geraet5 kommt nicht von selbst wieder: $(sag 1 geraete)"

echo "== 7 Gestörte Leitungen: verloren, verfälscht, vertauscht, verspätet; abgelehnte Aufgaben, ein Absturz"
for n in 2 3 5; do stoeren $n || aufbau "Störung $n (tc netem)"; echo 3 > "$T/d$n/stoert"; done
( sleep 2; dienst_kill 3 ) & lauf stoerung; wait $!
for n in 2 3 5; do ruhe $n; rm -f "$T/d$n/stoert"; done
im_netz

echo "== 8 Die Person schaltet ein Gerät mitten im Lauf aus"
( sleep 1; sag 2 aus ) & lauf ausschalten; wait $!
a=$(warte 15 sieht 1 2 gekoppelt weg && echo weg)
b=$(in_raum 1 python3 -I -c 'import socket
try: socket.create_connection(("10.77.0.2", 47810), 3); print("offen")
except OSError as e: print("zu", e.strerror)' 2>&1)
[[ "$a" == weg && "$b" == "zu Connection refused" ]] && ergebnis aus_unsichtbar OK "geraet2 ist weg, sein Port ist zu" || ergebnis aus_unsichtbar FEHLER "$a | $b"
sag 2 an; im_netz

echo "== 9 Alle anderen Geräte fallen aus: dieses rechnet allein weiter"
( sleep 1; for n in 2 3 5; do dienst_stop $n; done ) & lauf totalausfall; wait $!
grep -q '"knoten":"hier"' "$T/totalausfall.json" || ergebnis totalausfall FEHLER "dieses Gerät hat nichts selbst gerechnet"
for n in 2 3; do dienst_start $n 10.77.0.100:8080; done; dienst_start 5 10.78.0.100:8080
im_netz || ergebnis totalausfall FEHLER "der Verbund steht nach dem Neustart nicht wieder von selbst: $(sag 1 geraete)"

echo "== 10 Zwölf Neustarts nacheinander"
# jeden neuen Kanal unterschreibt der Geräteschlüssel: gilt eine Unterschrift nicht, bleibt das Gerät fremd, auf beiden Seiten
wieder_da() { im_netz && warte 40 sieht 2 1 gekoppelt direkt && warte 40 sieht 3 1 gekoppelt direkt && warte 40 sieht 5 1 gekoppelt relais; }
r=0; while [ $r -lt 12 ]; do
  for n in 2 3 5; do dienst_stop $n; done
  for n in 2 3; do dienst_start $n 10.77.0.100:8080; done; dienst_start 5 10.78.0.100:8080
  wieder_da || break; r=$((r + 1))
done
[ $r = 12 ] && ergebnis neustarts OK "zwölfmal waren alle drei von selbst wieder gekoppelt" || ergebnis neustarts FEHLER "nach $r guten: $(for n in 1 2 3 5; do echo "von $n aus:"; sag $n geraete; done)"

echo "== 11 Sicherheit"
echo geheim > "$T/d4/share/zweiter.txt"; sag 2 entkoppeln geraet4; a=$(sag 4 sende geraet2 zweiter.txt 2>&1); sleep 1
[[ "$a" != *angekommen* && ! -e "$T/d2/inbox/zweiter.txt" ]] && ergebnis entkoppelt OK "nichts kommt mehr an" || ergebnis entkoppelt FEHLER "$a"
sag 4 entkoppeln geraet2; warte 20 sieht 4 2 fremd direkt # sonst hielte sich Gerät 4 weiter für gekoppelt
code=$(sag 2 code); for i in 1 2 3 4 5; do f=99999$i; [ "$f" != "$code" ] || f=999990; sag 4 koppeln geraet2 $f >/dev/null 2>&1; done
a=$(sag 4 koppeln geraet2 "$code" 2>&1)
[[ "$a" == *abgelehnt* ]] && ! sag 2 geraete | grep -q "^geraet4 .* gekoppelt" && ergebnis rateschutz OK "nach fünf falschen gilt auch der richtige Code nicht mehr" || ergebnis rateschutz FEHLER "$a"
PK=$(python3 -I -c 'import base64,sys; s=open(sys.argv[1]).read().strip(); print(base64.urlsafe_b64decode(s+"=="[:-len(s)%4]).hex())' "$T/d2/schluessel.pub")
klau() { in_raum srv curl -s -w ' %{http_code}' -X POST $SERVER/v1/verbund/geraet -H "authorization: Bearer $FREMD" \
  -H 'content-type: application/json' -d "{\"pk\":\"$PK\",\"name\":\"klau\",\"ausgabe\":\"desktop\",\"beglaubigung\":\"$1\"}"; }
a=$(klau ""); b=$(klau "$(cat "$T/d2/beglaubigung")")
[[ "$a" == *binding_required*" 403" && "$b" == *binding_invalid*" 403" ]] \
  && ergebnis fremdkonto OK "ein fremdes Konto trägt den Schlüssel nicht ein, auch nicht mit abgeschriebener Beglaubigung (403)" || ergebnis fremdkonto FEHLER "$a | $b"
a=$(in_raum srv curl -s -o /dev/null -w '%{http_code}' $SERVER/v1/verbund/geraete -H 'authorization: Bearer falsch.token')
[ "$a" = 401 ] && ergebnis ohne_konto OK "ohne gültige Marke keine Geräteliste (401)" || ergebnis ohne_konto FEHLER "http $a"
KLAR=NUR-FUER-GERAET-FUENF; touch "$T/d5/nimmt"; for i in $(seq 8000); do printf '%s ' $KLAR; done > "$T/d2/share/tagebuch-2.txt"
horch() { rm -f "$T/genug"; lauscher "$1" "$T/genug" > "$T/horch" & L=$!; warte 10 grep -q bereit "$T/horch"; }
warte 60 sieht 2 5 gekoppelt relais; horch $KLAR; a=$(sag 2 sende geraet5 tagebuch-2.txt 2>&1); sleep 0.5; touch "$T/genug"; wait $L; read -r tr by < <(tail -1 "$T/horch")
horch $KLAR; in_raum 5 curl -s http://10.78.0.100:8080/v1/health -H "x-probe: $KLAR" >/dev/null; sleep 0.5; touch "$T/genug"; wait $L; read -r gp _ < <(tail -1 "$T/horch")
grep -aqE "$KLAR|tagebuch-2" "$T"/srv/log "$T"/srv/db.sqlite* && s=ja || s=nein
[[ "$a" == angekommen && "$tr" = 0 && "$by" -gt 170000 && "$gp" -ge 1 && $s == nein ]] && cmp -s "$T/d2/share/tagebuch-2.txt" "$T/d5/inbox/tagebuch-2.txt" \
  && ergebnis e2e OK "am Relais $by Bytes gesehen, 0 Treffer; Protokoll und Datenbank kennen weder Inhalt noch Namen (Gegenprobe im Klartext: $gp)" \
  || ergebnis e2e FEHLER "$a, Treffer $tr in $by Bytes, Gegenprobe $gp, beim Server im Klartext: $s"

echo "== 12 Leistung"
im_netz; von=$(date +%s%N); for i in $(seq 0 23); do "$CHAOS" arbeit $i "$RUNDEN"; done > /dev/null; allein=$(( ($(date +%s%N) - von) / 1000000 ))
von=$(date +%s%N); sag 1 verteilt bench 24 "$RUNDEN" > "$T/bench.json"; alle=$(( ($(date +%s%N) - von) / 1000000 ))
p=$(pruefe "$T/bench.json" 24 "$RUNDEN" 2>&1) && ergebnis bench OK "24 Aufgaben: allein $allein ms, im Verbund $alle ms, $(( allein * 100 / alle )) % – $p" || ergebnis bench FEHLER "$p"

echo "== 13 Ein Gerät verlässt das Haus und kommt zurück"
# geraet3 wird ein Telefon mit einem zweiten Anschluss nach draußen. Niemand sagt sich ab: die Kanäle im Heimnetz sind
# einfach tot, und die Verbindung zum Relais auch
zweiter_weg 3 && dienst_stop 3 && dienst_start 3 $UEBERALL:8080 && im_netz || aufbau "geraet3 mit zwei Anschlüssen"
seit() { echo "$(($(date +%s) - $1)) s"; }
anmeldungen() { grep -c verbund_connected "$T/srv/log"; }
von=$(date +%s); ip link set k3 down
a=$(warte 90 sieht 1 3 gekoppelt relais && warte 30 sieht 3 1 gekoppelt relais && seit $von)
draussen=$(anmeldungen); von=$(date +%s); ip link set k3 up
b=$(warte 90 sieht 1 3 gekoppelt direkt && warte 30 sieht 3 1 gekoppelt direkt && seit $von)
[[ -n "$a" && -n "$b" ]] && ergebnis unterwegs OK "nach $a über das Relais erreicht, daheim nach $b wieder direkt" \
  || ergebnis unterwegs FEHLER "unterwegs: ${a:-nicht erreicht}, daheim: ${b:-nicht direkt}; $(sag 1 geraete; echo "von 3 aus:"; sag 3 geraete)"

echo "== 14 Zwei Minuten Stille"
# Der Server trennt, wen er 90 s lang nicht hört: ein Gerät, dem niemand schreibt, bleibt trotzdem am Relais. Wen er
# trennt, der meldet sich gleich wieder an – gezählt werden deshalb die Anmeldungen. Das Ende einer Verbindung zählt
# nicht: die toten aus den Schritten davor gibt er erst jetzt auf. Geraet3 meldet sich vorher von daheim neu an
am_relais() { in_raum srv curl -s http://127.0.0.1:8080/v1/verbund/statistik | grep -o '"verbindungen":[0-9]*' | tr -dc 0-9; }
wieder_daheim() { [ "$(anmeldungen)" -gt "$draussen" ]; }
warte 30 wieder_daheim || echo "       geraet3 hat sich von daheim nicht neu angemeldet"
v=$(anmeldungen); da=$(am_relais); sleep 120; n=$(anmeldungen); noch=$(am_relais)
[ "$n" = "$v" ] && [ "$noch" = "$da" ] && wieder_da && ergebnis stille OK "alle $da blieben am Relais, alle sind gekoppelt" \
  || ergebnis stille FEHLER "$((n - v)) neue Anmeldungen, am Relais $noch statt $da"

echo "== $ok bestanden, $fehl fehlgeschlagen; Server: $(in_raum srv curl -s http://127.0.0.1:8080/v1/verbund/statistik)"
if [ $fehl -eq 0 ] && [ $ok -eq 20 ]; then echo "VERBUND-CHAOS: ALLES OK"; else echo "VERBUND-CHAOS: FEHLER"; exit 1; fi
