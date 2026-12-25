# Hilfen für chaos.sh: das Testnetz, der Server und die Geräte.
#
# Zwei getrennte Netze (Heimnetz 10.77.0.0/24, fremdes Netz 10.78.0.0/24); der Kontoserver mit dem Relais hängt in
# beiden. Geräte 1–4 im Heimnetz, Gerät 5 unterwegs (nur über das Relais). Jedes Gerät und der Server haben einen
# eigenen Netzraum, gehalten von einem schlafenden Prozess; Brücken und Kabel liegen im Netzraum des Tests. Am Rechner
# wird nichts angelegt, und alles ist weg, sobald die Prozesse enden.

declare -A RAUM=()          # Name (1–5, srv) → Prozess, der den Netzraum hält
PIDS=()                     # alles, was am Ende endet
RELAIS=/v1/verbund/relais
SERVER=http://10.77.0.100:8080
UEBERALL=10.79.0.1          # diese Adresse des Servers führt aus beiden Netzen zu ihm, wie eine öffentliche

in_raum() { local r=$1; shift; nsenter -t "${RAUM[$r]}" -n "$@"; }
# Für Dauerläufer im Hintergrund: ohne Zwischenschale, damit $! das Programm selbst ist und `kill -9` es trifft
als_raum() { local r=$1; shift; exec nsenter -t "${RAUM[$r]}" -n "$@"; }

raum_neu() { # name
  unshare -n sleep 100000 & RAUM[$1]=$!; PIDS+=($!)
  for _ in $(seq 100); do
    [ "$(readlink "/proc/${RAUM[$1]}/ns/net" 2>/dev/null)" != "$(readlink /proc/self/ns/net)" ] && return 0; sleep 0.02
  done
  echo "kein Netzraum für $1"; return 1
}

kabel() { # raum kabel gerät-im-raum brücke adresse
  ip link add "$2" type veth peer name "$3" netns "${RAUM[$1]}" && ip link set "$2" master "$4" up
  in_raum "$1" ip addr add "$5/24" dev "$3"; in_raum "$1" ip link set "$3" up; in_raum "$1" ip link set lo up
}

netz_auf() {
  ip link set lo up; ip link add heim type bridge && ip link add fern type bridge || return 1
  ip link set heim up; ip link set fern up
  for r in 1 2 3 4 5 srv; do raum_neu $r || return 1; done
  for i in 1 2 3 4; do kabel $i k$i e0 heim 10.77.0.$i || return 1; done
  kabel 5 k5 e0 fern 10.78.0.5 && kabel srv ks1 e1 heim 10.77.0.100 && kabel srv ks2 e2 fern 10.78.0.100 || return 1
  # der Rundruf braucht einen Weg für 255.255.255.255
  for i in 1 2 3 4 5; do in_raum $i ip route add default dev e0; done
  in_raum srv ip addr add $UEBERALL/32 dev lo
}

# Ein zweiter Anschluss ins fremde Netz, wie das Mobilfunknetz eines Telefons: er führt erst, wenn das Kabel ins
# Heimnetz ab ist
zweiter_weg() { # nummer
  kabel "$1" "m$1" e1 fern "10.78.0.$1" && in_raum "$1" ip route add default dev e1 metric 500 \
    && in_raum "$1" sysctl -qw net.ipv4.conf.all.ignore_routes_with_linkdown=1
}

# Leitung stören: 2 % verloren, 2 % verfälscht (die Prüfsumme rechnet der Empfänger auf veth nicht nach: kaputte Bytes
# kommen beim Verbund an), 5 % vertauscht, 25 ms ± 10 ms verspätet
stoeren() { in_raum "$1" tc qdisc add dev e0 root netem loss 2% corrupt 2% reorder 5% delay 25ms 10ms; }
ruhe() { in_raum "$1" tc qdisc del dev e0 root 2>/dev/null; true; }

server_start() {
  mkdir -p "$T/srv"
  als_raum srv env ULTRAOS_SECRET="$(printf '%064d' 7)" ULTRAOS_DB="$T/srv/db.sqlite" ULTRAOS_FILES="$T/srv/dateien" \
    ULTRAOS_BIND=0.0.0.0:8080 ULTRAOS_SERVER_NAME=10.77.0.100:8080 ULTRAOS_MAX_DEVICES=8 ULTRAOS_LOG=info \
    "$SRV" >> "$T/srv/log" 2>&1 & echo $! > "$T/srv/pid"; PIDS+=($!)
  for _ in $(seq 100); do in_raum srv curl -sf http://127.0.0.1:8080/v1/health >/dev/null && return 0; sleep 0.1; done
  echo "der Server startet nicht"; tail -5 "$T/srv/log"; return 1
}
server_kill() { toeten ultraos-server "$(cat "$T/srv/pid")"; }
server_stop() { server_kill; wait "$(cat "$T/srv/pid")" 2>/dev/null; true; }

sag() { local n=$1; shift; "$CHAOS" sag "$T/d$n" "$@"; }

# Ordner eines Geräts, die Aufgabe, und was um den Verbund herum steht (Bus, Starter, Helfer, Konto)
geraet_neu() { # nummer
  local d=$T/d$1
  mkdir -p "$d"/{state,inbox,share,jobs,konto}; printf '#!/bin/sh\nexec "%s" arbeit "$@"\n' "$CHAOS" > "$d/jobs/arbeit"
  chmod 755 "$d/jobs/arbeit"
}
umfeld() { # nummer
  "$CHAOS" geraet "$T/d$1" > "$T/d$1/umfeld.log" 2>&1 & PIDS+=($!)
  for _ in $(seq 100); do grep -q bereit "$T/d$1/umfeld.log" && return 0; sleep 0.05; done
  cat "$T/d$1/umfeld.log"; return 1
}

# Der Verbunddienst mit einem Aufpasser, der ihn wie ultar-init nach einem Absturz neu startet
dienst_start() { # nummer adresse-des-servers
  local d=$T/d$1 args
  args=(--bus "$d/bus/system.mesh" --state "$d/state" --inbox "$d/inbox" --share "$d/share" --jobs "$d/jobs"
    --name "geraet$1" --kind server --public-key-file "$d/schluessel.pub")
  [ -z "${2:-}" ] || args+=(--relay "ws://$2$RELAIS" --relay-token-file "$d/marke" --binding-file "$d/beglaubigung")
  [ "$(id -u)" != 0 ] || args+=(--allow-root)
  rm -f "$d/stopp"
  ( while [ ! -f "$d/stopp" ]; do
      als_raum "$1" "$MESH" "${args[@]}" >> "$d/log" 2>&1 & echo $! > "$d/pid"; wait $!; sleep 0.5
    done ) & echo $! > "$d/aufpasser"; PIDS+=($!)
}
# Beendet den Prozess nur, wenn er wirklich das genannte Programm ist, und zählt mit: ein Absturz, der keiner war, soll
# auffallen (chaos.sh prüft die Zahl)
toeten() { # programm pid
  [ "$(cat "/proc/$2/comm" 2>/dev/null)" = "${1:0:15}" ] || return 0
  kill -9 "$2" 2>/dev/null && echo "$1 $2" >> "$T/getoetet"; while [ -d "/proc/$2" ] && ! grep -q "^State:.Z" "/proc/$2/status" 2>/dev/null; do sleep 0.02; done
}
dienst_kill() { toeten ultar-mesh "$(cat "$T/d$1/pid")"; }
dienst_stop() {
  touch "$T/d$1/stopp"; local a; a=$(cat "$T/d$1/aufpasser")
  dienst_kill "$1"; for _ in $(seq 50); do lebt "$a" || return 0; sleep 0.1; done
}
lebt() { [ -d "/proc/$1" ] && ! grep -q "^State:.Z" "/proc/$1/status" 2>/dev/null; }
alles_aus() { # was übrig bleibt, beendet der äußere Lauf mit der Prozessgruppe
  for n in 1 2 3 4 5; do [ -d "$T/d$n" ] && touch "$T/d$n/stopp"; [ -f "$T/d$n/pid" ] && dienst_kill $n; done
  kill -9 "${PIDS[@]}" 2>/dev/null; true
}

warte() { # sekunden befehl… – bis er gelingt
  local bis=$(( $(date +%s) + $1 )); shift
  until "$@" >/dev/null 2>&1; do [ "$(date +%s)" -lt $bis ] || return 1; sleep 0.3; done
}
sieht() { sag "$1" geraete | grep -q "^geraet$2 [a-z0-9]* $3 $4$"; } # wer wen gekoppelt|fremd direkt|relais|weg

pruefe() { # datei n runden → genau n richtige, eindeutige Ergebnisse; die Kette wird hier selbst nachgerechnet
  python3 -I - "$@" <<'PY'
import sys, json, hashlib, os, multiprocessing
f, n, runden = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
def arbeit(i):
    h = hashlib.sha256(f"ultar-verbund/{i}".encode()).digest()
    for _ in range(runden): h = hashlib.sha256(h).digest()
    return h[:8].hex()
merk = os.path.join(os.path.dirname(f), f"erwartet-{n}-{runden}.json")
try: soll = json.load(open(merk))
except OSError:
    with multiprocessing.get_context("fork").Pool() as p: soll = p.map(arbeit, range(n))
    json.dump(soll, open(merk, "w"))
zeilen = [json.loads(z) for z in open(f) if z.startswith("{")]
if len(zeilen) != n: sys.exit(f"{len(zeilen)} Ergebnisse statt {n}")
if len({z["id"] for z in zeilen}) != n: sys.exit("doppelte Ergebnisse")
falsch = [z for z in zeilen if z["code"] != 0 or z["ausgabe"] != soll[int(z["id"].rsplit("-", 1)[1])]]
if falsch: sys.exit(f"{len(falsch)} falsch, z. B. {falsch[0]}")
je = {}
for z in zeilen: je[z["knoten"]] = je.get(z["knoten"], 0) + 1
print(" ".join(f"{k}:{v}" for k, v in sorted(je.items())))
PY
}

# Zählt, wie oft MARKE im Verkehr an den zwei Kabeln des Servers steht: „<Treffer> <gesehene Bytes>“
lauscher() { # marke stopp-datei
  in_raum srv python3 -I - "$@" <<'PY'
import socket, sys, os, select
marke, stopp = sys.argv[1].encode(), sys.argv[2]
dosen = []
for karte in ("e1", "e2"):
    s = socket.socket(socket.AF_PACKET, socket.SOCK_RAW, socket.ntohs(3)); s.bind((karte, 0)); dosen.append(s)
print("bereit", flush=True)
treffer = gesehen = 0
while not os.path.exists(stopp):
    for s in select.select(dosen, [], [], 0.2)[0]:
        rahmen = s.recv(70000); gesehen += len(rahmen); treffer += rahmen.count(marke)
print(treffer, gesehen, flush=True)
PY
}
