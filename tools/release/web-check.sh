#!/usr/bin/env bash
# Checks a finished bundle of the full browser engine (tools/release/web-pc.sh) with the real WebKit and without a screen:
# the examples of external/wpe-host play the browser against the engine of the bundle, which runs in a root with nothing
# but the bundle (bwrap).
#   not_opened       the window says why a page is not opened, and "Back" leads to the one before
#   page_questions   dialogs, lists, files, the context menu and downloads of a page
#   blocks_trackers  the list of ads and trackers is at work before the first page
#   home_network     a page of the internet gets nowhere into the home network or to this device, before and after the
#                    person opened a device there; that one's page reaches it alone; no cookie goes from one to the other
# The last two run in a network of their own (unshare -n, so as root): addresses on its lo stand for the internet, a router
# and a second device, and nothing leaves the machine. It is gone with the script.
#
# Usage: tools/release/web-check.sh BUNDLE    e.g. out/web-x86_64/ultar-web-bundle-x86_64.tar.zst
# Every step on standard output, "WEB-CHECK: OK" at the end, else exit code 1. Needs: cargo, bwrap, ip, openssl, python3,
# unshare.
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
bundle=$(realpath "${1:?ultar-web-bundle-x86_64.tar.zst}")
for tool in cargo bwrap ip openssl python3 unshare; do command -v "$tool" >/dev/null || { echo "web-check: $tool is missing" >&2; exit 1; }; done
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir "$work/tree" "$work/bin"
tar --zstd -xf "$bundle" -C "$work/tree" --no-same-owner

target=x86_64-unknown-linux-gnu; steps=(not_opened page_questions blocks_trackers home_network)
# linked into one file each: the root of the bundle has no library for them
(cd "$here/external/wpe-host" && RUSTFLAGS="-C target-feature=+crt-static" \
  cargo build -q --locked --target "$target" "${steps[@]/#/--example=}" 2>"$work/build.txt") || { cat "$work/build.txt" >&2; exit 1; }
for step in "${steps[@]}"; do cp "$here/external/wpe-host/target/$target/debug/examples/$step" "$work/bin/"; done

# the names of the last two; home_network writes its own anew
echo 'hosts: files' > "$work/nsswitch.conf"; : > "$work/hosts"
echo '93.184.215.14 internet.example ad.doubleclick.net sb.scorecardresearch.com www.google-analytics.com' > "$work/hosts-filter"
# a certificate nobody vouches for, shown by the router and by the internet: a server for many connections at a time, since
# WebKit opens one ahead and says nothing on it yet (openssl s_server serves one after the other, and the page waited)
mkdir -p "$work/tls/www"; echo '<!doctype html><title>geraet</title>geraet' > "$work/tls/www/seite.html"
cat > "$work/tls.py" <<'TLS'
import functools, http.server, ssl, sys, threading
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain("c.pem", "k.pem")
page = functools.partial(http.server.SimpleHTTPRequestHandler, directory="www")
for address in sys.argv[1:]:
    server = http.server.ThreadingHTTPServer((address, 8443), page)
    server.socket = context.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    threading.Thread(target=server.serve_forever).start()
TLS
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout "$work/tls/k.pem" -out "$work/tls/c.pem" -subj /CN=geraet \
  -addext "subjectAltName=IP:192.168.77.1,DNS:internet.example" 2>/dev/null

cat > "$work/run.sh" <<'RUN'
work=$1; engine=/usr/lib/ultar/web/libexec/ultar-web-engine; bad=0
cell=(timeout 900 bwrap --unshare-user --uid 65534 --gid 65534 --die-with-parent --tmpfs / --ro-bind "$work/tree/usr" /usr
  --ro-bind "$work/bin" /check --dev /dev --proc /proc --perms 1777 --tmpfs /tmp --ro-bind "$work/nsswitch.conf" /etc/nsswitch.conf)
ip link set lo up
for a in 93.184.215.14 192.168.77.1 192.168.77.2; do ip addr add "$a/32" dev lo; done
cd "$work/tls"
python3 -I "$work/tls.py" 93.184.215.14 192.168.77.1 </dev/null >/dev/null 2>&1 &
trap 'kill $(jobs -p) 2>/dev/null' EXIT
step() { # <example> <arguments of bwrap> -- <arguments of the example>
  name=$1; shift; own=(); while [ "$1" != -- ]; do own+=("$1"); shift; done; shift
  echo "== $name"; r=0; "${cell[@]}" "${own[@]}" "/check/$name" "$engine" "$@" > "$work/$name.txt" 2>&1 || r=$?
  # (without the gate's line per refused request and the course of a download)
  grep -vE '^ultar-web: gate|^DownloadProgress' "$work/$name.txt" | tail -40 | cut -c1-400
  [ "$r" = 0 ] || { echo "web-check: $name ended with $r"; bad=1; }
}
step not_opened --
step page_questions --
step blocks_trackers --ro-bind "$work/hosts-filter" /etc/hosts -- /usr/lib/ultar/web/share/ultar-web/filter.json
step home_network --bind "$work/hosts" /etc/hosts -- /etc/hosts 8443
exit $bad
RUN
unshare -n bash "$work/run.sh" "$work" || { echo "WEB-CHECK: FAILED"; exit 1; }
echo "WEB-CHECK: OK $(basename "$bundle")"
