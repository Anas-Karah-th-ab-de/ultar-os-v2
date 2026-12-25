#!/usr/bin/env bash
# Checks a finished bundle of the full browser engine (tools/release/web-pc.sh) with the real WebKit and without a screen:
# the examples of external/wpe-host play the browser against the engine of the bundle, which runs in a root with nothing
# but the bundle (bwrap).
#   not_opened       the window says why a page is not opened, and "Back" leads to the one before; so it does of a site
#                    whose certificate is not taken (unknown issuer, other name, expired, withdrawn, clock of this device
#                    wrong), and no request reaches that site
#   page_questions   dialogs, lists, files, the context menu and downloads of a page
#   form_faults      what a field lacks when a form is not sent is reported to the window; WebKit's English bubble is hidden
#   blocks_trackers  the list of ads and trackers is at work before the first page
#   home_network     a page of the internet gets nowhere into the home network or to this device, before and after the
#                    person opened a device there; that one's page reaches it alone; no cookie goes from one to the other;
#                    a device that serves one connection at a time is opened, too
# They run in a network of their own (unshare -n, without root in a user namespace of its own): addresses on its lo stand
# for the internet, a router and other devices, and nothing leaves the machine. It is gone with the script.
#
# Usage: tools/release/web-check.sh BUNDLE [EXAMPLE…]    e.g. out/web-x86_64/ultar-web-bundle-x86_64.tar.zst
#   EXAMPLE  only these (default: all)
# Every step on standard output, "WEB-CHECK: OK" at the end, else exit code 1. Needs: cargo, bwrap, ip, openssl, python3,
# unshare.
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
bundle=$(realpath "${1:?ultar-web-bundle-x86_64.tar.zst}"); shift
steps=(not_opened page_questions form_faults blocks_trackers home_network)
for s in "$@"; do [[ " ${steps[*]} " = *" $s "* ]] || { echo "web-check: no example $s" >&2; exit 2; }; done
[ $# = 0 ] || steps=("$@")
for tool in cargo bwrap ip openssl python3 unshare; do command -v "$tool" >/dev/null || { echo "web-check: $tool is missing" >&2; exit 1; }; done
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir "$work/tree" "$work/bin"
tar --zstd -xf "$bundle" -C "$work/tree" --no-same-owner

target=x86_64-unknown-linux-gnu
# linked into one file each: the root of the bundle has no library for them
(cd "$here/external/wpe-host" && RUSTFLAGS="-C target-feature=+crt-static" \
  cargo build -q --locked --target "$target" "${steps[@]/#/--example=}" 2>"$work/build.txt") || { cat "$work/build.txt" >&2; exit 1; }
for step in "${steps[@]}"; do cp "$here/external/wpe-host/target/$target/debug/examples/$step" "$work/bin/"; done

# the names; home_network writes its own anew
echo 'hosts: files' > "$work/nsswitch.conf"; : > "$work/hosts"
echo '93.184.215.14 internet.example ad.doubleclick.net sb.scorecardresearch.com www.google-analytics.com' > "$work/hosts-filter"
echo '93.184.215.14 gut.example anderer.example selbst.example alt.example neu.example weg.example' > "$work/hosts-tls"
# TLS servers, each with its certificate: c nobody vouches for (the router, the internet); gut, alt, neu and weg are vouched
# for by an authority of this run, and alt has expired, neu does not count yet, weg was withdrawn, as its server says itself
mkdir -p "$work/tls/www"; cd "$work/tls"
echo '<!doctype html><title>geraet</title>geraet' | tee www/seite.html > www/falsch.html
{ echo '<!doctype html><title>teile</title><script>n=0</script>'
  for n in 1 2 3 4; do echo 'n++' > "www/$n.js"; echo "<script src=$n.js></script>"; done
  echo '<script>document.title="teile "+n</script>'; } > www/teile.html
cat > ../tls.py <<'TLS'
import functools, http.server, ssl, sys, threading
page = functools.partial(http.server.SimpleHTTPRequestHandler, directory="www")
for line in sys.argv[1:]:
    address, port, name = line.split(":")
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(name + ".pem", name + ".key")
    server = http.server.ThreadingHTTPServer((address, int(port)), page)
    server.socket = context.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    threading.Thread(target=server.serve_forever).start()
TLS
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout c.key -out c.pem -subj /CN=geraet \
  -addext "subjectAltName=IP:192.168.77.1,DNS:internet.example,DNS:selbst.example" 2>/dev/null
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout ca.key -out ca.pem -subj /CN=stelle 2>/dev/null
printf '%s\n' '[ca]' default_ca=a '[a]' database=index.txt new_certs_dir=. serial=serial default_md=sha256 policy=p \
  copy_extensions=copy unique_subject=no '[p]' commonName=supplied > ca.cnf
: > index.txt; echo 01 > serial
issue() { # <name> <from> <until>
  { openssl req -newkey rsa:2048 -nodes -keyout "$1.key" -out "$1.csr" -subj "/CN=$1" \
      -addext "subjectAltName=DNS:$1.example" &&
    openssl ca -batch -notext -config ca.cnf -cert ca.pem -keyfile ca.key -in "$1.csr" -out "$1.pem" \
      -startdate "$2" -enddate "$3"; } 2>ca.txt || { cat ca.txt >&2; exit 1; }
}
year=$(date -u +%Y)
issue gut "${year}0101000000Z" "$((year + 1))1231000000Z"
issue weg "${year}0101000000Z" "$((year + 1))1231000000Z"
issue alt 20200101000000Z 20210101000000Z
issue neu 21000101000000Z 21010101000000Z
{ openssl ca -config ca.cnf -cert ca.pem -keyfile ca.key -revoke weg.pem &&
  openssl ocsp -issuer ca.pem -cert weg.pem -no_nonce -reqout weg.req &&
  openssl ocsp -index index.txt -CA ca.pem -rsigner ca.pem -rkey ca.key -reqin weg.req -respout weg.ocsp -ndays 2
} >ca.txt 2>&1 || { cat ca.txt >&2; exit 1; }

cat > "$work/run.sh" <<'RUN'
work=$1; shift; engine=/usr/lib/ultar/web/libexec/ultar-web-engine; bad=0
cell=(timeout 900 bwrap --unshare-user --uid 65534 --gid 65534 --die-with-parent --tmpfs / --ro-bind "$work/tree/usr" /usr
  --ro-bind "$work/bin" /check --dev /dev --proc /proc --perms 1777 --tmpfs /tmp --ro-bind "$work/nsswitch.conf" /etc/nsswitch.conf)
ip link set lo up
for a in 93.184.215.14 192.168.77.1 192.168.77.2 192.168.77.3; do ip addr add "$a/32" dev lo; done
cd "$work/tls"; internet=93.184.215.14
python3 -I "$work/tls.py" 192.168.77.1:8443:c $internet:8443:c $internet:8451:gut $internet:8452:c $internet:8453:alt \
  $internet:8454:neu </dev/null >/dev/null 2>"$work/tls.log" &
# the small device: one connection after the other
(cd www && exec openssl s_server -quiet -accept 192.168.77.3:8443 -cert ../c.pem -key ../c.key -WWW) </dev/null >/dev/null 2>&1 &
(cd www && exec openssl s_server -quiet -accept $internet:8455 -cert ../weg.pem -key ../weg.key -status_file ../weg.ocsp -WWW) \
  </dev/null >/dev/null 2>&1 &
trap 'kill $(jobs -p) 2>/dev/null' EXIT
wanted=" $* "
step() { # <example> <arguments of bwrap> -- <arguments of the example>
  name=$1; shift; own=(); while [ "$1" != -- ]; do own+=("$1"); shift; done; shift
  [[ $wanted = *" $name "* ]] || return 0
  echo "== $name"; r=0; "${cell[@]}" "${own[@]}" "/check/$name" "$engine" "$@" > "$work/$name.txt" 2>&1 || r=$?
  # (without the gate's line per refused request and the course of a download)
  grep -vE '^ultar-web: gate|^DownloadProgress' "$work/$name.txt" | tail -40 | cut -c1-400
  [ "$r" = 0 ] || { echo "web-check: $name ended with $r"; bad=1; }
}
step not_opened --ro-bind "$work/hosts-tls" /etc/hosts \
  --ro-bind "$work/tls/ca.pem" /usr/lib/ultar/web/etc/ssl/certs/ca-certificates.crt -- tls
if grep 'falsch' "$work/tls.log"; then echo "web-check: a site got a request before its certificate was taken"; bad=1; fi
step page_questions --
step form_faults --
step blocks_trackers --ro-bind "$work/hosts-filter" /etc/hosts -- /usr/lib/ultar/web/share/ultar-web/filter.json
step home_network --bind "$work/hosts" /etc/hosts -- /etc/hosts 8443
exit $bad
RUN
own=(unshare -n); [ "$(id -u)" = 0 ] || own=(unshare -rn)
"${own[@]}" bash "$work/run.sh" "$work" "${steps[@]}" || { echo "WEB-CHECK: FAILED"; exit 1; }
echo "WEB-CHECK: OK $(basename "$bundle")"
