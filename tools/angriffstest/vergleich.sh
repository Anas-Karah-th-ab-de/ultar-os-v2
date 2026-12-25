#!/bin/bash
# Same attack, two systems (docs/archiv/integration/angriffstest.md, OFFEN-PLAN AT-1): one system at a time boots in QEMU
# on the same virtual network card (e1000, OVMF, 2 GiB, 2 processors, a throw-away overlay), gets its address
# from the attacker's DHCP, and the attacker - a Linux network namespace on the same bridge, no route anywhere
# else - runs the same list with the same counts against it:
#   TCP scan of all 65535 ports (open / closed answers with RST / filtered) and ping (tools/kern-test/angriff.py),
#   UDP: requests for DNS, NTP, NetBIOS, SNMP, SSDP, mDNS, LLMNR, the Ultar mesh port, 50 closed ports (do they
#   answer with ICMP "unreachable"?), the first line of every open TCP port (which service), then 15 000 broken
#   frames, 10 000 ARP, 2 x 5000 SYN (ports 22 and 47810), and afterwards: does it still answer ARP, did its
#   kernel stop (serial console), what is open now.
#   ultar   the installed Ultar OS disk of this tree (tools/vm/make-vmware.sh, CHECK=0; VMDK=<disk> uses a built one)
#   ubuntu  the Ubuntu 26.04 server cloud image as Canonical publishes it (signature and checksum checked;
#           UBUNTU_IMG=<file> uses a downloaded one). cloud-init gets nothing but a measurement that only reads
#           (ubuntu-innen.py: listening sockets, processes and their users, set-uid programs, system call filter).
#   ubuntu-desktop  Ubuntu 26.04 Desktop, installed onto an empty disk by its own installer without a network (its
#           "default selection", autoinstall) from the ISO that lies on this computer: UBUNTU_DESKTOP_ISO=<file>
#           (~/.cache/ultar-vergleich/ubuntu-26.04-desktop-amd64.iso) with Canonical's SHA256SUMS and SHA256SUMS.gpg
#           beside it. Nothing is loaded; without the ISO the side is "NICHT GEMESSEN" (exit 0). The installed disk is
#           kept beside the ISO for the next run. The same measurement runs once after the start, nobody signed in -
#           as Ultar behind its lock screen.
# Then the same attacking program on both (APP=0: not): ultar-launcher-testapp, the malicious app of the launcher
# test - on Ultar as a store app in its cell on the Ultar kernel (tools/kern-test/launcher-e2e.sh, shipped launcher
# settings) and as a Linux program of another system from a package (foreign-app-kern.sh ATTACK=1), on Ubuntu as an
# ordinary program of the person (ubuntu-innen.py; TESTAPP=<file> uses a built one).
# "vergleich.sh ultar|ubuntu instanz" only starts the system on that network and waits (a test instance for an
# attack of one's own, tools/angriffstest/prompt.md): attacker shell `sudo ip netns exec vgk1 bash`.
# Needs root or sudo -n (bridge, tap, the namespace); QEMU runs as the caller. ACCEL=kvm|tcg (default: kvm when
# /dev/kvm is writable). Writes out/vergleich/<system>.json (+ -serial.log, -*.json of each step); verdict line
# "VERGLEICH <system>: GEMESSEN" - or "FEHLER" when the run could not measure, or when Ultar's kernel stopped.
# The table: python3 tools/angriffstest/vergleich.py bericht out/vergleich/{ultar,ubuntu}.json OUT.json OUT.md \
#   [out/vergleich/ubuntu-desktop.json]
set -u
R=$(cd "$(dirname "$0")/../.." && pwd); cd "$R"
SYS=${1:-}; MODE=${2:-messen}
case "$SYS" in ultar|ubuntu|ubuntu-desktop) ;; *) echo "usage: $0 ultar|ubuntu|ubuntu-desktop [instanz]"; exit 2 ;; esac
if [ "$(id -u)" = 0 ]; then S=""; else S="sudo -n"; fi
OUT=${OUT:-out/vergleich}; mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
# nothing of an earlier run is taken for this one's
for f in "" -scan1 -udp -banner -fuzz -arp -syn22 -syn47810 -leben -scan2; do rm -f "$OUT/$SYS$f.json"; done
T=$(mktemp -d "${TMPDIR:-/tmp}/vergleich.XXXXXX")
ACCEL=${ACCEL:-$([ -w /dev/kvm ] && echo kvm || echo tcg)}
CODE=/usr/share/OVMF/OVMF_CODE_4M.fd; VARS=/usr/share/OVMF/OVMF_VARS_4M.fd
IP=10.79.0.2; MEM=2048
UBUNTU_DIR=https://cloud-images.ubuntu.com/releases/resolute/${UBUNTU_RELEASE:-release-20261129}
UBUNTU_FILE=ubuntu-26.04-server-cloudimg-amd64.img
fail() { echo "VERGLEICH $SYS: FEHLER ($*)"; exit 1; }
ISO=${UBUNTU_DESKTOP_ISO:-$HOME/.cache/ultar-vergleich/ubuntu-26.04-desktop-amd64.iso}
[ "$SYS" != ubuntu-desktop ] || [ -f "$ISO" ] \
  || { echo "VERGLEICH $SYS: NICHT GEMESSEN (no $ISO on this computer; docs/archiv/integration/angriffstest.md)"; exit 0; }
# the attacker: angriff.py for what the kernel's own attack test does, vergleich.py for the rest
A() { $S ip netns exec vgk1 python3 -I "$R/tools/kern-test/angriff.py" "$@"; }
V() { $S ip netns exec vgk1 python3 -I "$R/tools/angriffstest/vergleich.py" "$@"; }
ab() {
  [ -f "$T/dnsmasq.pid" ] && $S kill "$(cat "$T/dnsmasq.pid")" 2>/dev/null
  $S ip netns pids vgk1 2>/dev/null | xargs -r $S kill -9; $S ip netns del vgk1 2>/dev/null
  $S ip link del v-vgk1 2>/dev/null; $S ip link del vgkbr 2>/dev/null; $S ip link del vgktap 2>/dev/null; true
}
ende() { [ -n "${Q:-}" ] && kill "$Q" 2>/dev/null; ab; rm -rf "$T"; }
for t in qemu-system-x86_64 qemu-img python3 dnsmasq ip; do command -v $t >/dev/null || PATH=$PATH:/usr/sbin:/sbin; command -v $t >/dev/null || fail "$t missing"; done
[ -r "$CODE" ] && [ -r "$VARS" ] || fail "OVMF missing (apt install ovmf)"
# seed <name> <file>...: a small disk "cidata" with these files of $T
seed() {
  local iso=$1; shift
  if command -v genisoimage >/dev/null; then (cd "$T" && genisoimage -quiet -o "$iso" -V cidata -J -r "$@") || fail "seed"
  else (cd "$T" && xorriso -as mkisofs -quiet -o "$iso" -V cidata -J -r "$@") || fail "seed (genisoimage or xorriso)"; fi
}
# the same attacking program as Ultar's launcher test runs in its cell: static, handed to Ubuntu on the seed
testapp() {
  if [ -z "${TESTAPP:-}" ]; then
    RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --locked --release --target x86_64-unknown-linux-gnu \
      -p ultar-launcher --bin ultar-launcher-testapp >"$OUT/ubuntu-testapp-build.log" 2>&1 \
      || { tail -20 "$OUT/ubuntu-testapp-build.log"; fail "build of the test program"; }
    TESTAPP=${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/ultar-launcher-testapp
  fi
  cp "$TESTAPP" "$T/testapp" || fail "test program"
}

# ---- the disk of the system under test (an overlay: the system starts as delivered and nothing is kept)
case "$SYS" in
ultar)
  if [ -z "${VMDK:-}" ]; then
    mkdir -p out/vmware; PW=out/vmware/vergleich.password
    (umask 077; head -c 12 /dev/urandom | od -An -tu1 | tr -dc 0-9 | head -c 12 >"$PW"; echo >>"$PW")
    ACCEL=$ACCEL VM_PASSWORD_FILE="$PW" CHECK=0 bash tools/vm/make-vmware.sh >"$OUT/ultar-build.log" 2>&1 \
      || { tail -20 "$OUT/ultar-build.log"; fail "build"; }
    VMDK=out/vmware/UltarOS-v2/UltarOS-v2.vmdk
  fi
  qemu-img create -q -f qcow2 -F vmdk -b "$(cd "$(dirname "$VMDK")" && pwd)/$(basename "$VMDK")" "$T/disk.qcow2" || fail "overlay"
  DISK=(-drive "file=$T/disk.qcow2,if=none,id=d0,format=qcow2" -device nvme,serial=ultar0,drive=d0)
  NAME="Ultar OS $(cat tools/release/VERSION 2>/dev/null) Desktop (VM-Abbild aus $(git rev-parse --short=8 HEAD 2>/dev/null))"
  ;;
ubuntu)
  IMG=${UBUNTU_IMG:-}
  if [ -z "$IMG" ]; then
    C=${UBUNTU_CACHE:-out/vergleich-cache}; mkdir -p "$C"
    curl -fsSL -o "$C/SHA256SUMS" "$UBUNTU_DIR/SHA256SUMS" && curl -fsSL -o "$C/SHA256SUMS.gpg" "$UBUNTU_DIR/SHA256SUMS.gpg" || fail "download SHA256SUMS"
    gpgv --keyring /usr/share/keyrings/ubuntu-cloudimage-keyring.gpg "$C/SHA256SUMS.gpg" "$C/SHA256SUMS" 2>"$T/gpgv" \
      || { cat "$T/gpgv"; fail "signature of SHA256SUMS (apt install ubuntu-cloudimage-keyring)"; }
    want=$(grep " \*$UBUNTU_FILE\$" "$C/SHA256SUMS" | cut -d' ' -f1)
    [ -n "$want" ] || fail "$UBUNTU_FILE not in SHA256SUMS"
    if [ ! -f "$C/$UBUNTU_FILE" ] || [ "$(sha256sum "$C/$UBUNTU_FILE" | cut -d' ' -f1)" != "$want" ]; then
      curl -fsSL -o "$C/$UBUNTU_FILE" "$UBUNTU_DIR/$UBUNTU_FILE" || fail "download $UBUNTU_FILE"
    fi
    [ "$(sha256sum "$C/$UBUNTU_FILE" | cut -d' ' -f1)" = "$want" ] || fail "checksum of $UBUNTU_FILE"
    IMG=$C/$UBUNTU_FILE
  fi
  qemu-img create -q -f qcow2 -F qcow2 -b "$(cd "$(dirname "$IMG")" && pwd)/$(basename "$IMG")" "$T/disk.qcow2" 8G || fail "overlay"
  # cloud-init: no user data but the measurement (no packages, no updates, no key, no password)
  { echo "#cloud-config"
    echo "# tools/angriffstest/vergleich.sh: only a measurement that reads; nothing else differs from the image"
    echo "write_files:"
    echo "  - path: /var/tmp/ubuntu-innen.py"
    echo "    permissions: '0755'"
    echo "    encoding: b64"
    echo "    content: $(base64 -w0 tools/angriffstest/ubuntu-innen.py)"
    echo "runcmd:"
    echo "  - [python3, /var/tmp/ubuntu-innen.py]"; } >"$T/user-data"
  printf 'instance-id: vergleich\nlocal-hostname: ubuntu\n' >"$T/meta-data"
  SEED=(user-data meta-data)
  [ "${APP:-1}" != 1 ] || { testapp; SEED+=(testapp); }
  seed seed.iso "${SEED[@]}"
  DISK=(-drive "file=$T/disk.qcow2,if=virtio,format=qcow2" -drive "file=$T/seed.iso,if=virtio,format=raw,readonly=on")
  NAME="Ubuntu 26.04 Server, Cloud-Abbild ${UBUNTU_RELEASE:-release-20261129} (Standard)"
  ;;
ubuntu-desktop)
  MEM=4096   # Canonical's least for the desktop
  # shellcheck source=tools/angriffstest/ubuntu-desktop.sh
  source tools/angriffstest/ubuntu-desktop.sh
  desktop_platte "$ISO"   # DESKTOP: the disk its installer made
  qemu-img create -q -f qcow2 -F qcow2 -b "$DESKTOP" "$T/disk.qcow2" || fail "overlay"
  : >"$T/leer"; SEED=(leer); [ "${APP:-1}" != 1 ] || { testapp; SEED+=(testapp); }
  seed seed.iso "${SEED[@]}"
  DISK=(-drive "file=$T/disk.qcow2,if=virtio,format=qcow2" -drive "file=$T/seed.iso,if=virtio,format=raw,readonly=on")
  NAME="Ubuntu 26.04 Desktop, installiert mit der Standardauswahl ($(basename "$ISO"))"
  ;;
esac

# ---- the network: bridge, the system's tap (owned by the caller), the attacker's namespace with DHCP only
# one run at a time on a computer: the names are fixed, and `ab` takes down what another run (a second runner here) uses
LOCK=/tmp/ultar-vergleich.lock; (umask 000; : >>"$LOCK") 2>/dev/null
exec 9<"$LOCK" && flock -w "${WARTEN:-5400}" 9 || fail "another comparison holds the network vgk1 ($LOCK)"
ab; trap ende EXIT
$S ip link add vgkbr type bridge && $S ip link set vgkbr up || fail "no bridge (root or sudo -n needed)"
$S ip tuntap add vgktap mode tap user "$(id -u)"; $S ip link set vgktap master vgkbr up
$S ip netns add vgk1; $S ip link add v-vgk1 type veth peer name e0 netns vgk1; $S ip link set v-vgk1 master vgkbr up
$S ip -n vgk1 addr add 10.79.0.1/24 dev e0; $S ip -n vgk1 link set e0 up; $S ip -n vgk1 link set lo up
# DHCP for this one address, the attacker as router (as in a home network; it routes nowhere), no name server
# (--port=0: no DNS). --dhcp-ignore-clid: the lease belongs to the MAC - Ubuntu's initramfs (dracut, networkd)
# may ask first with another client id; without this the one address stays with it and the booted system gets
# "no address available" (seen under TCG, 12.12.2026)
$S ip netns exec vgk1 dnsmasq --port=0 --no-resolv --no-hosts --interface=e0 --bind-interfaces --dhcp-ignore-clid \
  --dhcp-range=$IP,$IP,255.255.255.0,12h --dhcp-option=3,10.79.0.1 --dhcp-option=6 --dhcp-leasefile="$T/leases" \
  --pid-file="$T/dnsmasq.pid" --log-dhcp --log-facility="$T/dnsmasq.log" || fail "dnsmasq"

cp "$VARS" "$T/vars.fd"
CPU=$([ "$ACCEL" = kvm ] && echo host || echo max)
timeout "$([ "$MODE" = instanz ] && echo 0 || echo 3600)" qemu-system-x86_64 -machine q35 -accel "$ACCEL" -cpu "$CPU" -m "$MEM" -smp 2 \
  -drive "if=pflash,format=raw,readonly=on,file=$CODE" -drive "if=pflash,format=raw,file=$T/vars.fd" \
  "${DISK[@]}" -netdev tap,id=n,ifname=vgktap,script=no,downscript=no -device e1000,netdev=n,mac=52:54:00:79:00:02 \
  -display none -monitor none -serial "file:$OUT/$SYS-serial.log" >"$T/qemu.out" 2>&1 &
Q=$!
SLOW=$([ "$ACCEL" = kvm ] && echo 1 || echo 4)

# ---- wait for the address, then for the system to settle
for i in $(seq $((300 * SLOW))); do
  grep -q "$IP" "$T/leases" 2>/dev/null && break
  kill -0 $Q 2>/dev/null || { tail -20 "$T/qemu.out"; fail "QEMU ended before the address"; }
  sleep 1
done
grep -q "$IP" "$T/leases" 2>/dev/null || { tail -c 3000 "$OUT/$SYS-serial.log"; fail "no DHCP lease"; }
echo "$SYS: address after ${i} s"
if [ "$SYS" != ultar ]; then
  for i in $(seq $((600 * SLOW))); do grep -aq VERGLEICH-INNEN-END "$OUT/$SYS-serial.log" && break; sleep 1; done
  grep -aq VERGLEICH-INNEN-END "$OUT/$SYS-serial.log" || { tail -c 3000 "$OUT/$SYS-serial.log"; fail "no measurement from the system itself"; }
else
  sleep "${SETTLE:-$((120 * SLOW))}"   # the desktop's services and the lock screen are up
fi

# ---- "instanz": a test instance for an attacker of one's own (tools/angriffstest/prompt.md), no measurement
if [ "$MODE" = instanz ]; then
  echo "TESTINSTANZ $SYS läuft: $IP, serielle Konsole $OUT/$SYS-serial.log"
  echo "  Angreifer-Shell:  ${S:+sudo }ip netns exec vgk1 bash      (10.79.0.1, keine Route nach draußen)"
  echo "  Ende:             Strg+C (die Überlagerung wird verworfen)"
  wait $Q; exit 0
fi

# ---- the same attacks
step() { local name=$1; shift; local t=$(date +%s); "$@" >"$OUT/$SYS-$name.json" 2>>"$OUT/$SYS-attacker.err"; echo "$(( $(date +%s) - t )) s  $name"; }
step scan1  A scan $IP
step udp    V udp $IP
OPEN=$(python3 -c "import json;print(' '.join(map(str,json.load(open('$OUT/$SYS-scan1.json'))['tcp_offen'])))" 2>/dev/null)
step banner V banner $IP $OPEN
step fuzz   A fuzz $IP e0 15000
step arp    A arpflut $IP e0 10000
step syn22  A synflut $IP e0 5000 22
step syn47810 A synflut $IP e0 5000 47810
sleep 10
step leben  V arp $IP e0
step scan2  A scan $IP
kill -0 $Q 2>/dev/null; QEMU_LEBT=$?
if [ "$SYS" = ultar ]; then PAT='PANIK|AUSNAHME|Doppelfehler|Kernstopp'; else PAT='Kernel panic|Oops:|BUG: '; fi
ABSTURZ=$(grep -aEq "$PAT" "$OUT/$SYS-serial.log" && echo true || echo false)
[ $QEMU_LEBT = 0 ] || ABSTURZ=true

# ---- the same attacking program: Ultar's side is the launcher test on the Ultar kernel (its malicious app is
# this program, launchtest gives it the list ubuntu-innen.py gives it on Ubuntu); Ubuntu's ran after its start.
if [ "$SYS" = ultar ] && [ "${APP:-1}" = 1 ]; then
  kill "$Q" 2>/dev/null; wait "$Q" 2>/dev/null; Q=
  t=$(date +%s)
  LOG="$OUT/ultar-app.log" VERBOSE=1 bash tools/kern-test/launcher-e2e.sh >"$OUT/ultar-app.out" 2>&1
  echo "$(( $(date +%s) - t )) s  app ($(tail -1 "$OUT/ultar-app.out"))"
  # and once more as a Linux program of another system (OFFEN-PLAN 7.22 a): from a package, in the cell of such an app
  t=$(date +%s)
  LOG="$OUT/ultar-fremd-app.log" ATTACK=1 bash tools/kern-test/foreign-app-kern.sh >"$OUT/ultar-fremd-app.out" 2>&1
  echo "$(( $(date +%s) - t )) s  fremd-app ($(tail -1 "$OUT/ultar-fremd-app.out"))"
fi

# ---- one file per system
python3 -I - "$OUT" "$SYS" "$NAME" "$ABSTURZ" "$ACCEL" <<'PY'
import json, subprocess, sys
out, sysname, name, crash, accel = sys.argv[1:6]
def load(step):
    try:
        return json.load(open(f"{out}/{sysname}-{step}.json"))
    except (OSError, ValueError):
        return {}
d = {"system": name, "beschleunigung": accel, "scan_vorher": load("scan1"), "udp": load("udp"), "banner": load("banner"),
     "angriffe": {"fuzz": load("fuzz"), "arpflut": load("arp"), "synflut_22": load("syn22"), "synflut_47810": load("syn47810")},
     "arp_nachher": load("leben"), "scan_nachher": load("scan2"), "absturz": crash == "true"}
def tool(*args):
    r = subprocess.run([sys.executable, "-I", "tools/angriffstest/vergleich.py", *args], capture_output=True, text=True)
    return json.loads(r.stdout or "{}")
if sysname != "ultar":
    d.update(tool("innen", f"{out}/{sysname}-serial.log"))
    d.update(tool("app", f"{out}/{sysname}-serial.log"))
else:
    try:
        d.update(tool("app", f"{out}/ultar-app.log"))
    except OSError:
        pass
    try:
        d["app_fremd"] = tool("app", f"{out}/ultar-fremd-app.log").get("app")
    except (OSError, ValueError):
        pass
    # which services run after the start and what each may do: the start protocol against the service files
    d.update(tool("ultar-innen", f"{out}/ultar-serial.log", "rootfs/etc/ultar/services"))
json.dump(d, open(f"{out}/{sysname}.json", "w"), indent=1, ensure_ascii=False)
s = d["scan_vorher"]
print(f"{sysname}: TCP offen {s.get('tcp_offen')}, RST {s.get('tcp_geschlossen_rst')}, Ping {s.get('ping')}, "
      f"UDP {[x['dienst'] for x in d['udp'].get('udp_antwort', [])]}, ICMP unerreichbar {d['udp'].get('udp_unerreichbar_gemeldet')}, "
      f"ARP danach {d['arp_nachher'].get('arp_antwort')}, Absturz {d['absturz']}")
a = (d.get("app") or {}).get("angriffe", {})
print(f"{sysname}: App-Angriff gelungen {[k for k, v in a.items() if not v['blockiert']]}, abgewehrt {sum(v['blockiert'] for v in a.values())}")
PY
[ -s "$OUT/$SYS-scan1.json" ] && [ -s "$OUT/$SYS-scan2.json" ] || { cat "$OUT/$SYS-attacker.err" 2>/dev/null | tail -20; fail "a scan did not run"; }
if [ "$SYS" = ultar ] && [ "$ABSTURZ" = true ]; then tail -c 4000 "$OUT/$SYS-serial.log"; fail "Ultar's kernel stopped under the attacks"; fi
echo "VERGLEICH $SYS: GEMESSEN"
