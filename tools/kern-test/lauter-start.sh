#!/usr/bin/env bash
# The loud start of an installed system (OFFEN-PLAN 1.2a, docs/archiv/integration/kernel-stopp.md): with \ultar\laut on the
# start partition the kernel's log is on the screen until the session, so a computer that stops during the start
# shows where; without the file the quiet start picture. Two starts, pictures taken all the time through the QEMU
# monitor; judged by the console's title bar and the log behind it. IMG=<start image>. Verdict: LAUTER-START: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d "${TMPDIR:-/tmp}/lauter-start.XXXXXX"); trap 'rm -rf "$W"' EXIT
cat > "$W/schau.py" <<'P'
import os, re, socket, subprocess, sys, time
img, work, loud = sys.argv[1], sys.argv[2], sys.argv[3] == "laut"
subprocess.run(["cp", "/usr/share/OVMF/OVMF_VARS_4M.fd", f"{work}/vars.fd"], check=True)
log = open(f"{work}/log", "wb")
p = subprocess.Popen(["qemu-system-x86_64", "-machine", "q35", "-m", "1024", "-smp", "2", "-cpu", "max", "-display", "none", "-no-reboot",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd", "-drive", f"if=pflash,format=raw,file={work}/vars.fd",
    "-drive", f"file={img},if=none,id=b,format=raw", "-device", "virtio-blk-pci,drive=b", "-vga", "std", "-device", "qemu-xhci",
    "-monitor", f"unix:{work}/mon,server,nowait", "-serial", "stdio"], stdout=log, stderr=log, stdin=subprocess.DEVNULL)
bar = lines = pictures = 0
try:
    while not os.path.exists(f"{work}/mon"): time.sleep(0.05)
    m = socket.socket(socket.AF_UNIX); m.connect(f"{work}/mon")
    end = time.time() + 60
    while time.time() < end and b" bereit" not in open(f"{work}/log", "rb").read().lower() and b"ready" not in open(f"{work}/log", "rb").read():
        m.sendall(f"screendump {work}/b.ppm\n".encode()); time.sleep(0.12); m.recv(65536)
        # judged only once the kernel is past its first step and before it is done
        if b"[pci]" not in open(f"{work}/log", "rb").read(): continue
        d = open(f"{work}/b.ppm", "rb").read().split(b"\n", 3)
        if len(d) < 4: continue
        w, h = map(int, d[1].split()); px = d[3]
        pictures += 1
        top = px[:w * 3 * 64]
        count = lambda rgb: sum(top[i:i + 3] == bytes.fromhex(rgb) for i in range(0, len(top), 3))
        bar += count("c9a227") >= 2 * w and count("141821") >= 8 * w
        lines += sum(len({px[(y * w + x) * 3:(y * w + x) * 3 + 3] for x in range(w)}) > 1 for y in range(64, h // 3)) > 40
finally:
    p.kill(); p.wait()
print(f"{pictures} pictures during the start, {bar} with the console's title bar, {lines} with text in the upper third")
# (the test kernel opens its console at the very end: the last picture may show it in the quiet start, too)
sys.exit(0 if pictures >= 3 and (bar >= pictures - 1 if loud else bar <= 1) else 1)
P
fail=0
for art in ruhig laut; do
  mkdir "$W/$art"; cp "${IMG:-out/ultar-kern-esp.img}" "$W/$art/esp.img"
  mmd -i "$W/$art/esp.img" ::/ultar 2>/dev/null || true
  printf 'de' > "$W/sprache"; mcopy -o -i "$W/$art/esp.img" "$W/sprache" ::/ultar/sprache
  [ "$art" = laut ] && mcopy -o -i "$W/$art/esp.img" "$W/sprache" ::/ultar/laut
  if out=$(python3 "$W/schau.py" "$W/$art/esp.img" "$W/$art" "$art"); then echo "ok    start $art: $out"; else echo "FAIL  start $art: $out"; tail -3 "$W/$art/log"; fail=1; fi
done
[ "$fail" = 0 ] && echo "LAUTER-START: ALLES OK" || { echo "LAUTER-START: FEHLER"; exit 1; }
