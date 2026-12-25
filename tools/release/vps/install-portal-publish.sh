#!/bin/bash
# Release server, as root (idempotent): installs the agent that signs and publishes the builds approved in
# the portal (portal-publish.sh with publish-store.sh, publish-component.sh, component-catalog.py and
# publish-update.sh), its systemd units and the directories both sides use.
# Usage: install-portal-publish.sh [uupdate-sign [uverity-sign uverity-mk]]   (run from the directory with these scripts)
#   uupdate-sign: the system-update signing program built on a builder (cargo build --release -p ultar-update
#   --bin uupdate-sign, static). Without it store packages work; system updates are refused until it is there.
#   uverity-sign, uverity-mk: sign and check the verity area of the system image (build-release.sh puts both into
#   out/release/update-<edition>/); without them system updates are refused as well (OFFEN-PLAN 7.3).
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
PORTAL_USER=${PORTAL_USER:-codecraft}
LIB=/usr/local/lib/ultar-sign/portal
[ "$(id -u)" = 0 ] || { echo "run as root"; exit 1; }
id "$PORTAL_USER" >/dev/null || { echo "user $PORTAL_USER missing (the portal's service user)"; exit 1; }
[ -S /run/ultar-sign/sign.sock ] || echo "INSTALL: note: the signing service is not running (ultar-signd)"
install -d -m 0755 -o root -g root "$LIB"
python3 -c 'import tomllib' 2>/dev/null || { echo "python3 >= 3.11 needed (tomllib: catalogue and components)"; exit 1; }
install -m 0755 -o root -g root "$D/portal-publish.sh" "$D/publish-store.sh" "$D/publish-update.sh" \
  "$D/publish-component.sh" "$D/component-catalog.py" "$D/sign-verity.sh" "$D/release-guard.sh" "$D/authenticode.sh" "$LIB/"
# Secure Boot db key of the release (sign-verity.sh → authenticode.sh; docs/archiv/integration/secure-boot.md, "Release
# chain"): /var/lib/ultar-sign/sb/db.key (encrypted) + db.crt, put there by the owner; the agent reads the passphrase
# from the systemd credential ultar-sb-db-pass (drop-in with LoadCredentialEncrypted=, see there)
install -d -m 0700 -o root -g root /var/lib/ultar-sign/sb
command -v sbsign >/dev/null && command -v sbverify >/dev/null || echo "INSTALL: note: sbsigntool missing (apt install sbsigntool) – system updates are refused until it is there"
[ -r /var/lib/ultar-sign/sb/db.key ] && [ -r /var/lib/ultar-sign/sb/db.crt ] || echo "INSTALL: note: no Secure Boot db key in /var/lib/ultar-sign/sb – system updates are refused until it is there"
if [ -n "${1:-}" ]; then install -m 0755 -o root -g root "$1" /usr/local/lib/ultar-sign/uupdate-sign; fi
if [ -n "${2:-}" ]; then install -m 0755 -o root -g root "$2" /usr/local/lib/ultar-sign/uverity-sign; fi
if [ -n "${3:-}" ]; then install -m 0755 -o root -g root "$3" /usr/local/lib/ultar-sign/uverity-mk; fi
# the agent's own tree: results readable by the portal, nothing writable by it
install -d -m 0750 -o root -g "$PORTAL_USER" /var/lib/ultar-portal /var/lib/ultar-portal/results
install -d -m 0700 -o root -g root /var/lib/ultar-portal/work
# the portal's tree (uploads, requests)
install -d -m 0750 -o "$PORTAL_USER" -g "$PORTAL_USER" /var/lib/codecraft/ultar /var/lib/codecraft/ultar/builds /var/lib/codecraft/ultar/queue
install -m 0644 "$D/ultar-portal-publish.path" "$D/ultar-portal-publish.service" /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now ultar-portal-publish.path
ENV=/etc/codecraft/server.env
if [ -f "$ENV" ]; then
  grep -q '^ULTAR_PUBLISH_DIR=' "$ENV" || echo 'ULTAR_PUBLISH_DIR=/var/lib/codecraft/ultar' >>"$ENV"
  grep -q '^ULTAR_RESULT_DIR=' "$ENV" || echo 'ULTAR_RESULT_DIR=/var/lib/ultar-portal/results' >>"$ENV"
else
  echo "INSTALL: note: $ENV not found – set ULTAR_PUBLISH_DIR and ULTAR_RESULT_DIR for the portal by hand"
fi
systemctl is-active ultar-portal-publish.path
echo "INSTALL-PORTAL-PUBLISH: OK (uupdate-sign: $([ -x /usr/local/lib/ultar-sign/uupdate-sign ] && echo installed || echo missing)," \
  "uverity-sign/-mk: $([ -x /usr/local/lib/ultar-sign/uverity-sign ] && [ -x /usr/local/lib/ultar-sign/uverity-mk ] && echo installed || echo missing))"
