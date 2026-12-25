#!/usr/bin/env bash
# The USB host controller driven by a process (SECURITY-AUDIT V-07, docs/archiv/integration/usb-treiber.md):
# the switch \ultar\treiberprozess names the xHCI controller 1b36:000d, the kernel binds no driver to
# it, and ultar-usbtreiber drives it through /dev/ultar/pci behind VT-d and interrupt remapping; a
# boot keyboard and a boot mouse reach the kernel as virtual input devices (/dev/ultar/uinput).
#
#  - the kernel console starts the driver with the rights device_handle and input_inject and its
#    device window (`treiberprozess … +eingabe`);
#  - usbproz pruefe voll: both devices are input nodes, a key and the pointer arrive (the host types
#    and moves through the QEMU monitor), the keyboard is pulled and plugged in again;
#  - usbproz absturz: SIGKILL to the driver – its input nodes go, the kernel stops the controller
#    (bus mastering and messages off), the driver started again takes it over;
#  - usbproz pruefe over the restarted driver;
#  - the same with keyboard and mouse behind a USB hub (HUB=1): the driver serves the hub's ports;
#  - a USB network adapter (QEMU's `usb-net`, CDC-ECM) as the only network card (NETZ=1): the driver
#    announces it over the frame bridge; nettest runs the whole wired-network check over it (DHCP,
#    DNS, TCP to the host, ping, firewall), again after pulling and plugging the adapter and after
#    killing and restarting the driver; then the same adapter over RNDIS (`--rndis-zuerst`), the
#    protocol of phone tethering, with pulling and plugging;
#  - a USB tablet (TABLETT=1, QEMU's `usb-tablet`): the driver reads its report descriptor and the
#    position and click the host sets arrive at a virtual tablet; pulling it removes the node;
#  - a USB sound card (QEMU's `usb-audio`, USB Audio Class 1.0, output only): the driver announces it
#    over the sound bridge as /dev/ultar/pcm-usb0; pcmtest plays 2 s of 440 Hz through it at the
#    card's pace (the tone is in what QEMU wrote into a WAV file), again after pulling and plugging
#    the card (its node goes and comes) and after killing and restarting the driver;
#  - the camera bridge: in place of the driver a made-up one (`usbproz geber`) announces a camera
#    behind the controller and hands over pictures; a program reads the small and the full picture
#    from /dev/ultar/kamera(-voll), a second opener gets EBUSY, the node goes when the camera is
#    taken away (`usbproz kamera`);
#  - a scripted USB camera (kamera-usb.py, an isochronous one that refuses every video request before
#    its first SET_INTERFACE) behind the driver itself: kameratest reads its small and its full picture;
#  - a scripted USB microphone (the same script) that is muted and without gain when it is plugged in, as the one built into
#    the G1 seems to be (OFFEN-PLAN 4.1a): both drivers, the process and the kernel's own, open it, and pcmtest hears its tone;
#  - the Bluetooth bridge, again with a made-up driver (`usbproz bt-geber`, QEMU has no USB
#    Bluetooth controller): HCI_Reset answers, ACL data comes back, vendor commands EPERM, a
#    restarted driver serves the same node, the node goes when the controller is taken away
#    (`usbproz bt`);
#  - a USB stick (SPEICHER=<image>, QEMU's `usb-storage`): the driver announces it over the block
#    bridge as a disk of the kernel's block layer (docs/archiv/integration/block-bruecke.md); probe from the
#    console, its ext4 mounted and read by a program while keyboard and mouse go on working, the
#    stick pulled (a read fails at once, its mount goes, OFFEN-PLAN 9.10d) and plugged in again as a new disk, the driver killed and restarted –
#    with one processor (the waiting processor runs the driver itself) and with two;
#  - counter-check without the IOMMU: the kernel does not hand the controller over, its own driver
#    gen-xhci keeps it and the process ends with nothing to do; the sound card plays through the
#    kernel's own class driver behind /dev/ultar/pcm-usb0.
# TEILE=ton: only what measures the pace of sound (the sound card behind the process and, without the IOMMU, behind the
# kernel's driver; in the CI a gate of its own that runs alone), TEILE=rest: the others, TEILE=kamera, TEILE=mikrofon: only
# the scripted camera or microphone. Without it: everything.
# Needs the image of `IMG=1 bash scripts/build-kern.sh`. Verdict line: USB-TREIBER: ALLES OK.
# Log: $USB_TREIBER_LOG (default out/usb-treiber.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${USB_TREIBER_LOG:-out/usb-treiber.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/usb-treiber.XXXXXX")
# the host side of nettest's TCP check: answers every line with "OK <line>"; a port another program
# holds ends the listener at once – take the next one
cat > "$SCRATCH/listener.py" <<'PY'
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
LISTENER=
for _ in 1 2 3 4 5; do
  PORT=$((20000 + RANDOM % 12000))
  python3 "$SCRATCH/listener.py" "$PORT" > "$SCRATCH/listener.log" 2>&1 &
  LISTENER=$!
  sleep 0.5
  kill -0 "$LISTENER" 2>/dev/null && break
  LISTENER=
done
[ -n "$LISTENER" ] || { echo "FAIL  usb-treiber: no free port for the host listener"; exit 1; }
# (an outage of this machine's name service does not count against the kernel, OFFEN-PLAN 7.35 r)
source tools/kern-test/namensdienst.sh; dns_watch "$SCRATCH"
trap 'kill $LISTENER $DNS_WATCH 2>/dev/null; rm -rf "$SCRATCH"' EXIT
source tools/kern-test/gate-bin.sh; gate_bin usb-treiber "${USB_TREIBER_TARGET:-$SCRATCH/target}" -p ultar-usbtreiber
gate_bin usb-treiber "${USB_TREIBER_TARGET:-$SCRATCH/target}" -p ultar-call --example pcmtest --example kameratest
cp "$IMG" "$SCRATCH/esp.img"
# room for the driver: the CI image also carries the compositor (static, large), which this gate does
# not use - without this the 64 MiB image of the CI runner is full ("Disk full" at mcopy)
mdel -i "$SCRATCH/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mcopy -i "$SCRATCH/esp.img" "$BIN/ultar-usbtreiber" "$BIN/examples/pcmtest" "$BIN/examples/kameratest" ::/bin/ || { echo "FAIL  usb-treiber: copy into the image"; exit 1; }
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
printf '1b36:000d\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
START="treiberprozess /bin/ultar-usbtreiber 1b36:000d +eingabe"
KARTE_TON="usb-audio,bus=xhci.0,audiodev=snd,serial=S-1,id=ton"
PCM_USB="/bin/pcmtest /dev/ultar/pcm-usb0 --output-only"
fail=0
# keyboard, mouse, hub, network adapter, tablet
eingabe_und_netz() {
SMP="${SMP:-2}" timeout 1200 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "$START" "/bin/usbproz pruefe voll" "/bin/usbproz absturz" "$START" "/bin/usbproz pruefe" "zeige /proc/ultar/pci-griffe" > "$LOG" 2>&1 || true
count() { grep -acF -- "$1" "$LOG" || true; }
want() { # <count> <text>
  local n; n=$(count "$2")
  if [ "$n" = "$1" ]; then echo "ok    usb-treiber: $2 (x$n)"; else echo "FAIL  usb-treiber: $2 (x$n, erwartet $1)"; fail=1; fi
}
want 1 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
want 2 "die rechte device_handle und input_inject"
want 2 "xhci gebunden"
want 2 "USBPROZ-PRUEFE: ALLES OK"
want 1 "USBPROZ-ABSTURZ: ALLES OK"
want 1 "geraet weg"
for expect in "interrupt remapping on at" "freigegeben: bus-master aus, meldungen aus"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    usb-treiber: $expect"; else echo "FAIL  usb-treiber: $expect"; fail=1; fi
done
# the same behind a hub: the driver powers the hub's ports, attaches what is plugged in there and
# follows the hub's status endpoint when the keyboard goes and comes (the hub sits at root port 6:
# port 2 of the controller's USB 2 half)
HUB=1 SMP="${SMP:-2}" timeout 1200 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "$START" "/bin/usbproz pruefe voll" "/bin/usbproz absturz" "$START" "/bin/usbproz pruefe" > "$LOG.hub" 2>&1 || true
hub() { # <count> <text>
  local n; n=$(grep -acF -- "$2" "$LOG.hub" || true)
  if [ "$n" = "$1" ]; then echo "ok    usb-treiber hub: $2 (x$n)"; else echo "FAIL  usb-treiber hub: $2 (x$n, erwartet $1)"; fail=1; fi
}
hub 2 "hub mit 8 anschluessen"
hub 2 "anschluss 6.2: maus"
hub 3 "anschluss 6.1: tastatur"
hub 1 "anschluss 6.1: geraet weg"
hub 2 "USBPROZ-PRUEFE: ALLES OK"
hub 1 "USBPROZ-ABSTURZ: ALLES OK"
# a USB network adapter as the only network card: the frames of the kernel's stack go through the
# driver process (QEMU's adapter offers RNDIS first and CDC-ECM second; the driver takes the standard class)
dns_run "$LOG.netz" env NETZ=1 SMP="${SMP:-2}" timeout 1500 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "$START" "?netzadapter eth" "/bin/nettest treiberprozess $PORT" \
  '!device_del unet' "?geraet weg" '!device_add $KARTE' "?netzadapter eth" "/bin/nettest treiberprozess $PORT" \
  "/bin/usbproz absturz" "$START" "?netzadapter eth" "/bin/nettest treiberprozess $PORT" "zeige /proc/ultar/pci-griffe"
netz() { # <count> <text>
  local n; n=$(grep -acF -- "$2" "$LOG.netz" || true)
  if [ "$n" = "$1" ]; then echo "ok    usb-treiber netz: $2 (x$n)"; else echo "FAIL  usb-treiber netz: $2 (x$n, erwartet $1)"; fail=1; fi
}
netz 3 "(cdc-ecm)"
netz 3 "(treiberprozess, rahmenbruecke)"
netz 3 "NETTEST: ALLES OK"
netz 1 "USBPROZ-ABSTURZ: ALLES OK"
netz 1 "netz eth0 verbunden"
# the same adapter over RNDIS: what a phone that shares its connection speaks
dns_run "$LOG.rndis" env NETZ=1 SMP="${SMP:-2}" timeout 1200 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "$START -- --rndis-zuerst" "?netzadapter eth" "/bin/nettest treiberprozess $PORT" \
  '!device_del unet' "?geraet weg" '!device_add $KARTE' "?netzadapter eth" "/bin/nettest treiberprozess $PORT"
for pair in "2:(rndis)" "2:NETTEST: ALLES OK" "0:(cdc-ecm)"; do
  n=$(grep -acF -- "${pair#*:}" "$LOG.rndis" || true)
  if [ "$n" = "${pair%%:*}" ]; then echo "ok    usb-treiber rndis: ${pair#*:} (x$n)"; else echo "FAIL  usb-treiber rndis: ${pair#*:} (x$n, erwartet ${pair%%:*})"; fail=1; fi
done
# a pointer with absolute coordinates: placed by its report descriptor, not by the boot protocol
TABLETT=1 SMP="${SMP:-2}" timeout 900 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "$START" "/bin/usbproz tablett" '!device_del tab' "?anschluss 7: geraet weg" > "$LOG.tablett" 2>&1 || true
for expect in "anschluss 7: tablett" "USBPROZ-TABLETT: ALLES OK" "anschluss 7: geraet weg"; do
  if grep -aqF -- "$expect" "$LOG.tablett"; then echo "ok    usb-treiber tablett: $expect"; else echo "FAIL  usb-treiber tablett: $expect"; fail=1; fi
done
}
# a USB sound card: the sound of /dev/ultar/pcm-usb0 crosses the sound bridge and the driver process
ton() {
QARGS="-audiodev wav,id=snd,path=$SCRATCH/usb.wav -device $KARTE_TON" SMP="${SMP:-2}" timeout 1200 \
  python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" "$START" "?tonkarte pcm-usb0" "$PCM_USB" \
  '!device_del ton' "?tonkarte abgemeldet" "!device_add $KARTE_TON" "?tonkarte pcm-usb0" "$PCM_USB" \
  "/bin/usbproz absturz" "$START" "?tonkarte pcm-usb0" "$PCM_USB" "/bin/tonproz liste pcm-usb0 spielt=ja nimmt_auf=nein kennung=46f4:0002 serie=S-1" \
  "zeige /proc/ultar/ton" "zeige /proc/ultar/pci-griffe" > "$LOG.ton" 2>&1 || true
for pair in "3:-> /dev/ultar/pcm-usb0 (nur ausgabe, treiberprozess, tonbruecke)" "3:PCM: ALLES OK" \
    "1:-> tonkarte abgemeldet" "1:USBPROZ-ABSTURZ: ALLES OK" "1:TONPROZ-LISTE: ALLES OK" "1:name=QEMU USB Audio"; do
  n=$(grep -acF -- "${pair#*:}" "$LOG.ton" || true)
  if [ "$n" = "${pair%%:*}" ]; then echo "ok    usb-treiber ton: ${pair#*:} (x$n)"; else echo "FAIL  usb-treiber ton: ${pair#*:} (x$n, erwartet ${pair%%:*})"; fail=1; fi
done
# pcmtest opens the output twice in every run (first by itself, then with the input): between the two the driver may see no
# gap, so each of the three runs starts it once or twice
n=$(grep -acF -- "usbtreiber: tonkarte laeuft: ausgabe 48000 hz" "$LOG.ton" || true)
if [ "$n" -ge 3 ] && [ "$n" -le 6 ]; then echo "ok    usb-treiber ton: ausgabe gestartet (x$n)"; else echo "FAIL  usb-treiber ton: ausgabe gestartet (x$n, erwartet 3 bis 6)"; fail=1; fi
python3 - "$SCRATCH/usb.wav" <<'PY' || fail=1
import math, os, struct, sys
raw = open(sys.argv[1], "rb").read() if os.path.exists(sys.argv[1]) else b""
if raw[:4] != b"RIFF" or len(raw) < 44:
    sys.exit("FAIL  usb-treiber ton: no WAV file (%d bytes)" % len(raw))
ch, rate = struct.unpack("<HI", raw[22:28])
body = raw[44:]
n = len(body) // (2 * ch)
mono = struct.unpack("<%dh" % (n * ch), body[: n * ch * 2])[0::ch]
loud = [i for i, s in enumerate(mono) if abs(s) > 2000]
if len(loud) < rate:
    sys.exit("FAIL  usb-treiber ton: only %d loud samples of %d in the WAV file" % (len(loud), len(mono)))
part = mono[loud[0]:loud[0] + rate // 2]
def power(hz):
    k = 2 * math.cos(2 * math.pi * hz / rate); a = b = 0.0
    for x in part:
        a, b = x + k * a - b, a
    return a * a + b * b - k * a * b
if power(440) < 50 * power(300):
    sys.exit("FAIL  usb-treiber ton: no 440 Hz in what the card played")
print("ok    usb-treiber ton: 440 Hz in what the card played (%d loud frames)" % len(loud))
PY
}
# a scripted camera behind the driver itself
kamera() {
local cam
python3 tools/kern-test/kamera-usb.py "$SCRATCH/cam.sock" "$SCRATCH/cam.log" iso & cam=$!
for _ in $(seq 50); do [ -S "$SCRATCH/cam.sock" ] && break; sleep 0.1; done
QARGS="-chardev socket,id=cam,path=$SCRATCH/cam.sock -device usb-redir,chardev=cam,bus=xhci.0" SMP="${SMP:-2}" timeout 600 \
  python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" "$START" "?-> /dev/ultar/kamera" "/bin/kameratest" \
  "/bin/kameratest /dev/ultar/kamera-voll" > "$LOG.usbkamera" 2>&1 || true
kill $cam 2>/dev/null; wait $cam 2>/dev/null
for pair in "1:-> /dev/ultar/kamera (320x240, voll 1280x720, treiberprozess, kamerabruecke)" "2:KAMERA: ALLES OK"; do
  n=$(grep -acF -- "${pair#*:}" "$LOG.usbkamera" || true)
  if [ "$n" = "${pair%%:*}" ]; then echo "ok    usb-treiber usb camera: ${pair#*:} (x$n)"; else echo "FAIL  usb-treiber usb camera: ${pair#*:} (x$n, erwartet ${pair%%:*})"; fail=1; fi
done
}
# a scripted microphone that is shut when it is plugged in, behind the process (IOMMU) and behind the kernel's own driver
mikrofon() {
local mic way ready
for way in 1 0; do
  ready="?tonkarte mic-usb0"; [ $way = 1 ] || ready="?nichts zu tun"
  # (a socket of its own: the file of the round before is there before its successor listens)
  python3 tools/kern-test/kamera-usb.py "$SCRATCH/mic$way.sock" "$SCRATCH/mic.log" mikro & mic=$!
  for _ in $(seq 50); do [ -S "$SCRATCH/mic$way.sock" ] && break; sleep 0.1; done
  IOMMU=$way QARGS="-chardev socket,id=mic,path=$SCRATCH/mic$way.sock -device usb-redir,chardev=mic,bus=xhci.0" SMP="${SMP:-2}" \
    timeout 600 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" "$START" "$ready" \
    "/bin/pcmtest /dev/ultar/mic-usb0 --nur-aufnehmen" > "$LOG.mikrofon$way" 2>&1 || true
  kill $mic 2>/dev/null; wait $mic 2>/dev/null
  for expect in "mute off at 1 controls, microphone set to 19 dB" "MIKROFON: ALLES OK"; do
    if grep -aqF -- "$expect" "$LOG.mikrofon$way"; then echo "ok    usb-treiber mikrofon (iommu $way): $expect"; else echo "FAIL  usb-treiber mikrofon (iommu $way): $expect"; fail=1; fi
  done
done
}
# the camera bridge with a made-up driver: the kernel's side of a camera behind the driver process
bruecken_und_stick() {
SMP="${SMP:-2}" timeout 900 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "treiberprozess /bin/usbproz 1b36:000d -- geber" "?USBPROZ-GEBER: BEREIT" "/bin/usbproz kamera" "?USBPROZ-GEBER: FERTIG" > "$LOG.kamera" 2>&1 || true
for expect in "-> /dev/ultar/kamera (320x240, voll 1280x720, treiberprozess, kamerabruecke)" "USBPROZ-KAMERA: ALLES OK" \
    "-> kamera abgemeldet" "USBPROZ-GEBER: FERTIG (abgemeldet: 0)"; do
  if grep -aqF -- "$expect" "$LOG.kamera"; then echo "ok    usb-treiber kamera: $expect"; else echo "FAIL  usb-treiber kamera: $expect"; fail=1; fi
done
# the Bluetooth bridge with a made-up driver
SMP="${SMP:-2}" timeout 900 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "treiberprozess /bin/usbproz 1b36:000d -- bt-geber" "?USBPROZ-BTGEBER: BEREIT" "/bin/usbproz bt" "?USBPROZ-BTGEBER: FERTIG" "zeige /proc/ultar/pci-griffe" > "$LOG.bt" 2>&1 || true
for expect in "USBPROZ-BTGEBER: BEREIT hci0 (abgelehnt 2 von 2)" "-> /dev/ultar/hci0 (treiberprozess, bluetoothbruecke)" "USBPROZ-BT: ALLES OK" \
    "USBPROZ-BTGEBER: NEU GEBUNDEN hci0" "-> bluetooth hci0 abgemeldet" "USBPROZ-BTGEBER: FERTIG (abgemeldet: 0, gleicher knoten: 1, abgelehnt: 2)"; do
  if grep -aqF -- "$expect" "$LOG.bt"; then echo "ok    usb-treiber bluetooth: $expect"; else echo "FAIL  usb-treiber bluetooth: $expect"; fail=1; fi
done
# a USB stick as a disk of the kernel's block layer, driven by the same process over the block bridge
mkdir "$SCRATCH/inhalt"
python3 - "$SCRATCH/inhalt" > "$SCRATCH/summen" <<'PY'
import hashlib, sys
def content(seed, n):
    out = b""
    i = 0
    while len(out) < n:
        out += hashlib.sha256(f"{seed}-{i}".encode()).digest(); i += 1
    return out[:n]
for name, n in (("eins.bin", 700_000), ("zwei.bin", 300_001), ("drei.bin", 150_000)):
    data = content(name, n)
    open(f"{sys.argv[1]}/{name}", "wb").write(data)
    s = 0
    for b in data:
        s = (s * 31 + b) & 0xffffffff
    print(name, (s + n) & 0xffffffff)
PY
sum_of() { awk -v f="$1" '$1 == f { print $2 }' "$SCRATCH/summen"; }
truncate -s 64M "$SCRATCH/stick.img"
mkfs.ext4 -q -F -O ^metadata_csum_seed,^orphan_file -d "$SCRATCH/inhalt" "$SCRATCH/stick.img" || { echo "FAIL  usb-treiber: mkfs.ext4"; exit 1; }
for CORES in 1 2; do
  cp "$SCRATCH/stick.img" "$SCRATCH/stick-$CORES.img"
  SPEICHER="$SCRATCH/stick-$CORES.img" SMP="$CORES" timeout 1500 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
    "$START" "?speicher platte" "platten probe 1" "einhaengen" \
    "/bin/plattenproz lies @/eins.bin $(sum_of eins.bin) @/zwei.bin $(sum_of zwei.bin)" "/bin/usbproz pruefe" \
    '!device_del stick' "?geraet weg" "lesen 1 0" '!device_add usb-storage,bus=xhci.0,drive=us,id=stick' "?speicher platte" "?nachtraeglich" "platten probe 2" \
    "/bin/usbproz absturz" "$START" "?speicher platte" "/bin/plattenproz lies @/drei.bin $(sum_of drei.bin)" \
    "zeige /proc/ultar/pci-griffe" > "$LOG.speicher$CORES" 2>&1 || true
  for pair in "1:speicher platte 1, 64 MB" "2:speicher platte 2, 64 MB" "1:datentraeger abgezogen - ausgehaengt" "3:(treiberprozess, blockbruecke)" "2:PLATTEN-PROBE: ALLES OK" "2:PLATTENPROZ-LIES: ALLES OK" \
      "1:USBPROZ-PRUEFE: ALLES OK" "1:Fehler: datentraeger abgezogen" "1:USBPROZ-ABSTURZ: ALLES OK" "2:(writable, nachtraeglich)"; do
    n=$(grep -acF -- "${pair#*:}" "$LOG.speicher$CORES" || true)
    if [ "$n" = "${pair%%:*}" ]; then echo "ok    usb-treiber speicher smp$CORES: ${pair#*:} (x$n)"; else echo "FAIL  usb-treiber speicher smp$CORES: ${pair#*:} (x$n, erwartet ${pair%%:*})"; fail=1; fi
  done
  if grep -aqF -- "treiberprozess antwortet nicht" "$LOG.speicher$CORES"; then echo "FAIL  usb-treiber speicher smp$CORES: a request ran out of time"; fail=1; fi
  # the stick holds what it held: the probes put their sector back, nothing else writes
  if cmp -s "$SCRATCH/stick.img" "$SCRATCH/stick-$CORES.img"; then echo "ok    usb-treiber speicher smp$CORES: stick unchanged"; else echo "FAIL  usb-treiber speicher smp$CORES: stick changed"; fail=1; fi
done
}
# counter-check: without VT-d the kernel cannot isolate the controller, so the switch hands nothing
# over; the kernel's driver keeps it and the process finds nothing to take – the USB sound card then
# plays through the kernel's own class driver behind the same node
ohne_iommu() {
IOMMU=0 QARGS="-audiodev none,id=snd -device $KARTE_TON" SMP="${SMP:-2}" timeout 600 python3 tools/kern-test/usb-treiber.py \
  "$SCRATCH/esp.img" "$START" "?nichts zu tun" "geraete" "$PCM_USB" > "$LOG.ohne" 2>&1 || true
for expect in "behaelt der kern) - nichts zu tun" "gen-xhci" "PCM: ALLES OK"; do
  if grep -aqF -- "$expect" "$LOG.ohne"; then echo "ok    usb-treiber ohne iommu: $expect"; else echo "FAIL  usb-treiber ohne iommu: $expect"; fail=1; fi
done
if grep -aqF -- "xhci gebunden" "$LOG.ohne"; then echo "FAIL  usb-treiber ohne iommu: controller handed over without isolation"; fail=1; fi
}
rm -f "$LOG" "$LOG".*
case "${TEILE:-}" in
  ton) ton; ohne_iommu ;;
  kamera) kamera ;;
  mikrofon) mikrofon ;;
  rest) eingabe_und_netz; kamera; mikrofon; bruecken_und_stick ;;
  *) eingabe_und_netz; ton; kamera; mikrofon; bruecken_und_stick; ohne_iommu ;;
esac
if cat "$LOG" "$LOG".* 2>/dev/null | grep -aqiE "kernel panic|PANIK"; then echo "FAIL  usb-treiber: panic"; fail=1; fi
grep -ahE "^(FEHLER |PCM: (FEHLER|places|written))" "$LOG" "$LOG".* 2>/dev/null | sed 's/^/      /'
if [ "$fail" = 0 ]; then echo "USB-TREIBER: ALLES OK"; else echo "USB-TREIBER: FEHLER (log: $LOG)"; exit 1; fi
