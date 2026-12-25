#!/bin/bash
# Release-Server (VPS), als root: Ultar-Konto über das Firmenportal fertig ausrollen (docs/archiv/PORTAL-KONTO.md,
# Abschnitt „Ausrollen“). Nichts hier baut: das Server-Bild kommt fertig vom Bauserver (docker load).
#
#   konto-portal.sh pruefen                      nur lesen: Schlüssel Portal ↔ Ultar-Server, Zustand, Zahlen, Preise
#   konto-portal.sh einspielen <bild>            neues Bild des Ultar-Servers, vorher Sicherung der Datenbank
#   konto-portal.sh helfer [--portal-schluessel] Anbieter-Schlüssel für den Helfer-Schlüssel ablegen (verdeckt);
#                                                anderes Modell: HELPER_MODEL_WANTED=<modell> davor
#   konto-portal.sh erzwingen [--trotzdem]       ULTRAOS_PORTAL_ENFORCE=1 (nur wenn kein unverbundenes Konto
#                                                in den letzten 30 Tagen benutzt wurde)
#   konto-portal.sh preis <vpn|anrufe|helfer> <monat|jahr> <Euro, z. B. 4,99>   Preis anlegen oder ändern
#   konto-portal.sh preise-zeigen                Ultar-Produkte und Preise im Portal
#   konto-portal.sh oeffentlich                  Ultar-Produkte mit Preis im Portal öffentlich schalten
#   konto-portal.sh zurueck                      letzte Änderung am Ultar-Server zurücknehmen (Einstellung; nach
#                                                „einspielen“ auch die Datenbank von vorher)
#
# Was dieses Skript am Ultar-Server ändert, steht nur in <Compose-Ordner>/docker-compose.override.yml (von hier
# erzeugt, aus /etc/ultar/konto-portal.env); die Compose-Datei selbst bleibt unverändert. Geheimnisse stehen nie
# in dieser Datei und nie in der Ausgabe.
set -euo pipefail

C=${ULTAR_CONTAINER:-ultar_server}
STATE=/etc/ultar/konto-portal.env
KEYDIR=/etc/ultar/helper
PORTAL_ENV=${PORTAL_ENV:-/etc/codecraft/server.env}
PORTAL_KEY_URL=${PORTAL_KEY_URL:-https://code-craft.tech/api/v1/public/ultar/account-key}
ULTAR_URL=${ULTAR_URL:-https://ultar.code-craft.tech}
MARK="# verwaltet von tools/release/vps/konto-portal.sh – nicht von Hand ändern"
CONTAINER_UID=10001 # Benutzer ultraos im Bild (deploy/Dockerfile)

say() { printf '%s\n' "$*"; }
die() { printf 'FEHLER: %s\n' "$*" >&2; exit 1; }
ok() { printf '  OK    %s\n' "$*"; }
bad() { printf '  NEIN  %s\n' "$*"; }

[ "$(id -u)" = 0 ] || die "als root ausführen"

label() {
  command -v docker >/dev/null || die "docker fehlt"
  docker inspect -f "{{index .Config.Labels \"$1\"}}" "$C"
}

compose() {
  local project wd files args=() f
  project=$(label com.docker.compose.project)
  wd=$(label com.docker.compose.project.working_dir)
  files=$(label com.docker.compose.project.config_files)
  [ -n "$project" ] && [ -d "$wd" ] || die "Container $C stammt nicht aus docker compose"
  IFS=, read -ra list <<<"$files"
  for f in "${list[@]}"; do
    [ "$(basename "$f")" = docker-compose.override.yml ] || args+=(-f "$f")
  done
  [ -f "$wd/docker-compose.override.yml" ] && args+=(-f "$wd/docker-compose.override.yml")
  if docker compose version >/dev/null 2>&1; then
    docker compose -p "$project" --project-directory "$wd" "${args[@]}" "$@"
  else
    command -v docker-compose >/dev/null || die "weder 'docker compose' noch docker-compose vorhanden"
    docker-compose -p "$project" --project-directory "$wd" "${args[@]}" "$@"
  fi
}

workdir() { label com.docker.compose.project.working_dir; }
service() { label com.docker.compose.service; }

# Zustand dieses Skripts (keine Geheimnisse): Bild, ENFORCE, Helfer
IMAGE="" ENFORCE="" HELPER=0 HELPER_MODEL=""
load_state() { # gelesen, nicht ausgeführt
  [ -f "$STATE" ] || return 0
  local k v
  while IFS='=' read -r k v; do
    v=${v#\'} v=${v%\'}
    case "$k" in
      IMAGE) IMAGE=$v ;; ENFORCE) ENFORCE=$v ;; HELPER) HELPER=$v ;; HELPER_MODEL) HELPER_MODEL=$v ;;
    esac
  done <"$STATE"
}
save_state() {
  install -d -m 0755 /etc/ultar
  umask 022
  cat >"$STATE" <<EOF
IMAGE='$IMAGE'
ENFORCE='$ENFORCE'
HELPER='$HELPER'
HELPER_MODEL='$HELPER_MODEL'
EOF
}

write_override() {
  local wd svc o
  wd=$(workdir) svc=$(service)
  o="$wd/docker-compose.override.yml"
  if [ -f "$o" ] && ! head -1 "$o" | grep -qF "$MARK"; then
    die "$o gibt es schon und stammt nicht von diesem Skript – erst von Hand zusammenführen"
  fi
  {
    say "$MARK"
    say "services:"
    say "  $svc:"
    [ -n "$IMAGE" ] && say "    image: $IMAGE"
    if [ -n "$ENFORCE" ] || [ "$HELPER" = 1 ]; then
      say "    environment:"
      [ -n "$ENFORCE" ] && say "      ULTRAOS_PORTAL_ENFORCE: \"$ENFORCE\""
      if [ "$HELPER" = 1 ]; then
        say "      ULTRAOS_HELPER_KEY_FILE: /run/ultar-helper/key"
        say "      ULTRAOS_HELPER_API: anthropic"
        [ -n "$HELPER_MODEL" ] && say "      ULTRAOS_HELPER_MODEL: \"$HELPER_MODEL\""
      fi
    fi
    if [ "$HELPER" = 1 ]; then
      say "    volumes:"
      say "      - $KEYDIR:/run/ultar-helper:ro"
    fi
  } >"$o.neu"
  mv -f "$o.neu" "$o"
}

wait_healthy() {
  local i st
  for i in $(seq 1 60); do
    st=$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}' "$C" 2>/dev/null || true)
    case "$st" in healthy | running) [ "$i" -gt 3 ] && return 0 ;; esac
    sleep 2
  done
  return 1
}

data_dir() {
  docker inspect -f '{{range .Mounts}}{{if eq .Destination "/var/lib/ultraos"}}{{.Source}}{{end}}{{end}}' "$C"
}

# Sicherung der Einstellung dieses Skripts; mit „db“ auch die Datenbank (bei gestopptem Dienst, also
# stimmig) – nur vor einem neuen Bild nötig (es hebt das Schema an, ein älteres Bild liest es nicht mehr).
backup() {
  local dir src wd
  dir=/root/ultar-backup-konto-$(date +%Y%m%d-%H%M%S)
  src=$(data_dir) wd=$(workdir)
  install -d -m 0700 "$dir"
  if [ -f "$STATE" ]; then cp -a "$STATE" "$dir/konto-portal.env"; fi
  if [ -f "$wd/docker-compose.override.yml" ]; then cp -a "$wd/docker-compose.override.yml" "$dir/"; fi
  docker inspect -f '{{.Config.Image}}' "$C" >"$dir/bild"
  if [ "${1:-}" = db ]; then
    [ -n "$src" ] && [ -f "$src/ultraos.sqlite" ] || die "Datenbank des Ultar-Servers nicht gefunden ($src)"
    compose stop "$(service)" >/dev/null
    cp -a "$src"/ultraos.sqlite* "$dir/"
  fi
  say "Sicherung: $dir" >&2
}

restart_checked() {
  compose up -d "$(service)" >/dev/null
  if wait_healthy; then ok "Ultar-Server läuft ($(docker inspect -f '{{.Config.Image}}' "$C"))"; else
    docker logs --tail 30 "$C" 2>&1 | sed 's/^/    /'
    die "Ultar-Server ist nicht gesund – 'konto-portal.sh zurueck' nimmt die Änderung zurück"
  fi
}

status_value() { # Zahl aus 'admin portal-status' (Zeilen name=wert)
  docker exec "$C" ultraos-server admin portal-status 2>/dev/null | sed -n "s/^$1=//p" | head -1
}

# ---- Portal-Datenbank (Preise)
psql_portal() {
  [ -f "$PORTAL_ENV" ] || die "$PORTAL_ENV fehlt (Portal-Server)"
  local url
  url=$(sed -n 's/^DATABASE_URL=//p' "$PORTAL_ENV" | head -1 | sed -e 's/^"//' -e 's/"$//')
  [ -n "$url" ] || die "DATABASE_URL fehlt in $PORTAL_ENV"
  PGAPPNAME=konto-portal psql "$url" -v ON_ERROR_STOP=1 -qAt "$@"
}

PRODUCT_vpn=00000000-0000-7000-8000-000000000121
PRODUCT_anrufe=00000000-0000-7000-8000-000000000122
PRODUCT_helfer=00000000-0000-7000-8000-000000000123

cmd_pruefen() {
  load_state
  say "== Portal ↔ Ultar-Server"
  local portal_key server_key enforce
  portal_key=$(curl -fsS --max-time 10 "$PORTAL_KEY_URL" | python3 -c 'import json,sys; print(json.load(sys.stdin)["public_key"])' 2>/dev/null || true)
  server_key=$(docker exec "$C" printenv ULTRAOS_PORTAL_PUBKEY 2>/dev/null || true)
  if [ -n "$portal_key" ] && [ "$portal_key" = "$server_key" ]; then ok "Schlüssel des Portals = ULTRAOS_PORTAL_PUBKEY"
  elif [ -z "$portal_key" ]; then bad "Portal-Schlüssel nicht abrufbar ($PORTAL_KEY_URL)"
  else bad "ULTRAOS_PORTAL_PUBKEY passt NICHT zum Schlüssel des Portals"; fi
  enforce=$(docker exec "$C" printenv ULTRAOS_PORTAL_ENFORCE 2>/dev/null || echo "(nicht gesetzt = 1)")
  say "  ULTRAOS_PORTAL_ENFORCE = $enforce"
  if curl -fsS --max-time 10 -o /dev/null "$ULTAR_URL/v1/health"; then ok "$ULTAR_URL/v1/health"; else bad "$ULTAR_URL/v1/health"; fi
  say "== Ultar-Server (Bild $(docker inspect -f '{{.Config.Image}}' "$C"))"
  if docker exec "$C" ultraos-server admin portal-status >/tmp/konto-portal.$$ 2>&1; then
    sed 's/^/  /' /tmp/konto-portal.$$
  else
    bad "'admin portal-status' fehlt – das Bild ist älter als der Stand mit Geräte-Befehlen und Helfer-Schlüssel"
  fi
  rm -f /tmp/konto-portal.$$
  if docker exec "$C" sh -c 'test -r "${ULTRAOS_HELPER_KEY_FILE:-/nonexistent}"' 2>/dev/null; then
    ok "Helfer-Schlüssel: Anbieter-Schlüssel lesbar (Modell: ${HELPER_MODEL:-Standard des Servers})"
  else
    bad "Helfer-Schlüssel: kein Anbieter-Schlüssel (→ konto-portal.sh helfer)"
  fi
  if [ -f "$PORTAL_ENV" ] && command -v psql >/dev/null; then cmd_preise_zeigen; fi
}

cmd_einspielen() {
  local image=${1:-}
  [ -n "$image" ] || die "Aufruf: konto-portal.sh einspielen <bild>, z. B. kmcodecraft/ultraos-server:konto-1a2b3c4"
  [[ "$image" =~ ^[a-z0-9][a-z0-9./_-]*:[A-Za-z0-9._-]+$ ]] || die "Bildname: name:tag"
  docker image inspect "$image" >/dev/null 2>&1 || die "Bild $image ist nicht geladen (docker load < datei.tar.gz)"
  load_state
  backup db
  IMAGE=$image
  save_state
  write_override
  restart_checked
  docker exec "$C" ultraos-server admin portal-status | sed 's/^/  /'
}

cmd_helfer() {
  load_state
  local key=""
  if [ "${1:-}" = --portal-schluessel ]; then
    key=$(sed -n 's/^ANTHROPIC_API_KEY=//p' "$PORTAL_ENV" 2>/dev/null | head -1 | sed -e 's/^"//' -e 's/"$//')
    [ -n "$key" ] || die "ANTHROPIC_API_KEY fehlt in $PORTAL_ENV"
  else
    say "Anthropic-Schlüssel für den Helfer-Schlüssel (am besten ein eigener mit Ausgabengrenze; Eingabe unsichtbar):"
    IFS= read -rs key
    say ""
  fi
  key=$(printf '%s' "$key" | tr -d '\r\n[:space:]')
  case "$key" in sk-ant-*) ;; *) die "das sieht nicht wie ein Anthropic-Schlüssel aus (sk-ant-…)" ;; esac
  install -d -m 0750 -o root -g "$CONTAINER_UID" "$KEYDIR"
  (umask 077; printf '%s' "$key" >"$KEYDIR/key.neu")
  chown root:"$CONTAINER_UID" "$KEYDIR/key.neu"
  chmod 0440 "$KEYDIR/key.neu"
  mv -f "$KEYDIR/key.neu" "$KEYDIR/key"
  unset key
  HELPER=1
  HELPER_MODEL=${HELPER_MODEL_WANTED:-$HELPER_MODEL}
  [[ -z "$HELPER_MODEL" || "$HELPER_MODEL" =~ ^[a-z0-9][a-z0-9.-]*$ ]] || die "Modellname ungültig"
  backup
  save_state
  write_override
  restart_checked
  if docker exec "$C" test -r /run/ultar-helper/key; then ok "Anbieter-Schlüssel im Container lesbar"; else die "Schlüssel im Container nicht lesbar"; fi
  if docker logs --since 2m "$C" 2>&1 | grep -q 'ULTRAOS_HELPER'; then
    docker logs --since 2m "$C" 2>&1 | grep 'ULTRAOS_HELPER' | sed 's/^/    /'
    die "der Server hat eine Helfer-Einstellung verworfen (siehe oben)"
  fi
}

cmd_erzwingen() {
  load_state
  local in_use
  in_use=$(status_value unlinked_in_use)
  [ -n "$in_use" ] || die "'admin portal-status' fehlt – zuerst das neue Bild einspielen"
  if [ "$in_use" != 0 ] && [ "${1:-}" != --trotzdem ]; then
    die "$in_use nicht verbundene Konten wurden in den letzten 30 Tagen benutzt – sie wären abgeschaltet, bis sie verbunden sind. Erst die Geräte aktualisieren (oder mit --trotzdem)."
  fi
  backup
  ENFORCE=1
  save_state
  write_override
  restart_checked
  [ "$(docker exec "$C" printenv ULTRAOS_PORTAL_ENFORCE)" = 1 ] && ok "ULTRAOS_PORTAL_ENFORCE=1 aktiv"
}

cmd_zurueck() {
  local last src wd
  last=$(find /root -maxdepth 1 -type d -name 'ultar-backup-konto-*' ! -name '*.zurueckgenommen' | sort | tail -1)
  [ -n "$last" ] || die "keine Sicherung von diesem Skript gefunden"
  say "Zurück auf: $last"
  src=$(data_dir) wd=$(workdir)
  if [ -f "$last/ultraos.sqlite" ]; then
    # vor einem neuen Bild gesichert: auch die Datenbank (was seitdem geschrieben wurde, geht verloren)
    compose stop "$(service)" >/dev/null
    cp -a "$last"/ultraos.sqlite* "$src/"
    for f in "$src"/ultraos.sqlite-wal "$src"/ultraos.sqlite-shm; do
      [ -e "$last/$(basename "$f")" ] || rm -f "$f"
    done
  fi
  if [ -f "$last/konto-portal.env" ]; then cp -a "$last/konto-portal.env" "$STATE"; else rm -f "$STATE"; fi
  if [ -f "$last/docker-compose.override.yml" ]; then cp -a "$last/docker-compose.override.yml" "$wd/"; else rm -f "$wd/docker-compose.override.yml"; fi
  restart_checked
  mv "$last" "$last.zurueckgenommen"
}

cmd_preis() {
  local what=${1:-} period=${2:-} euro=${3:-} product grant billing code name cents
  case "$what" in
    vpn) product=$PRODUCT_vpn grant=feature:vpn ;;
    anrufe) product=$PRODUCT_anrufe grant=feature:calls ;;
    helfer) product=$PRODUCT_helfer grant=feature:helper ;;
    *) die "Aufruf: konto-portal.sh preis <vpn|anrufe|helfer> <monat|jahr> <Euro>" ;;
  esac
  case "$period" in
    monat) billing=monthly code=monat name='{"de":"1 Monat","en":"1 month","ar":"شهر واحد"}' ;;
    jahr) billing=yearly code=jahr name='{"de":"1 Jahr","en":"1 year","ar":"سنة واحدة"}' ;;
    *) die "Zeitraum: monat oder jahr" ;;
  esac
  [[ "$euro" =~ ^[0-9]{1,5}([.,][0-9]{1,2})?$ ]] || die "Betrag in Euro, z. B. 4,99"
  cents=$(python3 -c 'import sys; from decimal import Decimal; print(int(Decimal(sys.argv[1].replace(",", "."))*100))' "$euro")
  psql_portal -v product="$product" -v code="$code" -v name="$name" -v billing="$billing" \
    -v cents="$cents" -v grant="$grant" <<'SQL'
INSERT INTO product_prices (id, product_id, code, name, billing, amount_cents, currency, ultar_grant, is_active, sort)
VALUES (gen_random_uuid(), :'product', :'code', :'name'::jsonb, :'billing', :cents, 'EUR', :'grant', true,
        CASE :'billing' WHEN 'monthly' THEN 1 ELSE 2 END)
ON CONFLICT (product_id, code) DO UPDATE
   SET amount_cents = EXCLUDED.amount_cents, billing = EXCLUDED.billing, name = EXCLUDED.name,
       ultar_grant = EXCLUDED.ultar_grant, is_active = true;
SQL
  ok "Preis $what/$period: $euro EUR (Freischaltung $grant)"
}

cmd_preise_zeigen() {
  say "== Portal: Ultar-Produkte und Preise"
  psql_portal -F ' | ' <<SQL | sed 's/^/  /'
SELECT p.sku, CASE WHEN p.is_public THEN 'öffentlich' ELSE 'versteckt' END,
       coalesce(pp.code || ' ' || pp.billing || ' ' || (pp.amount_cents / 100.0)::numeric(12,2)::text || ' ' || pp.currency
                || CASE WHEN pp.is_active THEN '' ELSE ' (aus)' END, 'kein Preis')
  FROM products p LEFT JOIN product_prices pp ON pp.product_id = p.id AND pp.ultar_grant IS NOT NULL
 WHERE p.id IN ('$PRODUCT_vpn', '$PRODUCT_anrufe', '$PRODUCT_helfer')
 ORDER BY p.sort, pp.sort;
SQL
}

cmd_oeffentlich() {
  psql_portal <<SQL | sed 's/^/  öffentlich: /'
UPDATE products p SET is_public = true
 WHERE p.id IN ('$PRODUCT_vpn', '$PRODUCT_anrufe', '$PRODUCT_helfer')
   AND EXISTS (SELECT 1 FROM product_prices pp WHERE pp.product_id = p.id AND pp.is_active AND pp.ultar_grant IS NOT NULL)
RETURNING p.sku;
SQL
  cmd_preise_zeigen
}

case "${1:-}" in
  pruefen) cmd_pruefen ;;
  einspielen) shift; cmd_einspielen "$@" ;;
  helfer) shift; cmd_helfer "$@" ;;
  erzwingen) shift; cmd_erzwingen "$@" ;;
  zurueck) cmd_zurueck ;;
  preis) shift; cmd_preis "$@" ;;
  preise-zeigen) cmd_preise_zeigen ;;
  oeffentlich) cmd_oeffentlich ;;
  *) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
