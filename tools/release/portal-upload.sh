#!/bin/bash
# Lädt ein mit pack-upload.sh gepacktes ZIP ins Firmenportal hoch (für Agenten und Skripte; Menschen können auch die
# Portal-Seite nehmen) und fragt den Stand ab. Signiert wird erst, wenn ein Admin mit 2FA freigibt – das kann dieses
# Skript nicht und soll es nicht können (docs/archiv/integration/portal-publish.md, „Agent“).
#
#   bash tools/release/portal-upload.sh upload <apps|update|components> <zip> "<Titel>" "<Beschreibung>"
#   bash tools/release/portal-upload.sh status <build-id>
#   bash tools/release/portal-upload.sh wait   <build-id>     wartet bis veröffentlicht/abgelehnt/fehlgeschlagen
#   bash tools/release/portal-upload.sh list
#   bash tools/release/portal-upload.sh signatures <build-id> <zielordner>
#
# Token: $ULTAR_PORTAL_TOKEN oder die Datei $ULTAR_PORTAL_TOKEN_FILE (Vorgabe ~/.config/ultar/portal-token, 0600).
# Portal: $ULTAR_PORTAL_URL (Vorgabe https://code-craft.tech).
# Exit: 0 ok · 1 Fehler · 2 Prüfung fehlgeschlagen / abgelehnt / Veröffentlichung fehlgeschlagen
set -euo pipefail
URL=${ULTAR_PORTAL_URL:-https://code-craft.tech}
fail() { echo "PORTAL-UPLOAD: FEHLER ($*)" >&2; exit 1; }
command -v curl >/dev/null || fail "curl fehlt"
command -v python3 >/dev/null || fail "python3 fehlt"
TOKEN=${ULTAR_PORTAL_TOKEN:-}
if [ -z "$TOKEN" ]; then
  F=${ULTAR_PORTAL_TOKEN_FILE:-$HOME/.config/ultar/portal-token}
  [ -r "$F" ] || fail "kein Token: ULTAR_PORTAL_TOKEN setzen oder $F anlegen"
  TOKEN=$(tr -d ' \r\n' <"$F")
fi
AUTH="authorization: Bearer $TOKEN"

# Ausgabe eines Builds kurz zusammenfassen (JSON von stdin)
summary() {
  python3 -c '
import json, sys
b = json.load(sys.stdin)
if "id" not in b:
    print("Antwort:", json.dumps(b, ensure_ascii=False)); sys.exit(1)
print("id=%s status=%s art=%s titel=%r" % (b["id"], b["status"], b["kind"], b["title"]))
if b.get("status") == "invalid": print("Prüfung:", b.get("check_log", "").strip()[-2000:])
if b.get("decision_note"): print("Entscheidung:", b["decision_note"])
if b.get("publish_log") and b["status"] in ("failed", "published"): print("Protokoll:", b["publish_log"].strip()[-2000:])
if b.get("signatures"): print("Signaturen:", " ".join(b["signatures"]))
'
}
# Abfrage; wiederholt nur bei Netz- und Serverfehlern, 401/403/404 sofort als Fehler
get() {
  local out code
  out=$(mktemp)
  code=$(curl -sS --retry 5 --retry-connrefused --max-time 120 -o "$out" -w '%{http_code}' -H "$AUTH" "$URL$1") || { rm -f "$out"; fail "Verbindung"; }
  case $code in
    2??) cat "$out"; rm -f "$out" ;;
    401) rm -f "$out"; fail "Token ungültig, gesperrt oder abgelaufen" ;;
    403) rm -f "$out"; fail "dem Konto fehlt das Recht „Ultar OS: Builds hochladen“" ;;
    404) rm -f "$out"; fail "nicht gefunden: $1" ;;
    *) rm -f "$out"; fail "HTTP $code bei $1" ;;
  esac
}

case "${1:-}" in
upload)
  [ $# -eq 5 ] || fail "upload <apps|update|components> <zip> <titel> <beschreibung>"
  KIND=$2 ZIP=$3 TITLE=$4 NOTES=$5
  [[ $KIND =~ ^(apps|update|components)$ ]] || fail "Art: apps, update oder components"
  [ -f "$ZIP" ] || fail "$ZIP fehlt"
  [ ${#TITLE} -ge 3 ] || fail "Titel zu kurz"
  [ ${#NOTES} -ge 10 ] || fail "Beschreibung zu kurz – was ist neu, was wurde getestet?"
  echo "PORTAL-UPLOAD: lade $(basename "$ZIP") ($(stat -c %s "$ZIP") Bytes) hoch …" >&2
  OUT=$(mktemp); trap 'rm -f "$OUT"' EXIT
  # Werte mit --form-string (kein @/< aus Titel oder Beschreibung), Datei mit -F
  CODE=$(curl -sS --retry 3 --retry-connrefused --max-time 7200 -o "$OUT" -w '%{http_code}' -H "$AUTH" \
    --form-string "kind=$KIND" --form-string "title=$TITLE" --form-string "notes=$NOTES" \
    -F "file=@$ZIP;type=application/zip" "$URL/api/v1/ultar/builds") || fail "Verbindung"
  summary <"$OUT" || true
  case $CODE in
    201) python3 -c 'import json,sys; b=json.load(open(sys.argv[1])); sys.exit(2 if b.get("status")=="invalid" else 0)' "$OUT" || exit 2
         echo "PORTAL-UPLOAD: OK – wartet auf Freigabe durch einen Admin (2FA)" >&2 ;;
    401) fail "Token ungültig oder abgelaufen" ;;
    403) fail "dem Konto fehlt das Recht „Ultar OS: Builds hochladen“" ;;
    413) fail "Datei zu groß" ;;
    *) fail "HTTP $CODE" ;;
  esac ;;
status)
  [ $# -eq 2 ] || fail "status <build-id>"
  J=$(get "/api/v1/ultar/builds/$2"); printf '%s' "$J" | summary ;;
wait)
  [ $# -eq 2 ] || fail "wait <build-id>"
  while :; do
    J=$(get "/api/v1/ultar/builds/$2") || fail "Abfrage"
    S=$(printf '%s' "$J" | python3 -c 'import json,sys; print(json.load(sys.stdin)["status"])')
    case $S in
      published) printf '%s' "$J" | summary; exit 0 ;;
      invalid|rejected|withdrawn|failed) printf '%s' "$J" | summary; exit 2 ;;
      *) echo "PORTAL-UPLOAD: $(date +%T) $S" >&2; sleep 60 ;;
    esac
  done ;;
list)
  J=$(get "/api/v1/ultar/builds")
  printf '%s' "$J" | python3 -c '
import json, sys
for b in json.load(sys.stdin)[:20]:
    print(b["id"], b["status"].ljust(10), b["kind"].ljust(10), b["uploaded_at"][:16], b["title"])' ;;
signatures)
  [ $# -eq 3 ] || fail "signatures <build-id> <zielordner>"
  mkdir -p "$3"
  J=$(get "/api/v1/ultar/builds/$2")
  for n in $(printf '%s' "$J" | python3 -c 'import json,sys; print(" ".join(json.load(sys.stdin).get("signatures") or []))'); do
    [[ $n =~ ^[A-Za-z0-9._-]+$ ]] || continue
    get "/api/v1/ultar/builds/$2/signatures/$n" >"$3/$n" || exit 1
    echo "$3/$n"
  done ;;
*) sed -n '2,14p' "$0"; exit 1 ;;
esac
