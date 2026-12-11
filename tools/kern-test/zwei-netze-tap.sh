#!/usr/bin/env bash
# Two network cards of the Ultar kernel against Linux peers (OFFEN-PLAN 4.3m: cable and Wi-Fi at once).
# QEMU with two virtio cards: A on tap7, B on tap8; tap8 sits in the bridge br8 with a client in the
# network namespace `cli` (10.0.8.68). dnsmasq gives the addresses, the host routes between the nets.
#   two nets (default): A 10.0.7.15 (router 10.0.7.1), B 10.0.8.15 (router 10.0.8.1); the client reaches
#                       B directly and A through the host router, the host reaches A directly
#   GLEICH=1:           tap7 joins br8 as well – both cards in one net (A 10.0.8.16, B 10.0.8.15), like
#                       a cable and Wi-Fi at the same router
#   METRIC_B=<n>:       metric of card B in the guest (lower than A's 25: B carries the default route)
# Checks: arping from the client (every address of the client's net answers 3 of 3), HTTP from busybox
# httpd in the guest (port 8080 opened by `firewall`), 1 KiB and 4 MiB per way.
# Needs root, /dev/net/tun, iproute2, dnsmasq-base, iputils-arping, curl; an image with /bin/busybox.
# IMG=<esp image> (else out/ultar-kern-esp.img). Verdict line: "ZWEI-NETZE: ALLES OK".
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="$(realpath "${IMG:-out/ultar-kern-esp.img}")"; GLEICH="${GLEICH:-0}"; METRIC_B="${METRIC_B:-}"
WORK=$(mktemp -d)
# the test net away (tap7 too: tcp-tap.sh makes it afresh)
net_away() { ip netns del cli 2>/dev/null || true; for l in br8 tap8 tap7; do ip link del $l 2>/dev/null || true; done; }
cleanup() {
  [ -f "$WORK/dnsmasq.pid" ] && kill "$(cat "$WORK/dnsmasq.pid")" 2>/dev/null || true
  net_away; rm -rf "$WORK"
}
trap cleanup EXIT
net_away
ip link add br8 type bridge && ip addr add 10.0.8.1/24 dev br8 && ip link set br8 up
ip tuntap add dev tap8 mode tap && ip link set tap8 master br8 && ip link set tap8 up
ip tuntap add dev tap7 mode tap
if [ "$GLEICH" = 1 ]; then
  ip link set tap7 master br8; A=10.0.8.16; RANGE=(--dhcp-range=10.0.8.10,10.0.8.50,1h); IFS_=(--interface=br8)
else
  ip addr add 10.0.7.1/24 dev tap7; A=10.0.7.15
  RANGE=(--dhcp-range=10.0.7.10,10.0.7.50,1h --dhcp-range=10.0.8.10,10.0.8.50,1h); IFS_=(--interface=tap7 --interface=br8)
fi
ip link set tap7 up
B=10.0.8.15; HOST=$([ "$GLEICH" = 1 ] && echo 10.0.8.1 || echo 10.0.7.1)
ip netns add cli; ip link add vcli type veth peer name vcli0; ip link set vcli netns cli
ip link set vcli0 master br8; ip link set vcli0 up
ip -n cli addr add 10.0.8.68/24 dev vcli; ip -n cli link set vcli up; ip -n cli link set lo up
ip -n cli route add default via 10.0.8.1
sysctl -qw net.ipv4.ip_forward=1
dnsmasq --conf-file=/dev/null "${IFS_[@]}" --bind-interfaces --except-interface=lo "${RANGE[@]}" \
  --dhcp-host=52:54:00:12:34:56,$A --dhcp-host=52:54:00:12:34:57,$B --no-resolv --port=0 \
  --pid-file="$WORK/dnsmasq.pid" --log-facility="$WORK/dnsmasq.log"
CL=(ip netns exec cli)
get() { # name, want bytes, command…
  local r; r=$(timeout 15 "${@:3}" -s -m 12 -o /dev/null -w '%{http_code} %{size_download}' 2>&1 || true)
  if [ "$r" = "200 $2" ]; then echo "ok   $1"; else echo "FAIL $1: $r"; fi
}
# the host side: wait for both leases and the guest's httpd, then each way
( for _ in $(seq 1 240); do [ "$(grep -c DHCPACK "$WORK/dnsmasq.log" 2>/dev/null)" -ge 2 ] && break; sleep 0.5; done; sleep 12
  ip -n cli neigh flush dev vcli
  for ip in $B $([ "$GLEICH" = 1 ] && echo $A); do
    n=$("${CL[@]}" arping -c 3 -I vcli "$ip" 2>&1 | grep -c 'reply from' || true)
    [ "$n" = 3 ] && echo "ok   arping Client -> $ip" || echo "FAIL arping Client -> $ip: $n/3"
  done
  for f in k:1024 m:4194304; do
    get "Client -> B $B ${f%%:*}" "${f#*:}" "${CL[@]}" curl "http://$B:8080/${f%%:*}"
    get "Client -> A $A ${f%%:*}" "${f#*:}" "${CL[@]}" curl "http://$A:8080/${f%%:*}"
    get "Wirt $HOST -> A ${f%%:*}" "${f#*:}" curl --interface $HOST "http://$A:8080/${f%%:*}"
  done ) > "$WORK/host.txt" 2>&1 &
SETM=""
[ -n "$METRIC_B" ] && SETM="for f in /sys/class/net/*/ultar_ipv4; do busybox grep -q address=$B \$f && echo metric $METRIC_B > \$f; done;"
QARGS="-netdev tap,id=n2,ifname=tap8,script=no,downscript=no -device virtio-net-pci,netdev=n2,mac=52:54:00:12:34:57" \
NETDEV="tap,id=n,ifname=tap7,script=no,downscript=no" SMP="${SMP:-2}" WAIT=150 timeout 400 python3 tools/kern-test/qtest.py "$IMG" \
  "firewall offen 8080" \
  "/bin/busybox sh -c 'busybox mkdir -p /tmp/w; busybox dd if=/dev/zero of=/tmp/w/k bs=1024 count=1 2>/dev/null; busybox dd if=/dev/zero of=/tmp/w/m bs=1048576 count=4 2>/dev/null; busybox httpd -p 8080 -h /tmp/w; i=0; until busybox grep -q address=$B /sys/class/net/*/ultar_ipv4 2>/dev/null || [ \$i -ge 60 ]; do i=\$((i+1)); busybox sleep 1; done; $SETM busybox sleep 45; busybox cat /proc/net/ultar_routes; for f in /sys/class/net/*/ultar_ipv4; do echo == \$f; busybox grep -E \"address|metric=|active=|link_changes|arp_requests_for_me|arp_replies\" \$f; done'" \
  > "$WORK/guest.log" 2>&1 || true
wait
grep -a -E "^== |address=|metric=|active=|link_changes|arp_requests_for_me|arp_replies|^[0-9.]+/[0-9]+ " "$WORK/guest.log" | grep -v busybox || true
cat "$WORK/host.txt"
if [ "$(grep -c '^ok ' "$WORK/host.txt")" -ge 7 ] && ! grep -q '^FAIL' "$WORK/host.txt"; then echo "ZWEI-NETZE: ALLES OK"; else echo "ZWEI-NETZE: FEHLER"; exit 1; fi
