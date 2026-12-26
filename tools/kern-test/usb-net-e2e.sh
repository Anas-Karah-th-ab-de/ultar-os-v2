#!/usr/bin/env bash
# USB-Netz des Ultar-Kerns in QEMU: Bind, MAC, DHCP-Lease von slirp, ping 10.0.2.2, TCP zum Host
# (nettest mit Treiber-Argument), Abziehen (device_del) und erneutes Anstecken (device_add); beides noch dreimal, während
# Programme auf den anderen Prozessoren ständig am Netz sind (bis 25.12.2026 konnte das Gerät dabei stehen bleiben).
#   RNDIS  QEMUs usb-net Konfiguration 1 (Handy-Tethering): vollständig geprüft.
#   CDC-ECM QEMUs usb-net Konfiguration 2: der Treiber wählt – wie Linux – zuerst die RNDIS-
#          Konfiguration, wenn das Gerät beide anbietet; weil die kerninterne Auswahl der
#          Konfiguration nicht von außen umschaltbar ist, kann ECM an QEMUs Zwei-Konfigurations-
#          usb-net nicht vollständig geprüft werden und wird ehrlich als „übersprungen" gemeldet.
# Urteil: "USBNET: ALLES OK" nur wenn alles lief; sonst "USBNET: TEILWEISE <liste>" bzw. FEHLER.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-}"
if [ -z "$IMG" ]; then IMG=1 bash scripts/build-kern.sh >/dev/null; IMG=out/ultar-kern-esp.img; fi
WORK=$(mktemp -d)
PORT=$((20000 + RANDOM % 20000))

# Host-Seite der TCP-Prüfung: antwortet auf jede Zeile mit "OK <zeile>"
python3 - "$PORT" > "$WORK/listener.log" 2>&1 <<'PY' &
import socket, sys, threading
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", int(sys.argv[1]))); s.listen(8)
def serve(c):
    with c:
        f = c.makefile("rb"); line = f.readline().strip()
        print("listener:", line.decode(errors="replace"), flush=True)
        c.sendall(b"OK " + line + b"\n")
while True:
    c, _ = s.accept(); threading.Thread(target=serve, args=(c,), daemon=True).start()
PY
LISTENER=$!
# (ein Ausfall des Namensdienstes dieses Rechners zählt nicht gegen den Kern, OFFEN-PLAN 7.35 r)
source tools/kern-test/namensdienst.sh; dns_watch "$WORK"
trap 'kill $LISTENER $DNS_WATCH 2>/dev/null; rm -rf "$WORK"' EXIT
sleep 0.5

fail=0
skipped=()

# ein QEMU-Lauf: nettest, ping, dann die angegebenen Zusatzbefehle (Monitor mit "!", Shell-Kommandos)
run() {
  local log="$1"; shift
  dns_run "$log" env PREARGS="-device qemu-xhci,id=xhci" QARGS="-monitor unix:$WORK/mon,server,nowait" MONITOR="$WORK/mon" \
    NETDEV="user,id=n" NIC="usb-net,bus=xhci.0,id=unet" SMP="${SMP:-2}" WAIT="${WAIT:-160}" \
    timeout 700 python3 tools/kern-test/qtest.py "$IMG" "$@"
}

# --- RNDIS: Bind, MAC, DHCP, ping, TCP, unplug, replug
LOG="$WORK/rndis.log"
run "$LOG" \
  "/bin/nettest usb-rndis $PORT" \
  "ping 10.0.2.2" \
  "!device_del unet" \
  "!device_add usb-net,bus=xhci.0,id=unet,netdev=n" "ping 10.0.2.2" "ping 10.0.2.2" \
  "/bin/nettest usb-rndis $PORT"
echo "---- RNDIS ----"
grep -aE "usb0:|usb1:|entfernt|NETTEST|Antwort von|keine Antwort|PANIK|panik" "$LOG" || true
if [ "$(grep -ac '^NETTEST: ALLES OK' "$LOG" || true)" = 2 ] \
   && grep -aq "Antwort von 10.0.2.2" "$LOG" \
   && grep -aq "usb0: RNDIS" "$LOG" \
   && grep -aq "entfernt" "$LOG" \
   && grep -aq "usb1: RNDIS" "$LOG" \
   && ! grep -aqiE "kernel panic|PANIK" "$LOG"; then
  echo "ok    RNDIS: bind, MAC/DHCP/TCP ($(grep -aoE 'DHCP lease [^ ]+ router [^ ]+' "$LOG" | head -1)), ping, unplug, replug"
else
  echo "FAIL  RNDIS"; fail=1
fi

# --- pulled out and put in again while programs use the network all the time
LOG="$WORK/last.log"
cat > "$WORK/last.sh" <<'EOS'
b=/bin/busybox
for i in 1 2; do while [ ! -e /tmp/ende ]; do /bin/weckziel netz 48 100 > /dev/null; done & done
# until grep finds a card (0) or finds none (1). Anything else is a program that did not run and says nothing about the card: until
# 26.12.2026 such a one counted as "none", and only for want of memory did this ever go on
bis() {
  while :; do
    $b grep -q "usb[0-9]*:" /proc/net/dev; r=$?
    [ $r = "$1" ] && return
    [ $r -gt 1 ] && echo "LAST-FEHLER grep $r"
    $b sleep 0.1
  done
}
$b sleep 2; echo LAST-LAEUFT
# `ip link` asks over netlink, and says the same
ip() { $b ip link | $b grep -c " usb[0-9]*:"; }
for i in 1 2 3; do
  bis 1; [ "$(ip)" = 0 ] || echo "LAST-FEHLER ip link names a card that was pulled out"; echo "WEG-$i"
  bis 0; [ "$(ip)" = 1 ] || echo "LAST-FEHLER ip link does not name exactly the one card"; echo "DA-$i"
done
$b touch /tmp/ende; wait; echo LAST-ENDE
EOS
cp "$IMG" "$WORK/esp.img"; mcopy -o -i "$WORK/esp.img" "$WORK/last.sh" ::/bin/last.sh
steps=("@/bin/busybox sh /bin/last.sh" "?LAST-LAEUFT")
for i in 1 2 3; do steps+=("!device_del unet" "?WEG-$i" "!device_add usb-net,bus=xhci.0,id=unet,netdev=n" "?DA-$i"); done
IMG="$WORK/esp.img" SMP=4 WAIT=60 run "$LOG" "${steps[@]}" "?LAST-ENDE"
if grep -aq "^LAST-ENDE" "$LOG" && ! grep -aqiE "kernel panic|PANIK|LAST-FEHLER|cannot allocate memory" "$LOG"; then
  echo "ok    RNDIS: unplugged and replugged three times under load"
else
  echo "FAIL  RNDIS: unplugged and replugged under load"; fail=1
  { grep -aiE "LAST-FEHLER|cannot allocate memory" "$LOG" || true; } | sort | uniq -c | head -5; tail -c 1500 "$LOG"
fi

# --- CDC-ECM: an QEMUs usb-net nicht vollständig prüfbar (siehe Kopf) → ehrlicher Skip
skipped+=("cdc-ecm (QEMU usb-net bindet zuerst RNDIS-Konfiguration 1; ECM braucht einen echten ECM-Dongle)")

if [ "$fail" = 0 ] && [ "${#skipped[@]}" = 0 ]; then
  echo "USBNET: ALLES OK"
elif [ "$fail" = 0 ]; then
  echo "USBNET: TEILWEISE ${skipped[*]}"
else
  echo "USBNET: FEHLER"; exit 1
fi