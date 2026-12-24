#!/usr/bin/env bash
# Den Ultar-Server mit einem Befehl ausrollen oder aktualisieren – als root auf dem Server (DEPLOY.md, „Ausrollen“):
#   ausrollen.sh <bild.tar.gz | name:tag>   Container ultar_server (docker compose): fertiges Bild laden und einspielen
#                                           (konto-portal.sh: Sicherung der Datenbank, Neustart, Prüfung)
#   ausrollen.sh                            Dienst unter systemd: aus diesem Stand bauen, oder BIN=<fertiges Programm>
# Danach laufen die nächtliche Sicherung und die Überwachung als Zeitgeber, und jede läuft einmal zur Probe.
# Wird der neue Server nicht gesund, steht der alte wieder da, mit der Datenbank von vorher. Ein zweiter Aufruf ist
# ein Update. Letzte Zeile: „AUSROLLEN: ALLES OK“, „AUSROLLEN: OK, mit Befund …“ (läuft, die Wache nennt etwas) oder
# „AUSROLLEN: FEHLER (…)“. WURZEL=<Ordner>: alles unter diesem Ordner (nur für test-betrieb.sh).
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd); W=${WURZEL:-}
KONTO_PORTAL=${KONTO_PORTAL:-$D/../../../tools/release/vps/konto-portal.sh}
C=${ULTAR_CONTAINER:-ultar_server}; ORT=${ULTRAOS_ORT:-127.0.0.1:8080}
fehler() { echo "AUSROLLEN: FEHLER ($*)"; exit 1; }
[ -n "$W" ] || [ "$(id -u)" = 0 ] || fehler "als root ausführen"

container() { # <bild>
  [ -f "$KONTO_PORTAL" ] || fehler "konto-portal.sh fehlt ($KONTO_PORTAL)"
  local bild=$1
  if [ -f "$bild" ]; then
    bild=$(docker load -i "$1" | sed -n 's/^Loaded image: //p' | tail -1)
    [ -n "$bild" ] || fehler "kein Bild in $1"
  fi
  if ! bash "$KONTO_PORTAL" einspielen "$bild"; then
    bash "$KONTO_PORTAL" zurueck || fehler "$bild läuft nicht, und der alte Stand kam nicht zurück: konto-portal.sh zurueck"
    fehler "$bild läuft nicht, der alte Stand läuft wieder"
  fi
  local daten; daten=$(docker inspect -f '{{range .Mounts}}{{if eq .Destination "/var/lib/ultraos"}}{{.Source}}{{end}}{{end}}' "$C")
  [ -n "$daten" ] || fehler "Datenordner des Containers $C nicht gefunden"
  betrieb "docker exec $C ultraos-server admin" "$daten/sicherungen"
}

gesund() { for _ in $(seq 40); do curl -sf "http://$ORT/v1/health" > /dev/null && return 0; sleep 0.5; done; return 1; }

dienst() {
  local prog=$W/usr/local/bin/ultraos-server daten=$W/var/lib/ultraos davor
  if [ -z "${BIN:-}" ]; then
    (cd "$D/.." && cargo build --release --locked) || fehler Bau
    BIN=$D/../target/release/ultraos-server
  fi
  install -Dm755 "$D/ultraos-admin" "$W/usr/local/bin/ultraos-admin"
  davor=vor-update-$(date +%Y-%m-%d_%H%M%S)
  if [ -f "$daten/ultraos.sqlite" ]; then # mit dem neuen Programm: es sichert, ohne umzustellen, das alte kann es vielleicht nicht
    install -Dm755 "$BIN" "$prog.neu"; [ ! -f "$prog" ] || cp -p "$prog" "$prog.alt"
    PROGRAMM=$prog.neu "$W/usr/local/bin/ultraos-admin" backup "/var/lib/ultraos/$davor" || fehler "Sicherung vor dem Update"
  fi
  if BIN=$BIN bash "$D/install.sh"; then
    betrieb "$W/usr/local/bin/ultraos-admin" "$daten/sicherungen"; return
  fi
  [ -d "$daten/$davor" ] && [ -f "$prog.alt" ] || fehler "der Server startet nicht (journalctl -u ultraos)"
  systemctl stop ultraos.service || true
  mkdir "$daten/$davor/verworfen"; mv "$daten"/ultraos.sqlite* "$daten/$davor/verworfen/"
  "$W/usr/local/bin/ultraos-admin" restore "/var/lib/ultraos/$davor" || fehler "Rückspielen aus $daten/$davor"
  mv "$prog.alt" "$prog"; systemctl start ultraos.service
  gesund || fehler "auch der alte Stand startet nicht (Sicherung: $daten/$davor)"
  fehler "der neue Server wurde nicht gesund, der alte läuft wieder (Datenbank des Versuchs: $daten/$davor/verworfen)"
}

betrieb() { # <Verwaltungsbefehl> <Ordner der Sicherungen auf diesem Rechner>: Zeitgeber einrichten und einmal laufen lassen
  local f e=$W/etc/ultraos/betrieb.env
  for f in ultraos-wache ultraos-sicherung; do
    install -Dm755 "$D/$f" "$W/usr/local/bin/$f"
    install -Dm644 "$D/$f.service" "$W/etc/systemd/system/$f.service"
    install -Dm644 "$D/$f.timer" "$W/etc/systemd/system/$f.timer"
  done
  mkdir -p "$W/etc/ultraos"
  if [ ! -f "$e" ]; then # was der Betreiber eingestellt hat, bleibt
    printf '%s\n' "# Überwachung und Sicherung des Ultar-Servers (deploy/ultraos-wache, deploy/ultraos-sicherung)" "ADMIN=\"$1\"" \
      "SICHERUNGEN=/var/lib/ultraos/sicherungen" "SICHERUNGEN_HIER=$2" "OEFFENTLICH=${OEFFENTLICH-https://ultar.code-craft.tech}" \
      "# MELDEN=/pfad/zum/befehl    # bekommt neue Befunde auf der Eingabe" "# BRINGEN=/pfad/zum/befehl   # bringt eine Sicherung außer Haus" > "$e"
  fi
  systemctl daemon-reload; systemctl enable --now ultraos-wache.timer ultraos-sicherung.timer > /dev/null
  systemctl start ultraos-sicherung.service || fehler "erste Sicherung (journalctl -u ultraos-sicherung)"
  if BETRIEB=$e ZUSTAND=$W/var/lib/ultraos-wache "$W/usr/local/bin/ultraos-wache"; then echo "AUSROLLEN: ALLES OK"
  else echo "AUSROLLEN: OK, mit Befund (siehe WACHE oben)"; fi
}

if [ $# -ge 1 ]; then container "$1"; elif docker inspect "$C" > /dev/null 2>&1; then
  fehler "hier läuft der Container $C: ausrollen.sh <bild.tar.gz | name:tag>"
else dienst; fi
