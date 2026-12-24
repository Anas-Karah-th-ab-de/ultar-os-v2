#!/usr/bin/env bash
# Prüft das Ausrollen und den Betrieb (ausrollen.sh, install.sh, ultraos-sicherung, ultraos-wache) mit dem echten
# Server in einem eigenen Ordner, ohne root: systemd, docker und konto-portal.sh sind Attrappen, die Programme, die
# Datenbank, die Sicherungen und das Zertifikat echt. BIN=<ultraos-server>, sonst wird gebaut. Letzte Zeile:
# „BETRIEB: ALLES OK“. Nicht darin: ein echtes systemd, ein echter Container, Caddy.
set -uo pipefail
D=$(cd "$(dirname "$0")" && pwd); T=$(mktemp -d "${TMPDIR:-/tmp}/ultraos-betrieb.XXXXXX")
if [ -z "${BIN:-}" ]; then (cd "$D/.." && cargo build --release --locked) || exit 1; BIN=$D/../target/release/ultraos-server; fi
BIN=$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")
trap 'kill $(cat "$T"/*.pid 2>/dev/null) 2>/dev/null; rm -rf "$T"' EXIT
frei() { python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }
export T WURZEL=$T/w ULTRAOS_ORT=127.0.0.1:$(frei) STATUS=127.0.0.1:$(frei)
export OEFFENTLICH=http://$ULTRAOS_ORT LANG=de_DE.UTF-8 BETRIEB=$T/w/etc/ultraos/betrieb.env ZUSTAND=$T/zustand
unset LC_ALL; mkdir -p "$T/attrappen" "$WURZEL/var/lib"; export PATH=$T/attrappen:$PATH; fehl=0
gut() { echo "ok    $*"; }; schlecht() { echo "FEHLT $*"; fehl=$((fehl+1)); return 1; }
soll() { local was=$1; shift; if "$@"; then gut "$was"; else schlecht "$was"; fi; }

cat > "$T/attrappen/systemd-run" <<'A'
#!/usr/bin/env bash
umgebung=(ULTRAOS_STATUS_BIND="$STATUS")
while [ $# -gt 0 ]; do case "$1" in -E) umgebung+=("${2//\/var\/lib/$WURZEL/var/lib}"); shift 2 ;; -p) shift 2 ;; --*) shift ;; *) break ;; esac; done
w=(); for a in "$@"; do case "$a" in /var/lib/*|/usr/local/*) a=$WURZEL$a ;; esac; w+=("$a"); done
exec env "${umgebung[@]}" "${w[@]}"
A
cat > "$T/attrappen/systemctl" <<'A'
#!/usr/bin/env bash
echo "systemctl $*" >> "$T/systemctl.log"
halt() { [ ! -f "$T/server.pid" ] || { kill "$(cat "$T/server.pid")" 2>/dev/null; while kill -0 "$(cat "$T/server.pid")" 2>/dev/null; do sleep 0.05; done; rm -f "$T/server.pid"; }; }
case "$*" in
  "stop ultraos.service") halt ;;
  "start ultraos.service"|"restart ultraos.service") halt; mkdir -p "$WURZEL/var/lib/ultraos"
    e=(); while IFS= read -r z; do e+=("${z//\/var\/lib/$WURZEL/var/lib}"); done < <(sed -n 's/^Environment=//p' "$WURZEL/etc/systemd/system/ultraos.service")
    env "${e[@]}" $(cat "$WURZEL/etc/ultraos/secret.env") ULTRAOS_BIND="$ULTRAOS_ORT" ULTRAOS_STATUS_BIND="$STATUS" \
      "$WURZEL/usr/local/bin/ultraos-server" >> "$T/server.log" 2>&1 & echo $! > "$T/server.pid" ;;
  "start ultraos-sicherung.service") exec "$WURZEL/usr/local/bin/ultraos-sicherung" ;;
esac
A
printf '#!/bin/sh\ntail -5 "$T/server.log"\n' > "$T/attrappen/journalctl"
printf '#!/bin/sh\nexit 1\n' > "$T/attrappen/docker"
chmod 755 "$T"/attrappen/*
# das Urteil hängt nicht daran, wie voll die Platte des Prüfrechners ist
urteil() { grep -q "^AUSROLLEN: ALLES OK" "$1" || { grep -q "^AUSROLLEN: OK, mit Befund" "$1" && [ "$(grep -c ' FEHLER ' "$1")" = 1 ] && grep -q "wenig Platz" "$1"; }; }
konto() { curl -s "http://$ULTRAOS_ORT/v1/account/$1" -H 'content-type: application/json' -d '{"username":"anna","password":"password-123"}' | grep -q '"token"'; }

echo "== Erste Einrichtung"
BIN=$BIN bash "$D/ausrollen.sh" > "$T/1.log" 2>&1
soll "eingerichtet, Sicherung und Wache liefen" urteil "$T/1.log" || cat "$T/1.log"
soll "beide Zeitgeber sind eingeschaltet" grep -q "enable --now ultraos-wache.timer ultraos-sicherung.timer" "$T/systemctl.log"
soll "ein Konto entsteht" konto register

echo "== Update"
geheim=$(cat "$WURZEL/etc/ultraos/secret.env"); echo "ZERT_TAGE=9" >> "$BETRIEB"; sleep 1
BIN=$BIN bash "$D/ausrollen.sh" > "$T/2.log" 2>&1
soll "Update" urteil "$T/2.log" || cat "$T/2.log"
soll "das Konto ist noch da" konto login
soll "davor wurde gesichert" test -f "$(echo "$WURZEL"/var/lib/ultraos/vor-update-*/backup.json)"
soll "Token-Schlüssel und Einstellungen bleiben" test "$geheim" = "$(cat "$WURZEL/etc/ultraos/secret.env")" -a -n "$(grep ZERT_TAGE=9 "$BETRIEB")"

echo "== Ein kaputter neuer Server: zerstört die Datenbank und startet nicht"
printf '#!/bin/sh\n[ "$1" != admin ] || exec "%s" "$@"\necho kaputt > "$ULTRAOS_DB"; rm -f "$ULTRAOS_DB"-*; exit 1\n' "$BIN" > "$T/kaputt"; chmod 755 "$T/kaputt"; sleep 1
BIN=$T/kaputt bash "$D/ausrollen.sh" > "$T/3.log" 2>&1; rc=$?
soll "gemeldet und mit Fehler beendet" test $rc = 1 -a -n "$(grep "der neue Server wurde nicht gesund, der alte läuft wieder" "$T/3.log")" || cat "$T/3.log"
soll "der alte Server läuft mit der Datenbank von vorher" konto login

echo "== Sicherungen"
echo "BEHALTEN=2" >> "$BETRIEB"
for i in 1 2 3; do sleep 1; "$WURZEL/usr/local/bin/ultraos-sicherung" > "$T/s$i.log" 2>&1 || cat "$T/s$i.log"; done
soll "es bleiben zwei" test "$(ls "$WURZEL/var/lib/ultraos/sicherungen" | wc -l)" = 2
neu=$(ls -d "$WURZEL"/var/lib/ultraos/sicherungen/* | tail -1)
soll "die letzte ist ganz" "$WURZEL/usr/local/bin/ultraos-admin" backup-check "/var/lib/ultraos/sicherungen/$(basename "$neu")"
printf '#!/bin/sh\necho "$1" > "$T/gebracht"; exit ${BRINGT:-0}\n' > "$T/bringt"; chmod 755 "$T/bringt"; echo "BRINGEN=$T/bringt" >> "$BETRIEB"; sleep 1
soll "der Befehl für außer Haus bekommt den Ordner" "$WURZEL/usr/local/bin/ultraos-sicherung"
soll "… und es ist die neue" test -f "$(cat "$T/gebracht")/backup.json"
sleep 1; BRINGT=1 "$WURZEL/usr/local/bin/ultraos-sicherung" > "$T/s4.log" 2>&1
soll "kommt sie nicht hinaus, ist es ein Fehler" grep -q "SICHERUNG: FEHLER (nicht außer Haus" "$T/s4.log"

echo "== Wache"
printf '#!/bin/sh\ncat >> "$T/meldungen"\n' > "$T/meldet"; chmod 755 "$T/meldet"; echo "MELDEN=$T/meldet" >> "$BETRIEB"
wache() { "$WURZEL/usr/local/bin/ultraos-wache" > "$T/w.log" 2>&1; }
meldungen() { wc -l 2>/dev/null < "$T/meldungen" || echo 0; }
wache; wache; vorher=$(meldungen)
soll "der laufende Server antwortet mit Zahlen" grep -Eq "^WACHE server +(OK .*Antworten in 5 min|FEHLER .*wenig Platz)" "$T/w.log"
systemctl stop ultraos.service; wache
soll "ein stehender Server: Befund innen und außen" test "$(grep -Ec '^WACHE (server|aussen) +FEHLER' "$T/w.log")" = 2
soll "beim ersten Mal noch keine Meldung" test "$(meldungen)" = "$vorher"
wache; wache; soll "beim zweiten Mal genau eine" grep -q "Der Server antwortet nicht" "$T/meldungen"
nach=$(meldungen); wache; soll "… und keine zweite" test "$(meldungen)" = "$nach"
systemctl start ultraos.service; sleep 1; wache; wache
soll "wieder in Ordnung wird auch gemeldet" test "$(meldungen)" -gt "$nach"
touch -d "3 days ago" "$WURZEL"/var/lib/ultraos/sicherungen/*/backup.json; wache
soll "eine alte Sicherung ist ein Befund" grep -Eq "^WACHE sicherung +FEHLER" "$T/w.log"
zert() { # <Tage>: Server mit einem Zertifikat, das so lange gilt; danach die Zeile der Wache
  local p; p=$(frei); openssl req -x509 -newkey rsa:2048 -nodes -keyout "$T/k" -out "$T/z" -days "$1" -subj /CN=localhost 2>/dev/null
  openssl s_server -accept "$p" -key "$T/k" -cert "$T/z" -quiet > /dev/null 2>&1 & echo $! > "$T/tls.pid"; sleep 1
  BETRIEB=/dev/null ADMIN=true SICHERUNGEN_HIER="" OEFFENTLICH=https://localhost:$p "$WURZEL/usr/local/bin/ultraos-wache" | grep "^WACHE zertifikat"; kill "$(cat "$T/tls.pid")"
}
soll "Zertifikat, noch 60 Tage" grep -q " OK .*gültig bis" <<< "$(zert 60)"
soll "Zertifikat, noch 5 Tage" grep -q " FEHLER .*läuft ab" <<< "$(zert 5)"

echo "== Container (Attrappe)"
cat > "$T/attrappen/docker" <<'A'
#!/usr/bin/env bash
echo "docker $*" >> "$T/docker.log"
case "$1" in load) echo "Loaded image: ultraos-server:neu" ;; inspect) echo "$WURZEL/var/lib/ultraos" ;;
  exec) shift 3; exec "$WURZEL/usr/local/bin/ultraos-admin" "${@:2}" ;; esac
A
printf '#!/bin/sh\necho "$*" >> "$T/portal.log"; [ "$1" != einspielen ] || [ "$2" != ultraos-server:schlecht ]\n' > "$T/portal"
echo bild > "$T/bild.tar.gz"; rm "$BETRIEB"; sleep 1
KONTO_PORTAL=$T/portal bash "$D/ausrollen.sh" "$T/bild.tar.gz" > "$T/c.log" 2>&1
soll "Bild geladen, eingespielt, Betrieb eingerichtet" urteil "$T/c.log" || cat "$T/c.log"
soll "… mit dem Bild aus der Datei" grep -qx "einspielen ultraos-server:neu" "$T/portal.log"
soll "… und der Verwaltung im Container" grep -q '^ADMIN="docker exec ultar_server ultraos-server admin"' "$BETRIEB"
KONTO_PORTAL=$T/portal bash "$D/ausrollen.sh" ultraos-server:schlecht > "$T/c2.log" 2>&1; rc=$?
soll "ein Bild, das nicht läuft: der alte Stand zurück" test $rc = 1 -a "$(tail -1 "$T/portal.log")" = zurueck
bash "$D/ausrollen.sh" > "$T/c3.log" 2>&1; soll "wo ein Container läuft, wird kein Dienst daneben gesetzt" grep -q "hier läuft der Container" "$T/c3.log"
if [ $fehl = 0 ]; then echo "BETRIEB: ALLES OK"; else echo "BETRIEB: $fehl FEHLER"; exit 1; fi
