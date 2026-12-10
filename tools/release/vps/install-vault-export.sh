#!/bin/bash
# Release-Server, als root (idempotent): installiert vault-export.sh mit Timer und Pfad-Beobachtung, den Ordner der
# Siegel und die Liste der weiteren Schlüssel. Danach im Portal: Ultar OS → Schlüssel → Tresor einrichten.
# Usage: install-vault-export.sh   (aus dem Ordner mit den Skripten)
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
PORTAL_USER=${PORTAL_USER:-codecraft}
[ "$(id -u)" = 0 ] || { echo "als root ausführen"; exit 1; }
id "$PORTAL_USER" >/dev/null || { echo "Benutzer $PORTAL_USER fehlt (Dienstbenutzer des Portals)"; exit 1; }
command -v python3 >/dev/null || { echo "python3 fehlt"; exit 1; }
install -d -m 0755 -o root -g root /usr/local/lib/ultar-sign
install -m 0755 -o root -g root "$D/vault-export.sh" /usr/local/lib/ultar-sign/vault-export.sh
# Siegel: root schreibt, das Portal liest nur
install -d -m 0750 -o root -g "$PORTAL_USER" /var/lib/ultar-portal /var/lib/ultar-portal/vault
# Portal-Ordner (vault.pub schreibt das Portal)
install -d -m 0750 -o "$PORTAL_USER" -g "$PORTAL_USER" /var/lib/codecraft/ultar
install -d -m 0700 -o root -g root /etc/ultar-vault
if [ ! -e /etc/ultar-vault/extra.list ]; then
  cat >/etc/ultar-vault/extra.list <<'LIST'
# Weitere Schlüssel für den Tresor, je Zeile: rolle|bezeichnung|schlüssel|öffentlich[|retired]
#   schlüssel:  Datei oder env:<datei>:<VARIABLE>    öffentlich: Datei oder auto
# Immer gesichert (wenn vorhanden): ultar-signd os/system/store (+ zurückgezogene), Update-Schlüssel,
# Start-Unterschlüssel, Secure-Boot-db, ULTAR_ACCOUNT_PRIVKEY des Portals. Beispiel für einen Bot:
#bot-github|Source-Bot (GitHub-App)|/etc/ultar-vault/bot/github-app.pem|auto
LIST
  chmod 0600 /etc/ultar-vault/extra.list
fi
install -m 0644 "$D/ultar-vault-export.service" "$D/ultar-vault-export.timer" "$D/ultar-vault-export.path" /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now ultar-vault-export.timer ultar-vault-export.path >/dev/null
ENV=/etc/codecraft/server.env
if [ -f "$ENV" ]; then
  changed=0
  grep -q '^ULTAR_PUBLISH_DIR=' "$ENV" || { echo 'ULTAR_PUBLISH_DIR=/var/lib/codecraft/ultar' >>"$ENV"; changed=1; }
  grep -q '^ULTAR_VAULT_DIR=' "$ENV" || { echo 'ULTAR_VAULT_DIR=/var/lib/ultar-portal/vault' >>"$ENV"; changed=1; }
  if [ "$changed" = 1 ] && systemctl list-unit-files codecraft.service >/dev/null 2>&1; then
    systemctl restart codecraft.service && echo "INSTALL: Portal mit ULTAR_VAULT_DIR neu gestartet"
  fi
else
  echo "INSTALL: Hinweis: $ENV fehlt – ULTAR_VAULT_DIR=/var/lib/ultar-portal/vault für das Portal selbst setzen"
fi
if [ -r /var/lib/codecraft/ultar/vault.pub ]; then
  /usr/local/lib/ultar-sign/vault-export.sh
else
  echo "INSTALL: Tresor im Portal noch nicht eingerichtet – Ultar OS → Schlüssel → Tresor einrichten; danach läuft der Export von selbst"
fi
echo "INSTALL-VAULT-EXPORT: OK"
