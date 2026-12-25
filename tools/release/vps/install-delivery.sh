#!/bin/bash
# Switch ultar.code-craft.tech to delivery through the portal (docs/archiv/integration/delivery.md):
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
  python3 - "$CONF" "$D/nginx-delivery.conf" "$B/removed-locations.conf" <<'PY'
import re, sys
conf, snip, removed_out = sys.argv[1], open(sys.argv[2]).read(), sys.argv[3]
s = open(conf).read()
# Exact-match locations of the snippet that the site already has (for example an older
# `location = /downloads/releases.json` with its own headers) would make nginx refuse the
# configuration ("duplicate location"): take the old block out; it is kept in the backup.
removed = []
for name in re.findall(r"location = (\S+) \{", snip):
    while True:
        m = re.search(r"\n[ \t]*location = " + re.escape(name) + r" \{", s)
        if not m:
            break
        depth, i = 0, s.index("{", m.start())
        while True:
            if s[i] == "{":
                depth += 1
            elif s[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        removed.append(s[m.start():i + 1].strip("\n"))
        s = s[:m.start()] + s[i + 1:]
if removed:
    open(removed_out, "w").write("\n\n".join(removed) + "\n")
    print("DELIVERY: replaced %d older location(s), saved in %s" % (len(removed), removed_out))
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
code=$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: ultar.code-craft.tech' http://127.0.0.1:8090/store/v1/ultar-catalog.toml || true)
echo "DELIVERY: portal /store/v1/ultar-catalog.toml -> HTTP $code"
echo "DELIVERY: OK"
