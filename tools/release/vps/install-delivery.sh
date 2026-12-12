#!/bin/bash
# Switch ultar.code-craft.tech to delivery through the portal (docs/integration/delivery.md):
# /store/v1/, /v1/update/ and the install media under /downloads/ are proxied to the portal,
# which streams them from the private GitHub release repo. Idempotent; backup first; nginx is
# restored if its test fails. Run as root from the unpacked bundle directory.
# Undo: install-delivery.sh --undo (restores the configuration saved by the last run).
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
CONF=/etc/nginx/sites-available/ultar.conf
SNIP=/etc/nginx/snippets/ultar-delivery-proxy.conf
if [ "${1:-}" = "--undo" ]; then
  B=$(cat /opt/ultar/last-delivery-backup)
  cp -a "$B/ultar.conf" "$CONF"
  rm -f "$SNIP"
  nginx -t && systemctl reload nginx
  echo "DELIVERY: restored from $B"
  exit 0
fi
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
TS=$(date -u +%Y%m%d-%H%M%S)
B=/root/ultar-backup-delivery-$TS
mkdir -p "$B"
cp -a "$CONF" "$B/ultar.conf"
echo "DELIVERY: backup in $B"
install -m 0644 "$D/ultar-delivery-proxy.conf" "$SNIP"
if ! grep -q 'location \^~ /store/v1/' "$CONF"; then
  python3 - "$CONF" "$D/nginx-delivery.conf" <<'PY'
import sys
conf, snip = sys.argv[1], open(sys.argv[2]).read()
s = open(conf).read()
anchor = "    location /v1/account/ {"
if s.count(anchor) != 1:
    sys.exit("anchor not found once")
s = s.replace(anchor, snip.rstrip("\n") + "\n\n" + anchor)
open(conf, "w").write(s)
PY
fi
if ! nginx -t 2>"$B/nginx-test.log"; then
  cp -a "$B/ultar.conf" "$CONF"; rm -f "$SNIP"; nginx -t && systemctl reload nginx
  echo "DELIVERY: nginx test failed, restored"; cat "$B/nginx-test.log"; exit 1
fi
systemctl reload nginx
echo "$B" >/opt/ultar/last-delivery-backup
# quick check: the portal answers (503 = not configured yet, 404 = no store release yet)
code=$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: ultar.code-craft.tech' http://127.0.0.1:8090/store/v1/catalog.toml || true)
echo "DELIVERY: portal /store/v1/catalog.toml -> HTTP $code"
echo "DELIVERY: OK"
