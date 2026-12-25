# source tools/kern-test/namensdienst.sh – for runs whose guest asks a name server (nettest).
# QEMU's user network hands the guest's DNS questions to this machine's resolver. When that is away (WSL lost it for
# two minutes on 23.12.2026, server1 once on 24.12.2026) the guest gets no answer and nothing is wrong with the
# kernel (OFFEN-PLAN 7.28 b, 7.35 r). So the same question is asked here every 2 s while the guest runs:
#   dns_watch <directory>      begins to ask; stop it with `kill $DNS_WATCH` (the caller's trap)
#   dns_run <log> <command …>  runs the command, its output to the log. Repeated once, and only when this machine's own
#                              resolver was measured away during the run and nothing but DNS checks failed; the
#                              second result counts whatever it is.
# DNS_FRAGE=<command>: asks instead (the counter-check of this file: DNS_FRAGE=false plays an outage).
host_dns() {
  if [ -n "${DNS_FRAGE:-}" ]; then $DNS_FRAGE; return; fi
  python3 - <<'PY'
import socket, sys
ns = [l.split()[1] for l in open("/etc/resolv.conf") if l.startswith("nameserver") and len(l.split()) > 1]
q = b"\x55\x4c\x01\0\0\1\0\0\0\0\0\0\x09localhost\0\0\1\0\1"
try:
    s = socket.socket(socket.AF_INET6 if ":" in ns[0] else socket.AF_INET, socket.SOCK_DGRAM)
    s.settimeout(3); s.sendto(q, (ns[0], 53)); sys.exit(0 if s.recv(1500)[:2] == q[:2] else 1)
except (OSError, IndexError):
    sys.exit(1)
PY
}

dns_watch() {
  DNS_OUT="$1/dns-out"
  ( while :; do host_dns || echo out >> "$DNS_OUT"; sleep 2; done ) &
  DNS_WATCH=$!
}

# only the DNS checks of this log failed (and at least one did)
only_dns() {
  local bad; bad=$(grep -aE "^FEHLER" "$1" || true)
  [ -n "$bad" ] && ! grep -qv "DNS" <<<"$bad" && ! grep -aqiE "kernel panic|PANIK" "$1"
}

dns_run() {
  local log=$1 try; shift
  for try in 1 2; do
    rm -f "$DNS_OUT"
    "$@" > "$log" 2>&1 || true
    [ "$try" = 1 ] && [ -s "$DNS_OUT" ] && only_dns "$log" || return 0
    echo "info  $(basename "$log" .log): this machine's name service was away during the run, only DNS checks failed - once more"
    for _ in $(seq "${DNS_WARTEN:-60}"); do host_dns && break; sleep 5; done
  done
}
