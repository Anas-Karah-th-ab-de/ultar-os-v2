#!/bin/bash
# Versiegelt die Signierschlüssel des Release-Servers für den Schlüssel-Tresor im Portal (code-craft.tech/portal →
# Ultar OS → Schlüssel). Läuft als root (Timer ultar-vault-export.timer, nach install-signd.sh und nach jeder Rotation).
#
# * Versiegelt wird mit dem öffentlichen Tresor-Schlüssel des Portals ($VAULT_PUB). Das Programm dazu
#   (codecraft-server vault-seal) läuft als Benutzer codecraft und bekommt die Schlüsseldatei nur über stdin;
#   es kann nichts entschlüsseln. Entschlüsseln geht nur im Portal mit 2FA-Code und Tresor-Kennwort.
# * Ergebnis: $OUT/<rolle>-<fingerabdruck>.json (root:codecraft 0640). Das Portal übernimmt die Siegel in seine
#   Datenbank und löscht nie etwas. Ein Siegel wird nur neu geschrieben, wenn sich Tresor oder Status ändern.
# * Schlüssel:
#   - ultar-signd: /var/lib/ultar-sign/keys/{os,system,store}.key mit /var/lib/ultar-sign/<rolle>.pub (active)
#     und /var/lib/ultar-sign/retired/<rolle>-<datum>.key mit gleichnamiger .pub (retired)
#   - Update-Schlüssel /var/lib/ultar-sign/update/update.secret (+ km-code-craft.ed25519), Start-Unterschlüssel
#     /var/lib/ultar-sign/boot/<rolle>.secret (+ .cert), Secure-Boot-db /var/lib/ultar-sign/sb/db.key (+ db.crt),
#     Portal-Anmeldeschlüssel ULTAR_ACCOUNT_PRIVKEY aus /etc/codecraft/server.env – jeweils, wenn vorhanden
#   - weitere (Bots …): $EXTRA, je Zeile  rolle|bezeichnung|schlüssel|öffentlich[|retired]
#       schlüssel:  Pfad einer Datei  oder  env:<datei>:<VARIABLE> (Wert aus einer env-Datei)
#       öffentlich: Pfad einer Datei  oder  auto (= "sha256:" + Prüfsumme des Schlüssels, für Schlüssel ohne
#                   öffentliche Datei; ein neuer Schlüssel bekommt so eine neue Zeile im Tresor)
#
# Usage: vault-export.sh            (alles exportieren; Ausgabe: eine Zeile je Schlüssel)
#        vault-export.sh --check    (nur prüfen, ob jeder Schlüssel ein aktuelles Siegel hat; Exit 1 sonst)
set -euo pipefail
umask 077

SIGN_DIR=${ULTAR_SIGN_DIR:-/var/lib/ultar-sign}
VAULT_PUB=${ULTAR_VAULT_PUB:-/var/lib/codecraft/ultar/vault.pub}
OUT=${ULTAR_VAULT_DIR:-/var/lib/ultar-portal/vault}
EXTRA=${ULTAR_VAULT_EXTRA:-/etc/ultar-vault/extra.list}
SEAL_BIN=${CODECRAFT_SERVER:-/opt/codecraft-platform/bin/codecraft-server}
PORTAL_ENV=${CODECRAFT_ENV:-/etc/codecraft/server.env}
SEAL_USER=${CODECRAFT_USER:-codecraft}
CHECK=0
[ "${1:-}" = "--check" ] && CHECK=1

die() { echo "vault-export: $*" >&2; exit 2; }
[ "$(id -u)" -eq 0 ] || die "als root ausführen"
[ -r "$VAULT_PUB" ] || die "$VAULT_PUB fehlt – zuerst im Portal den Tresor einrichten (Ultar OS → Schlüssel)"
[ -x "$SEAL_BIN" ] || die "$SEAL_BIN fehlt"
KID=$(sha256sum "$VAULT_PUB" | cut -c1-16)   # nur für die Wiedererkennung hier; das Siegel trägt die echte Kennung

install -d -o root -g "$SEAL_USER" -m 0750 "$OUT"
STATE="$OUT/.state"
touch "$STATE"; chmod 0600 "$STATE"
WORK=$(mktemp -d "$OUT/.work.XXXXXX")   # 0700 root (umask): Werte aus env-Dateien, erzeugte öffentliche Angaben
trap 'rm -rf "$WORK"' EXIT

missing=0
seal_one() { # rolle bezeichnung schlüssel öffentlich status
  local role=$1 label=$2 key=$3 pub=$4 status=$5
  [[ "$role" =~ ^[a-z0-9][a-z0-9._-]{0,47}$ ]] || { echo "SKIP $role: ungültige Rolle" >&2; return; }
  if [[ "$key" == env:* ]]; then # env:<datei>:<VARIABLE>
    local spec=${key#env:} file var val
    file=${spec%:*}; var=${spec##*:}
    [ -r "$file" ] || { echo "SKIP $role: $file fehlt" >&2; return; }
    val=$(grep -m1 "^$var=" "$file" | cut -d= -f2- | sed -e 's/^"//' -e 's/"$//' -e "s/^'//" -e "s/'$//") || true
    [ -n "$val" ] || { echo "SKIP $role: $var nicht gesetzt in $file" >&2; return; }
    key="$WORK/$role.key"; printf '%s' "$val" >"$key"; val=
  fi
  if [ "$pub" = auto ] && [ -f "$key" ]; then
    echo "sha256:$(sha256sum "$key" | cut -c1-64)" >"$WORK/$role.pub"; pub="$WORK/$role.pub"
  fi
  [ -f "$key" ] || { echo "SKIP $role: $key fehlt" >&2; return; }
  [ -f "$pub" ] || { echo "SKIP $role: $pub fehlt" >&2; return; }
  local fp tag out tmp
  # gleicher Fingerabdruck wie im Portal: SHA-256 des öffentlichen Schlüssels ohne Leerraum am Rand, 16 Hex-Zeichen
  fp=$(python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],encoding="utf-8").read().strip().encode()).hexdigest()[:16])' "$pub")
  # Wiedererkennung: Tresor + Status + Inhalt der Schlüsseldatei (Hash bleibt in .state, 0600 root)
  tag="$KID $status $(sha256sum "$key" | cut -c1-64)"
  out="$OUT/$role-$fp.json"
  if [ -f "$out" ] && grep -qxF "$role-$fp $tag" "$STATE"; then
    echo "OK   $role $fp ($status)"
    return
  fi
  if [ "$CHECK" -eq 1 ]; then
    echo "MISS $role $fp ($status)"; missing=1; return
  fi
  tmp=$(mktemp "$OUT/.seal.XXXXXX")
  # Der öffentliche Schlüssel liegt in einem Ordner, den codecraft nicht lesen darf → Kopie für das Siegelprogramm
  pubcopy=$(mktemp "$OUT/.pub.XXXXXX"); cat "$pub" >"$pubcopy"; chown root:"$SEAL_USER" "$pubcopy"; chmod 0640 "$pubcopy"
  # Die Schlüsseldatei nur über stdin; das Siegelprogramm läuft ohne root, ohne Umgebung und ohne Datenbank
  if ! runuser -u "$SEAL_USER" -- env -i PATH=/usr/bin:/bin "$SEAL_BIN" vault-seal "$VAULT_PUB" "$role" "$label" "$pubcopy" "$status" \
      <"$key" >"$tmp"; then
    rm -f "$tmp" "$pubcopy"; die "Versiegeln von $role fehlgeschlagen"
  fi
  rm -f "$pubcopy"
  chown root:"$SEAL_USER" "$tmp"; chmod 0640 "$tmp"
  mv -f "$tmp" "$out"
  grep -v "^$role-$fp " "$STATE" >"$STATE.new" || true
  echo "$role-$fp $tag" >>"$STATE.new"
  mv -f "$STATE.new" "$STATE"
  echo "NEW  $role $fp ($status)"
}

# ultar-signd: aktive Schlüssel
for role in os system store; do
  if [ -e "$SIGN_DIR/keys/$role.key" ]; then
    seal_one "$role" "ultar-signd: $role" "$SIGN_DIR/keys/$role.key" "$SIGN_DIR/$role.pub" active
  fi
done
# ultar-signd: zurückgezogene Schlüssel (SIGNING.md §4)
if [ -d "$SIGN_DIR/retired" ]; then
  for key in "$SIGN_DIR"/retired/*.key; do
    [ -e "$key" ] || continue
    base=$(basename "$key" .key); role=${base%%-*}
    seal_one "$role" "ultar-signd: $role (zurückgezogen ${base#*-})" "$key" "${key%.key}.pub" retired
  done
fi
# Update-Schlüssel (publish-update.sh keygen; signiert System-Updates und den verity-Bereich)
if [ -e "$SIGN_DIR/update/update.secret" ]; then
  seal_one update "System-Update (uupdate-sign)" "$SIGN_DIR/update/update.secret" "$SIGN_DIR/update/km-code-craft.ed25519" active
fi
# Start-Unterschlüssel (kernel, rescue …; sign-verity.sh), öffentlich ist das Zertifikat
if [ -d "$SIGN_DIR/boot" ]; then
  for key in "$SIGN_DIR"/boot/*.secret; do
    [ -e "$key" ] || continue
    role=$(basename "$key" .secret)
    seal_one "boot-$role" "Start-Unterschlüssel $role" "$key" "${key%.secret}.cert" active
  done
fi
# Secure-Boot-db (authenticode.sh) – die Datei ist selbst mit Kennwort verschlüsselt; das Kennwort getrennt sichern
if [ -e "$SIGN_DIR/sb/db.key" ]; then
  seal_one secureboot-db "Secure Boot db (Authenticode, mit Kennwort verschlüsselt)" "$SIGN_DIR/sb/db.key" "$SIGN_DIR/sb/db.crt" active
fi
# Anmeldeschlüssel des Portals für Ultar-Konten (docs/archiv/PORTAL-KONTO.md)
if [ -r "$PORTAL_ENV" ] && grep -q '^ULTAR_ACCOUNT_PRIVKEY=.' "$PORTAL_ENV"; then
  seal_one portal-account "Portal: Ultar-Kontoschlüssel (ULTAR_ACCOUNT_PRIVKEY)" "env:$PORTAL_ENV:ULTAR_ACCOUNT_PRIVKEY" auto active
fi
# weitere Schlüssel
if [ -r "$EXTRA" ]; then
  while IFS='|' read -r role label key pub status; do
    if [[ -z "$role" || "$role" == \#* ]]; then continue; fi
    seal_one "$role" "$label" "$key" "$pub" "${status:-active}"
  done <"$EXTRA"
fi

exit "$missing"
