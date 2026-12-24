#!/bin/bash
# Angriffsfläche des Ultar-Kerns prüfen: Kern in QEMU (tap-Netz), Angreifer im Linux-Namensraum.
# Gastseite: lauscher <p1> <p2> (kernel/ultar-kern/user/lauscher.c), ohne Shell im Abbild.
# Phase 1 (Port 8080 nur für Benutzer 4242 offen, der Dienst lauscht als root auf 8080/8081): Portscan aller
#   65535 Ports, UDP/Ping, 15 000 kaputte Rahmen, ARP-Flut, SYN-Flut → nichts darf erreichbar sein (auch nicht der
#   Port, der nur für einen anderen Benutzer offen ist), der Kern darf nicht abstürzen.
# Phase 2 (Port 8080 für alle geöffnet): echte Verbindung geht, SYN-Flut auf den offenen Port, blind eingeschleuste
#   RSTs, 3000 halboffene Verbindungen mit RST (nmap -sS, N-12) → der Dienst bleibt erreichbar, keine Verbindung
#   bleibt als CLOSE zurück. TCP und UDP mit falscher Prüfsumme kommen nicht an, mit richtiger schon. Danach: Speicher stabil, Kern antwortet.
#   tools/kern-test/angriff-test.sh   (als root oder mit sudo ohne Passwort: Brücke, tap und Namensraum des
#   Angreifers; QEMU selbst läuft als der Aufrufer). IMG=<ESP-Abbild> (sonst baut scripts/build-kern.sh eins).
#   Urteil: „ANGRIFF: ALLES OK“; ci.sh ruft es auf (ANGRIFF=0 überspringt es). Dauer etwa 4 Minuten.
set -u
R=$(cd "$(dirname "$0")/../.." && pwd); cd "$R"
if [ "$(id -u)" = 0 ]; then S=""; else S="sudo -n"; fi
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null || exit 1; IMG=out/ultar-kern-esp.img; fi
T=$(mktemp -d "${TMPDIR:-/tmp}/angriff.XXXXXX")
# names of this run: two runs on one computer (CI runners, a session beside them) shared one
# bridge and one name space, and the start of one took the other's away
N=$$; NS=uvk$N; BR=uvkbr$N; TAP=uvktap$N; VETH=v-uvk$N
A0="$S ip netns exec $NS python3 -I $R/tools/kern-test/angriff.py"
A() { local t=$(date +%s); $A0 "$@" 2>>"$T/angreifer.err"; echo "$(( $(date +%s) - t )) s  $*" >> $T/zeiten.txt; }
# Docker on the same machine loads br_netfilter and sets the policy of FORWARD to DROP: IP frames on any bridge are
# thrown away then (ARP passes), and the attack never arrives (runner pc-wsl, 23.12.2026). Only this bridge is let
# through, only while the test runs.
frei() { [ "$(cat /proc/sys/net/bridge/bridge-nf-call-iptables 2>/dev/null)" = 1 ] || return 0; $S iptables "$1" FORWARD -i $BR -o $BR -j ACCEPT 2>/dev/null; }
ab() { $S ip netns pids $NS 2>/dev/null | xargs -r $S kill -9; $S ip netns del $NS 2>/dev/null; $S ip link del $VETH 2>/dev/null; frei -D; $S ip link del $BR 2>/dev/null; $S ip link del $TAP 2>/dev/null; true; }
# what a killed run left behind (its number is no longer a process)
reste() { local n; for n in $(ip -o link 2>/dev/null | sed -n 's/^[0-9]*: uvkbr\([0-9]*\)[:@].*/\1/p'); do [ -d "/proc/$n" ] || (NS=uvk$n; BR=uvkbr$n; TAP=uvktap$n; VETH=v-uvk$n; ab); done; }
ende() { ab; [ -n "${Q:-}" ] && kill "$Q" 2>/dev/null; rm -rf "$T"; }
reste; trap ende EXIT
$S ip link add $BR type bridge && $S ip link set $BR up || { echo "ANGRIFF: FEHLER (keine Brücke – root oder sudo -n nötig)"; exit 1; }
frei -I || { echo "ANGRIFF: FEHLER (bridge-nf-call-iptables an, Freigabe der Brücke $BR ging nicht)"; exit 1; }
# the tap belongs to the caller: QEMU needs no root
$S ip tuntap add $TAP mode tap user "$(id -u)"; $S ip link set $TAP master $BR up
$S ip netns add $NS; $S ip link add $VETH type veth peer name e0 netns $NS; $S ip link set $VETH master $BR up
$S ip -n $NS addr add 10.79.0.1/24 dev e0; $S ip -n $NS link set e0 up; $S ip -n $NS link set lo up
ok=0; fehl=0
c() { if eval "$2"; then echo "OK      $1"; ok=$((ok+1)); else echo "FEHLER  $1"; fehl=$((fehl+1)); fi; }
j() { python3 -c "import json,sys;d=json.load(open('$1'));print($2)"; }

# Kern-Seite: Adresse, dann lauscher – Speicher vorher, Port 8080 nur für Benutzer 4242, Dienst; nach 150 s 8080 für
# alle (PHASE2), nach weiteren 110 s Speicher, Sicherheit und Brandmauer, KERN-42-LEBT
NETDEV="tap,id=n,ifname=$TAP,script=no,downscript=no" NIC=e1000 SMP="${SMP:-4}" MEM=1024 WAIT=330 \
timeout 600 python3 tools/kern-test/qtest.py "$IMG" \
  "ipfest 10.79.0.2/24 10.79.0.1" \
  "sicherheit" \
  "/bin/lauscher 150 110" \
  > $T/qemu.txt 2>&1 &
Q=$!

# Phase 1 beginnt, wenn der Dienst lauscht
for i in $(seq 120); do grep -aq "LAUSCHER BEREIT" $T/qemu.txt && break; sleep 1; done
sleep 2
A scan 10.79.0.2 > $T/scan1.json
A fuzz 10.79.0.2 e0 15000 > $T/fuzz.json
A arpflut 10.79.0.2 e0 10000 > $T/arp.json
A synflut 10.79.0.2 e0 10000 8080 > $T/syn1.json
A hallo 10.79.0.2 8080 > $T/hallo1.json
A absender 10.79.0.2 e0 8081 > $T/absender.json
grep -aq "^PHASE2" $T/qemu.txt && echo "WARNUNG: Phase 1 dauerte zu lange" > $T/zeit.txt
# Phase 2: der Kern öffnet nach 150 s Port 8080 (von außen gibt es keinen Weg hinein – auch nicht für den Test)
for i in $(seq 300); do grep -aq "^PHASE2" $T/qemu.txt && break; sleep 1; done
sleep 1
A hallo 10.79.0.2 8080 8 > $T/hallo2.json
A summen 10.79.0.2 e0 8080 8082 > $T/summen.json
A stau 10.79.0.2 e0 8083 > $T/stau.json
# the ports of the older device group: first a root program holds them, then its own user (852)
warte() { for _ in $(seq 60); do grep -aq "^$1" $T/qemu.txt && break; sleep 0.5; done; }
warte VERBUND-BEREIT-0; A verbund 10.79.0.2 > $T/verbund0.json
warte VERBUND-BEREIT-852; A verbund 10.79.0.2 > $T/verbund852.json
warte VERBUND-ENDE
# before the SYN flood: its half-open connections (from senders that never answer) fill the 64 places per port for
# minutes, and then the kernel answers statelessly (cookie) – the half-open connections ended by RST need the places
A synrst 10.79.0.2 e0 3000 8080 > $T/synrst.json
A hallo 10.79.0.2 8080 8 > $T/hallo4.json
A halbfin 10.79.0.2 e0 300 8080 > $T/halbfin.json
A synflut 10.79.0.2 e0 10000 8080 > $T/syn2.json
A hallo 10.79.0.2 8080 8 > $T/hallo3.json
A rstflut 10.79.0.2 e0 3000 8080 > $T/rst.json
A scan 10.79.0.2 > $T/scan2.json
wait $Q

echo "== Ergebnisse"
# `sicherheit` lists what is on before the first ";" (cpuschutz::kurz, lower case), gaps after it
# without this every "nothing is reachable" below also passes when no frame ever got to the kernel
c "der Angriff kam beim Kern an (mindestens 10 000 Pakete verworfen)" "[ \"\$(grep -a '^verworfen' $T/qemu.txt | tail -1 | tr -d '\r' | awk '{print \$2}')\" -ge 10000 ]"
c "Prozessor-Schutz SMEP/SMAP/UMIP aktiv" "grep -aqE '^prozessor ([^;]* )?smep ([^;]* )?smap ([^;]* )?umip([[:space:];]|\$)' $T/qemu.txt"
c "Brandmauer: 8080 nur für Benutzer 4242 offen" "grep -aq 'offen tcp 8080 nutzer 4242' $T/qemu.txt"
c "Portscan (65535 TCP): nichts offen, keine Antwort (gefiltert)" "[ \"\$(j $T/scan1.json 'len(d[\"tcp_offen\"]),d[\"tcp_geschlossen_rst\"]')\" = '0 0' ]"
c "lauschender Dienst (root) trotzdem unsichtbar (8080 nur für einen anderen Benutzer, 8081)" "[ ! -f $T/zeit.txt ] && [ \"\$(j $T/scan1.json 'd[\"udp_antwort\"]')\" = '[]' ] && grep -q fehler $T/hallo1.json"
c "keine Ping-Antwort" "[ \"\$(j $T/scan1.json 'd[\"ping\"]')\" = 'False' ]"
c "15 000 kaputte Rahmen, 10 000 ARP, 10 000 SYN, ARP-Flut, SYN-Flut überstanden" "grep -aq '^PHASE2' $T/qemu.txt && ! grep -aq 'PANIK\|AUSNAHME' $T/qemu.txt"
c "geöffneter Port erreichbar" "grep -q '\"hallo\"' $T/hallo2.json"
c "nach SYN-Flut auf den offenen Port weiter erreichbar" "grep -q '\"hallo\"' $T/hallo3.json"
c "3000 blind eingeschleuste RST trennen die Verbindung nicht" "grep -q '\"hallo\"' $T/rst.json"
# N-12 (HW-13, Beelink G1): a half-open connection ended by RST stayed CLOSE until the next start.
# The serial log ends its lines with CR LF: without `tr -d '\r'` the count read "0\r", which `[ -lt ]` refuses
# (mawk and gawk keep the CR in $2, busybox awk drops it - so the check failed on some runners only, 21.12.2026)
c "3000 halboffene Verbindungen mit RST (wie nmap -sS): keine bleibt zurück, Dienst erreichbar" "grep -q '\"hallo\"' $T/hallo4.json && [ \"\$(grep -a '^TCP-GESCHLOSSEN' $T/qemu.txt | tail -1 | tr -d '\r' | awk '{print \$2}')\" -lt 16 ]"
c "300 halboffene Verbindungen mit Daten, FIN und falscher Bestätigung: keine bleibt in CLOSE-WAIT" "grep -q gesendet $T/halbfin.json && [ \"\$(grep -a '^TCP-WARTEND' $T/qemu.txt | tail -1 | tr -d '\r' | awk '{print \$2}')\" -lt 16 ]"
c "unmögliche Absender (0.0.0.0:0, Rundruf, das Ziel selbst) und Bruchstücke erreichen den geschlossenen UDP-Port nicht" "grep -q gesendet $T/absender.json && ! grep -aq UDP-ANGEKOMMEN $T/qemu.txt"
c "TCP mit falscher Prüfsumme (auch 0) bleibt ohne Antwort, mit richtiger kommt die SYN-ACK" "[ \"\$(j $T/summen.json 'd[\"syn_falsch\"],d[\"syn_null\"],d[\"syn_richtig\"]')\" = 'False False True' ]"
c "UDP mit falscher Prüfsumme oder Länge verworfen, mit richtiger und ohne (0) angekommen" "[ \"\$(grep -a '^SUMMEN-ANGEKOMMEN' $T/qemu.txt | tr -d '\r' | awk '{print \$2}' | sort | xargs)\" = 'ohne richtig' ]"
c "beschädigte Pakete werden gezählt" "[ \"\$(grep -a '^beschaedigt' $T/qemu.txt | tail -1 | tr -d '\r' | awk '{print \$2}')\" -ge 6 ]"
zahl() { grep -a "^$1" $T/qemu.txt | tail -1 | tr -d '\r' | awk '{print $2}'; }
c "Lauscher schließt mit 20 nicht angenommenen und 10 halboffenen Verbindungen: alle zurückgesetzt, keine bleibt" "[ \"\$(j $T/stau.json 'd[\"zurueckgesetzt\"]')\" = 20 ] && [ \"\$(zahl STAU-VORHER)\" = 31 ] && [ \"\$(zahl STAU-NACHHER)\" = 0 ]"
c "Ports des alten Verbunds (an): unter root unsichtbar, unter seinem Dienst (852) erreichbar" "grep -q fehler $T/verbund0.json && ! grep -aq '^VERBUND-0 ' $T/qemu.txt && grep -q '\"hallo\"' $T/verbund852.json && grep -aq '^VERBUND-852 udp' $T/qemu.txt"
c "nach dem Öffnen nur 8080 sichtbar" "[ \"\$(j $T/scan2.json 'd[\"tcp_offen\"]')\" = '[8080]' ]"
M1=$(grep -a MemFree $T/qemu.txt | head -1 | awk '{print $2}'); M2=$(grep -a MemFree $T/qemu.txt | tail -1 | awk '{print $2}')
c "Speicher stabil nach allen Angriffen (${M1} → ${M2} kB frei)" "[ -n '$M1' ] && [ -n '$M2' ] && [ \$(( $M1 - $M2 )) -lt 20000 ]"
c "Kern lebt und antwortet" "grep -aq KERN-42-LEBT $T/qemu.txt"
cat $T/summen.json; grep -a "beschaedigt" $T/qemu.txt | tail -1
grep -a "verworfen" $T/qemu.txt | tail -1; grep -a "^TCP-GESCHLOSSEN" $T/qemu.txt | tail -1
cat $T/zeiten.txt
echo "$ok bestanden, $fehl fehlgeschlagen"
if [ $fehl -eq 0 ]; then echo "ANGRIFF: ALLES OK"; else tail -30 $T/qemu.txt; echo "== Angreifer"; tail -5 "$T/angreifer.err"; echo "ANGRIFF: FEHLER"; exit 1; fi
